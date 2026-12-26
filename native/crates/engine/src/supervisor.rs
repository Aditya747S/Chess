//! The only owner of engine child processes.
//!
//! One worker thread per `EngineId` owns that engine's child process, stdin
//! writer, state machine and reaping. Reader threads only read stdout/stderr
//! and push bounded messages into the worker inbox. No UI/caller thread ever
//! blocks on engine I/O.

use std::collections::{HashMap, VecDeque};
use std::io::{self, BufReader, Write};
use std::process::{
    Child, ChildStderr, ChildStdin, ChildStdout, Command as ProcessCommand, ExitStatus, Stdio,
};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::events::{EngineEvent, EngineEventKind, EventReceiver, Subscriber};
use crate::log::{read_bounded_line, EngineLog, LogKind, MAX_LINE_BYTES};
use crate::types::{
    DEFAULT_HANDSHAKE_TIMEOUT, DEFAULT_KILL_GRACE, DEFAULT_STOP_TIMEOUT, EngineConfig, EngineId,
    EngineState, ExitReason, Generation, OwnerTag, SearchRequest,
};
use crate::uci::{parse_line, EngineInfo, UciLine};

const MAX_PENDING_LINES: usize = 1024;
const MAX_PENDING_COMMANDS: usize = 256;
const MAX_UCI_OPTIONS: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum SupervisorError {
    #[error("engine supervisor is closed")]
    Closed,
    #[error("engine command queue is full")]
    QueueFull,
    #[error("unknown engine {0}")]
    UnknownEngine(EngineId),
    #[error("could not start engine worker thread: {0}")]
    WorkerThread(String),
}

/// Public supervisor. Dropping it shuts down, force-kills and reaps every
/// child process.
pub struct EngineSupervisor {
    shared: Arc<Shared>,
}

impl EngineSupervisor {
    pub fn new() -> Self {
        Self {
            shared: Arc::new(Shared::new()),
        }
    }

    pub fn handle(&self) -> SupervisorHandle {
        SupervisorHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    pub fn subscribe(&self) -> EventReceiver {
        self.shared.subscribe()
    }

    pub fn log(&self, engine_id: EngineId) -> Option<EngineLog> {
        self.shared.log(engine_id)
    }

    /// Stop, force-kill and reap every child immediately, then close subscribers.
    pub fn shutdown(&self) {
        self.shared.shutdown_all();
    }
}

impl Default for EngineSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for EngineSupervisor {
    fn drop(&mut self) {
        // Drop is the last-resort cleanup path: force-kill and reap immediately.
        self.shared.shutdown_all();
    }
}

/// Cheap, cloneable control surface. It never starts a process directly; it
/// only queues commands to the owning worker threads.
#[derive(Clone)]
pub struct SupervisorHandle {
    shared: Arc<Shared>,
}

impl SupervisorHandle {
    /// Start a new generation for `config.id` (killing any prior process for
    /// that id) and return the new generation immediately.
    pub fn start(&self, config: EngineConfig) -> Result<Generation, SupervisorError> {
        let id = config.id;
        let generation = self.shared.next_generation();
        let log = EngineLog::default();
        let command = Command::Start {
            config,
            generation,
            log: log.clone(),
        };

        let mut registry = lock(&self.shared.registry);
        if registry.closed {
            return Err(SupervisorError::Closed);
        }

        let existing_inbox = registry
            .workers
            .get(&id)
            .map(|entry| Arc::clone(&entry.inbox));
        if let Some(inbox) = existing_inbox {
            let previous = lock(&self.shared.generations).insert(id, generation);
            if inbox.push_command(command).is_err() {
                let mut generations = lock(&self.shared.generations);
                match previous {
                    Some(old) => {
                        generations.insert(id, old);
                    }
                    None => {
                        generations.remove(&id);
                    }
                }
                return Err(SupervisorError::QueueFull);
            }
            registry.logs.insert(id, log);
            return Ok(generation);
        }

        let inbox = Arc::new(Inbox::new());
        let pid = Arc::new(AtomicU32::new(0));
        let worker = Worker::new(
            Arc::clone(&self.shared),
            id,
            Arc::clone(&inbox),
            Arc::clone(&pid),
        );
        let worker_name = format!("engine-worker-{}", id.0);
        let join = thread::Builder::new()
            .name(worker_name)
            .spawn(move || worker.run())
            .map_err(|err| SupervisorError::WorkerThread(err.to_string()))?;

        let previous = lock(&self.shared.generations).insert(id, generation);
        if inbox.push_command(command).is_err() {
            inbox.request_shutdown();
            let _ = join.join();
            let mut generations = lock(&self.shared.generations);
            match previous {
                Some(old) => {
                    generations.insert(id, old);
                }
                None => {
                    generations.remove(&id);
                }
            }
            return Err(SupervisorError::QueueFull);
        }
        registry.logs.insert(id, log);
        registry.workers.insert(
            id,
            WorkerEntry {
                inbox,
                join: Some(join),
                pid,
            },
        );
        Ok(generation)
    }

    /// Graceful process stop: sends `stop` (if searching) and `quit`, waits up
    /// to `stop_timeout`, then force-kills and reaps. Exit reason: `UserStop`.
    pub fn stop(&self, engine_id: EngineId) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::Stop)
    }

    /// Kill on request, matching v0.3.3: send `quit`, force-kill immediately
    /// (unless a non-zero `kill_grace` was configured), reap, clear
    /// running/pondering/owner state and unregister the pid.
    pub fn kill(&self, engine_id: EngineId) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::Kill)
    }

    /// Start/replace analysis. Any active search is stopped first; `bestmove`
    /// is awaited with `stop_timeout` before force-killing. Stale output from
    /// the cancelled search is dropped.
    pub fn analyze(
        &self,
        engine_id: EngineId,
        request: SearchRequest,
    ) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::Analyze(request))
    }

    /// Cancel the active search (and any pending replacement) for this engine.
    pub fn stop_search(&self, engine_id: EngineId) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::StopSearch)
    }

    /// Cancel only if the active/pending search belongs to `owner`.
    pub fn cancel_owner(
        &self,
        engine_id: EngineId,
        owner: OwnerTag,
    ) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::CancelOwner(owner))
    }

    /// Set a UCI option with a value. If a search is running the worker stops
    /// it, waits for `bestmove`, applies the option, then resumes the search.
    pub fn set_option(
        &self,
        engine_id: EngineId,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Result<(), SupervisorError> {
        self.command(
            engine_id,
            Command::SetOption {
                name: name.into(),
                value: Some(value.into()),
            },
        )
    }

    /// Set a UCI option with an optional value (`None` for button options).
    pub fn set_option_opt(
        &self,
        engine_id: EngineId,
        name: impl Into<String>,
        value: Option<String>,
    ) -> Result<(), SupervisorError> {
        self.command(
            engine_id,
            Command::SetOption {
                name: name.into(),
                value,
            },
        )
    }

    /// Send `ucinewgame` once the engine is idle (cancels a running search).
    pub fn new_game(&self, engine_id: EngineId) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::NewGame)
    }

    pub fn set_debug(&self, engine_id: EngineId, on: bool) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::SetDebug(on))
    }

    pub fn ponder_hit(&self, engine_id: EngineId) -> Result<(), SupervisorError> {
        self.command(engine_id, Command::PonderHit)
    }

    pub fn subscribe(&self) -> EventReceiver {
        self.shared.subscribe()
    }

    /// Latest log ring for the engine (retained after exit).
    pub fn log(&self, engine_id: EngineId) -> Option<EngineLog> {
        self.shared.log(engine_id)
    }

    pub fn log_snapshot(&self, engine_id: EngineId) -> Vec<crate::log::LogLine> {
        self.shared
            .log(engine_id)
            .map(|log| log.snapshot())
            .unwrap_or_default()
    }

    /// Current child pid, or `None` when no live process is registered.
    pub fn pid(&self, engine_id: EngineId) -> Option<u32> {
        self.shared.pid(engine_id)
    }

    pub fn shutdown(&self) {
        self.shared.shutdown_all();
    }

    fn command(&self, engine_id: EngineId, command: Command) -> Result<(), SupervisorError> {
        let registry = lock(&self.shared.registry);
        if registry.closed {
            return Err(SupervisorError::Closed);
        }
        let Some(entry) = registry.workers.get(&engine_id) else {
            return Err(SupervisorError::UnknownEngine(engine_id));
        };
        entry
            .inbox
            .push_command(command)
            .map_err(|_| SupervisorError::QueueFull)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct WorkerEntry {
    inbox: Arc<Inbox>,
    join: Option<JoinHandle<()>>,
    pid: Arc<AtomicU32>,
}

struct Registry {
    closed: bool,
    workers: HashMap<EngineId, WorkerEntry>,
    logs: HashMap<EngineId, EngineLog>,
}

struct Subscribers {
    list: Vec<Arc<Subscriber>>,
    closed: bool,
}

struct Shared {
    registry: Mutex<Registry>,
    generations: Mutex<HashMap<EngineId, Generation>>,
    subscribers: Mutex<Subscribers>,
    next_generation: AtomicU64,
}

impl Shared {
    fn new() -> Self {
        Self {
            registry: Mutex::new(Registry {
                closed: false,
                workers: HashMap::new(),
                logs: HashMap::new(),
            }),
            generations: Mutex::new(HashMap::new()),
            subscribers: Mutex::new(Subscribers {
                list: Vec::new(),
                closed: false,
            }),
            next_generation: AtomicU64::new(1),
        }
    }

    fn next_generation(&self) -> Generation {
        Generation(self.next_generation.fetch_add(1, Ordering::SeqCst))
    }

    fn subscribe(&self) -> EventReceiver {
        let subscriber = Arc::new(Subscriber::new());
        {
            let mut subscribers = lock(&self.subscribers);
            if subscribers.closed {
                subscriber.close();
            } else {
                subscribers.list.push(Arc::clone(&subscriber));
            }
        }
        EventReceiver::new(subscriber)
    }

    fn close_subscribers(&self) {
        let mut subscribers = lock(&self.subscribers);
        subscribers.closed = true;
        for subscriber in subscribers.list.drain(..) {
            subscriber.close();
        }
    }

    fn has_subscribers(&self) -> bool {
        let subscribers = lock(&self.subscribers);
        !subscribers.closed && !subscribers.list.is_empty()
    }

    fn emit(&self, event: EngineEvent) {
        {
            let generations = lock(&self.generations);
            if let Some(current) = generations.get(&event.engine_id) {
                if event.generation < *current {
                    return;
                }
            }
        }
        let subscribers = lock(&self.subscribers);
        if subscribers.closed || subscribers.list.is_empty() {
            return;
        }
        for subscriber in &subscribers.list {
            subscriber.push(event.clone());
        }
    }

    fn emit_log(
        &self,
        engine_id: EngineId,
        generation: Generation,
        kind: LogKind,
        text: Arc<str>,
        seq: u64,
    ) {
        // perf: preserve ring logging at caller; skip event fanout when nobody listens.
        if !self.has_subscribers() {
            return;
        }
        self.emit(EngineEvent {
            engine_id,
            generation,
            search_id: None,
            kind: EngineEventKind::Log { kind, text, seq },
        });
    }

    fn log(&self, engine_id: EngineId) -> Option<EngineLog> {
        lock(&self.registry).logs.get(&engine_id).cloned()
    }

    fn pid(&self, engine_id: EngineId) -> Option<u32> {
        let registry = lock(&self.registry);
        let entry = registry.workers.get(&engine_id)?;
        let pid = entry.pid.load(Ordering::SeqCst);
        (pid != 0).then_some(pid)
    }

    fn shutdown_all(&self) {
        let entries: Vec<WorkerEntry> = {
            let mut registry = lock(&self.registry);
            registry.closed = true;
            registry.workers.drain().map(|(_, entry)| entry).collect()
        };
        for entry in &entries {
            entry.inbox.request_shutdown();
        }
        for mut entry in entries {
            if let Some(join) = entry.join.take() {
                let _ = join.join();
            }
            entry.pid.store(0, Ordering::SeqCst);
        }
        self.close_subscribers();
    }
}

enum Input {
    Command(Command),
    Stdout {
        generation: Generation,
        line: UciLine,
    },
    OutputEof {
        generation: Generation,
    },
    ProtocolError {
        generation: Generation,
        message: String,
    },
    ReadError {
        generation: Generation,
        message: String,
    },
}

enum Command {
    Start {
        config: EngineConfig,
        generation: Generation,
        log: EngineLog,
    },
    Analyze(SearchRequest),
    StopSearch,
    CancelOwner(OwnerTag),
    SetOption {
        name: String,
        value: Option<String>,
    },
    NewGame,
    SetDebug(bool),
    PonderHit,
    Stop,
    Kill,
}

struct InboxState {
    queue: VecDeque<Input>,
    line_count: usize,
    command_count: usize,
    closed: bool,
    shutdown: bool,
}

struct Inbox {
    state: Mutex<InboxState>,
    not_empty: Condvar,
    not_full: Condvar,
}

impl Inbox {
    fn new() -> Self {
        Self {
            state: Mutex::new(InboxState {
                queue: VecDeque::with_capacity(128),
                line_count: 0,
                command_count: 0,
                closed: false,
                shutdown: false,
            }),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    fn push_command(&self, command: Command) -> Result<(), ()> {
        let mut state = lock(&self.state);
        if state.closed {
            return Err(());
        }
        if state.command_count >= MAX_PENDING_COMMANDS {
            return Err(());
        }
        state.command_count += 1;
        state.queue.push_back(Input::Command(command));
        self.not_empty.notify_one();
        Ok(())
    }

    /// Reader threads backpressure the child when the line queue is full.
    fn push_line(&self, input: Input) -> bool {
        let mut state = lock(&self.state);
        while !state.closed && state.line_count >= MAX_PENDING_LINES {
            state = self
                .not_full
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        if state.closed {
            return false;
        }
        state.line_count += 1;
        state.queue.push_back(input);
        self.not_empty.notify_one();
        true
    }

    fn request_shutdown(&self) {
        let mut state = lock(&self.state);
        state.shutdown = true;
        self.not_empty.notify_all();
    }

    fn shutdown_requested(&self) -> bool {
        lock(&self.state).shutdown
    }

    fn close(&self) {
        let mut state = lock(&self.state);
        state.closed = true;
        state.queue.clear();
        state.line_count = 0;
        state.command_count = 0;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }

    fn pop_timeout(&self, timeout: Option<Duration>) -> Option<Input> {
        let mut state = lock(&self.state);
        if state.queue.is_empty() && !state.closed && !state.shutdown {
            match timeout {
                None => {
                    while state.queue.is_empty() && !state.closed && !state.shutdown {
                        state = self
                            .not_empty
                            .wait(state)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                    }
                }
                Some(timeout) => {
                    let deadline = Instant::now() + timeout;
                    loop {
                        if !state.queue.is_empty() || state.closed || state.shutdown {
                            break;
                        }
                        let now = Instant::now();
                        if now >= deadline {
                            break;
                        }
                        let (guard, _) = self
                            .not_empty
                            .wait_timeout(state, deadline - now)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        state = guard;
                    }
                }
            }
        }
        let input = state.queue.pop_front()?;
        match &input {
            Input::Command(_) => state.command_count = state.command_count.saturating_sub(1),
            _ => state.line_count = state.line_count.saturating_sub(1),
        }
        self.not_full.notify_one();
        Some(input)
    }
}

struct Process {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    pid: u32,
    pid_slot: Arc<AtomicU32>,
    job: ProcessJob,
}

/// Windows Job Object wrapper (no-op on other platforms). The job has
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so closing its handle kills any
/// remaining engine processes in the job; kill/drop also call
/// `TerminateJobObject` explicitly.
struct ProcessJob {
    #[cfg(windows)]
    job: Option<windows_job::JobObject>,
}

impl ProcessJob {
    fn attach(child: &Child) -> Self {
        #[cfg(windows)]
        {
            Self {
                job: windows_job::JobObject::create_for(child),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Self {}
        }
    }

    fn terminate(&self) {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.terminate();
        }
    }
}

#[cfg(windows)]
mod windows_job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    type Handle = *mut c_void;
    type Bool = i32;

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: i32 = 9;

    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(
            job: Handle,
            info_class: i32,
            info: *const c_void,
            info_length: u32,
        ) -> Bool;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> Bool;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> Bool;
        fn CloseHandle(object: Handle) -> Bool;
    }

    pub(super) struct JobObject {
        handle: Handle,
    }

    // SAFETY: a Windows job handle is a kernel handle; TerminateJobObject and
    // CloseHandle are thread-safe and ownership is unique.
    unsafe impl Send for JobObject {}

    impl JobObject {
        pub(super) fn create_for(child: &Child) -> Option<Self> {
            // SAFETY: all pointers refer to valid local storage; handles are
            // null-checked and closed on every error path.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
                info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let configured = SetInformationJobObject(
                    handle,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&info as *const JobObjectExtendedLimitInformation).cast::<c_void>(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                );
                if configured == 0 {
                    let _ = CloseHandle(handle);
                    return None;
                }
                let process = child.as_raw_handle();
                if AssignProcessToJobObject(handle, process) == 0 {
                    let _ = CloseHandle(handle);
                    return None;
                }
                Some(Self { handle })
            }
        }

        pub(super) fn terminate(&self) {
            if !self.handle.is_null() {
                // SAFETY: handle is owned and still open.
                let _ = unsafe { TerminateJobObject(self.handle, 1) };
            }
        }
    }

    impl Drop for JobObject {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                // SAFETY: handle is owned; terminate descendants then close so
                // KILL_ON_JOB_CLOSE also applies.
                unsafe {
                    let _ = TerminateJobObject(self.handle, 1);
                    let _ = CloseHandle(self.handle);
                }
                self.handle = std::ptr::null_mut();
            }
        }
    }
}

impl Process {
    fn spawn(
        config: &EngineConfig,
        pid_slot: Arc<AtomicU32>,
    ) -> io::Result<(Self, ChildStdout, ChildStderr)> {
        if config.path.as_os_str().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "<no path selected>",
            ));
        }
        let mut command = ProcessCommand::new(&config.path);
        command
            .args(&config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(parent) = config
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            command.current_dir(parent);
            #[cfg(target_os = "linux")]
            {
                let lib_dir = std::fs::canonicalize(parent).unwrap_or_else(|_| {
                    std::env::current_dir()
                        .map(|cwd| cwd.join(parent))
                        .unwrap_or_else(|_| parent.to_path_buf())
                });
                let existing = std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default();
                let mut value = lib_dir.into_os_string();
                if !existing.is_empty() {
                    value.push(":");
                    value.push(existing);
                }
                command.env("LD_LIBRARY_PATH", value);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let job = ProcessJob::attach(&child);
        let pid = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("engine stdin unavailable"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("engine stdout unavailable"))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| io::Error::other("engine stderr unavailable"))?;
        pid_slot.store(pid, Ordering::SeqCst);
        Ok((
            Self {
                child: Some(child),
                stdin: Some(stdin),
                pid,
                pid_slot,
                job,
            },
            stdout,
            stderr,
        ))
    }

    fn send(&mut self, line: &str) -> io::Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "engine stdin is closed",
            ));
        };
        stdin.write_all(line.as_bytes())?;
        stdin.write_all(b"\n")?;
        stdin.flush()
    }

    fn force_kill_and_reap(&mut self) -> Option<String> {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            self.job.terminate();
            kill_process_group(self.pid);
            let _ = child.kill();
            let status = child.wait();
            self.pid_slot.store(0, Ordering::SeqCst);
            Some(format_exit_status(status))
        } else {
            self.job.terminate();
            self.pid_slot.store(0, Ordering::SeqCst);
            None
        }
    }

    /// stdout closed: the engine has exited (or is unusable), so reap it and
    /// force-kill if it somehow still lives.
    fn reap_after_eof(&mut self) -> Option<String> {
        self.stdin.take();
        let mut child = self.child.take()?;
        let status = match child.try_wait() {
            Ok(Some(status)) => Ok(status),
            _ => {
                self.job.terminate();
                kill_process_group(self.pid);
                let _ = child.kill();
                child.wait()
            }
        };
        self.pid_slot.store(0, Ordering::SeqCst);
        Some(format_exit_status(status))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            self.job.terminate();
            kill_process_group(self.pid);
            let _ = child.kill();
            let _ = child.wait();
        } else {
            self.job.terminate();
        }
        self.pid_slot.store(0, Ordering::SeqCst);
        // `job` drops here; closing the handle with KILL_ON_JOB_CLOSE also
        // terminates any descendants that escaped the direct child.
    }
}

fn format_exit_status(result: io::Result<ExitStatus>) -> String {
    match result {
        Ok(status) => match status.code() {
            Some(code) => format!("exit code {code}"),
            None => String::from("terminated by signal"),
        },
        Err(err) => format!("wait failed: {err}"),
    }
}

#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "kill"]
    fn c_kill(pid: i32, sig: i32) -> i32;
}

#[cfg(unix)]
fn kill_process_group(pid: u32) {
    if pid != 0 && pid <= i32::MAX as u32 {
        // SAFETY: negative pid targets the process group created with process_group(0).
        unsafe {
            let _ = c_kill(-(pid as i32), 9);
        }
    }
}

#[cfg(not(unix))]
fn kill_process_group(_pid: u32) {}

fn spawn_stdout_reader(
    stdout: ChildStdout,
    engine_id: EngineId,
    generation: Generation,
    log: EngineLog,
    shared: Arc<Shared>,
    inbox: Arc<Inbox>,
) -> io::Result<()> {
    thread::Builder::new()
        .name(String::from("engine-stdout"))
        .spawn(move || {
            let mut reader = BufReader::with_capacity(8 * 1024, stdout);
            let mut buf = Vec::with_capacity(MAX_LINE_BYTES);
            loop {
                match read_bounded_line(&mut reader, &mut buf, MAX_LINE_BYTES) {
                    Ok(None) => {
                        let _ = inbox.push_line(Input::OutputEof { generation });
                        break;
                    }
                    Ok(Some(_truncated)) => match std::str::from_utf8(&buf) {
                        Ok(text) => {
                            let logged = log.record(LogKind::Received, text);
                            shared.emit_log(
                                engine_id,
                                generation,
                                LogKind::Received,
                                logged.text,
                                logged.seq,
                            );
                            let parsed = parse_line(text);
                            if !inbox.push_line(Input::Stdout {
                                generation,
                                line: parsed,
                            }) {
                                break;
                            }
                        }
                        Err(_) => {
                            let logged =
                                log.record(LogKind::System, "engine wrote malformed non-UTF-8 output");
                            shared.emit_log(
                                engine_id,
                                generation,
                                LogKind::System,
                                logged.text,
                                logged.seq,
                            );
                            let _ = inbox.push_line(Input::ProtocolError {
                                generation,
                                message: String::from("engine wrote malformed non-UTF-8 output"),
                            });
                            break;
                        }
                    },
                    Err(err) => {
                        let _ = inbox.push_line(Input::ReadError {
                            generation,
                            message: format!("engine stdout read failed: {err}"),
                        });
                        break;
                    }
                }
            }
        })?;
    Ok(())
}

fn spawn_stderr_reader(
    stderr: ChildStderr,
    engine_id: EngineId,
    generation: Generation,
    log: EngineLog,
    shared: Arc<Shared>,
) -> io::Result<()> {
    thread::Builder::new()
        .name(String::from("engine-stderr"))
        .spawn(move || {
            let mut reader = BufReader::with_capacity(8 * 1024, stderr);
            let mut buf = Vec::with_capacity(MAX_LINE_BYTES);
            loop {
                match read_bounded_line(&mut reader, &mut buf, MAX_LINE_BYTES) {
                    Ok(None) => break,
                    Ok(Some(_truncated)) => {
                        let text = String::from_utf8_lossy(&buf);
                        let logged = log.record(LogKind::Stderr, text.as_ref());
                        shared.emit_log(
                            engine_id,
                            generation,
                            LogKind::Stderr,
                            logged.text,
                            logged.seq,
                        );
                    }
                    Err(_) => break,
                }
            }
        })?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandshakeStage {
    AwaitUciOk,
    AwaitReadyOk,
}

struct ActiveSearch {
    request: SearchRequest,
    search_id: u64,
    owner: OwnerTag,
    pondering: bool,
}

struct PendingExit {
    reason: ExitReason,
    shutdown: bool,
}

struct Worker {
    shared: Arc<Shared>,
    inbox: Arc<Inbox>,
    engine_id: EngineId,
    generation: Generation,
    log: EngineLog,
    state: EngineState,
    process: Option<Process>,
    pid_slot: Arc<AtomicU32>,

    handshake_timeout: Duration,
    stop_timeout: Duration,
    kill_grace: Duration,
    handshake_stage: HandshakeStage,
    handshake_deadline: Option<Instant>,
    info: EngineInfo,
    initial_options: Vec<(String, String)>,
    start_debug: bool,

    active: Option<ActiveSearch>,
    canceling: bool,
    search_stop_deadline: Option<Instant>,
    pending_analyze: Option<SearchRequest>,
    resume: Option<SearchRequest>,
    pending_options: Vec<(String, Option<String>)>,
    pending_new_game: bool,

    pending_exit: Option<PendingExit>,
    exit_deadline: Option<Instant>,
    deferred: VecDeque<Command>,
    shutdown: bool,
}

impl Worker {
    fn new(
        shared: Arc<Shared>,
        engine_id: EngineId,
        inbox: Arc<Inbox>,
        pid_slot: Arc<AtomicU32>,
    ) -> Self {
        Self {
            shared,
            inbox,
            engine_id,
            generation: Generation(0),
            log: EngineLog::default(),
            state: EngineState::Stopped,
            process: None,
            pid_slot,
            handshake_timeout: DEFAULT_HANDSHAKE_TIMEOUT,
            stop_timeout: DEFAULT_STOP_TIMEOUT,
            kill_grace: DEFAULT_KILL_GRACE,
            handshake_stage: HandshakeStage::AwaitUciOk,
            handshake_deadline: None,
            info: EngineInfo::default(),
            initial_options: Vec::new(),
            start_debug: false,
            active: None,
            canceling: false,
            search_stop_deadline: None,
            pending_analyze: None,
            resume: None,
            pending_options: Vec::new(),
            pending_new_game: false,
            pending_exit: None,
            exit_deadline: None,
            deferred: VecDeque::new(),
            shutdown: false,
        }
    }

    fn run(mut self) {
        loop {
            if !self.shutdown && self.inbox.shutdown_requested() {
                self.shutdown = true;
                if self.process.is_some() {
                    self.begin_exit(ExitReason::AppShutdown, true, Duration::ZERO);
                }
            }
            if self.shutdown && self.process.is_none() && self.pending_exit.is_none() {
                break;
            }

            let timeout = self.next_deadline_duration();
            if let Some(input) = self.inbox.pop_timeout(timeout) {
                self.handle_input(input);
            }
            self.check_deadlines();
            if self.shutdown && self.process.is_none() && self.pending_exit.is_none() {
                break;
            }
        }
        self.inbox.close();
        if let Some(mut process) = self.process.take() {
            let _ = process.force_kill_and_reap();
        }
        self.pid_slot.store(0, Ordering::SeqCst);
    }

    fn next_deadline_duration(&self) -> Option<Duration> {
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        for deadline in [
            self.handshake_deadline,
            self.search_stop_deadline,
            self.exit_deadline,
        ]
        .into_iter()
        .flatten()
        {
            next = Some(match next {
                Some(current) if current <= deadline => current,
                _ => deadline,
            });
        }
        next.map(|deadline| deadline.saturating_duration_since(now))
    }

    fn check_deadlines(&mut self) {
        let now = Instant::now();
        if self.exit_deadline.is_some_and(|deadline| now >= deadline) {
            self.on_exit_timeout();
            return;
        }
        if self
            .search_stop_deadline
            .is_some_and(|deadline| now >= deadline)
        {
            self.on_search_stop_timeout();
            return;
        }
        if self
            .handshake_deadline
            .is_some_and(|deadline| now >= deadline)
        {
            self.on_handshake_timeout();
        }
    }

    fn emit(&self, kind: EngineEventKind, search_id: Option<u64>) {
        self.emit_at(self.generation, search_id, kind);
    }

    fn emit_at(&self, generation: Generation, search_id: Option<u64>, kind: EngineEventKind) {
        self.shared.emit(EngineEvent {
            engine_id: self.engine_id,
            generation,
            search_id,
            kind,
        });
    }

    fn set_state(&mut self, state: EngineState) {
        if self.state == state {
            return;
        }
        self.state = state;
        let search_id = if matches!(
            state,
            EngineState::Stopping | EngineState::Searching
        ) {
            self.active.as_ref().map(|active| active.search_id)
        } else {
            None
        };
        self.emit(EngineEventKind::StateChanged(state), search_id);
    }

    fn system_log(&mut self, message: &str) {
        let logged = self.log.record(LogKind::System, message);
        self.emit(
            EngineEventKind::Log {
                kind: LogKind::System,
                text: logged.text,
                seq: logged.seq,
            },
            None,
        );
    }

    fn send_line(&mut self, line: &str) -> io::Result<()> {
        let logged = self.log.record(LogKind::Sent, line);
        self.emit(
            EngineEventKind::Log {
                kind: LogKind::Sent,
                text: logged.text,
                seq: logged.seq,
            },
            None,
        );
        match self.process.as_mut() {
            Some(process) => process.send(line),
            None => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "engine process is not running",
            )),
        }
    }

    fn handle_input(&mut self, input: Input) {
        match input {
            Input::Command(Command::Start {
                config,
                generation,
                log,
            }) => {
                if !self.shutdown {
                    self.begin_start(config, generation, log);
                }
            }
            other if self.pending_exit.is_some() => {
                if let Input::OutputEof { generation } = other {
                    if generation == self.generation {
                        self.on_output_eof();
                    }
                }
            }
            Input::Command(command) => self.handle_command(command),
            Input::Stdout { generation, line } => {
                if generation == self.generation {
                    self.handle_uci_line(line);
                }
            }
            Input::OutputEof { generation } => {
                if generation == self.generation {
                    self.on_output_eof();
                }
            }
            Input::ProtocolError { generation, message } => {
                if generation == self.generation {
                    self.fail_process(ExitReason::ProtocolError(message));
                }
            }
            Input::ReadError { generation, message } => {
                if generation == self.generation {
                    self.fail_process(ExitReason::IoError(message));
                }
            }
        }
    }

    fn begin_start(&mut self, config: EngineConfig, generation: Generation, log: EngineLog) {
        let old_generation = self.generation;
        if self.process.is_some() {
            self.clear_search_activity();
            self.pending_exit = None;
            self.exit_deadline = None;
            self.handshake_deadline = None;
            if let Some(mut process) = self.process.take() {
                let _ = process.force_kill_and_reap();
            }
            self.emit_at(
                old_generation,
                None,
                EngineEventKind::StateChanged(EngineState::Exited),
            );
            self.emit_at(
                old_generation,
                None,
                EngineEventKind::Exited(ExitReason::UserKill),
            );
        }

        self.clear_search_activity();
        self.pending_exit = None;
        self.exit_deadline = None;
        self.handshake_deadline = None;
        self.search_stop_deadline = None;
        self.deferred.clear();
        self.generation = generation;
        self.log = log;
        self.state = EngineState::Stopped;
        self.info = EngineInfo::default();
        self.handshake_stage = HandshakeStage::AwaitUciOk;
        self.handshake_timeout = config.handshake_timeout;
        self.stop_timeout = config.stop_timeout;
        self.kill_grace = config.kill_grace;
        self.initial_options = config
            .options
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        self.start_debug = config.debug;

        self.set_state(EngineState::Starting);
        self.system_log(&format!("starting {}", config.path.display()));

        let (process, stdout, stderr) = match Process::spawn(&config, Arc::clone(&self.pid_slot)) {
            Ok(parts) => parts,
            Err(err) => {
                let reason = ExitReason::SpawnError(format!(
                    "could not start {}: {err}",
                    config.path.display()
                ));
                self.finish_exit(reason, None);
                return;
            }
        };
        self.process = Some(process);
        let stdout_reader = spawn_stdout_reader(
            stdout,
            self.engine_id,
            self.generation,
            self.log.clone(),
            Arc::clone(&self.shared),
            Arc::clone(&self.inbox),
        );
        let stderr_reader = spawn_stderr_reader(
            stderr,
            self.engine_id,
            self.generation,
            self.log.clone(),
            Arc::clone(&self.shared),
        );
        if let Err(err) = stdout_reader.and(stderr_reader) {
            self.fail_process(ExitReason::IoError(format!(
                "could not start engine reader: {err}"
            )));
            return;
        }
        self.handshake_deadline = Some(Instant::now() + self.handshake_timeout);
        self.set_state(EngineState::Handshaking);
        if let Err(err) = self.send_line("uci") {
            self.fail_process(ExitReason::IoError(format!("could not send uci: {err}")));
        }
    }

    fn handle_command(&mut self, command: Command) {
        if self.process.is_none() {
            return;
        }
        if self.state == EngineState::Handshaking
            && matches!(
                &command,
                Command::Analyze(_)
                    | Command::StopSearch
                    | Command::CancelOwner(_)
                    | Command::SetOption { .. }
                    | Command::NewGame
                    | Command::SetDebug(_)
                    | Command::PonderHit
            )
        {
            if self.deferred.len() >= MAX_PENDING_COMMANDS {
                self.deferred.pop_front();
            }
            self.deferred.push_back(command);
            return;
        }
        match command {
            Command::Start {
                config,
                generation,
                log,
            } => {
                if !self.shutdown {
                    self.begin_start(config, generation, log);
                }
            }
            Command::Analyze(request) => self.start_analyze(request),
            Command::StopSearch => self.cancel_search(None),
            Command::CancelOwner(owner) => self.cancel_search(Some(owner)),
            Command::SetOption { name, value } => self.apply_set_option(name, value),
            Command::NewGame => self.request_new_game(),
            Command::SetDebug(on) => {
                let line = if on { "debug on" } else { "debug off" };
                if let Err(err) = self.send_line(line) {
                    self.fail_process(ExitReason::IoError(format!(
                        "could not send debug mode: {err}"
                    )));
                }
            }
            Command::PonderHit => {
                let pondering = self
                    .active
                    .as_ref()
                    .is_some_and(|active| active.pondering);
                if pondering {
                    if let Some(active) = self.active.as_mut() {
                        active.pondering = false;
                    }
                    if let Err(err) = self.send_line("ponderhit") {
                        self.fail_process(ExitReason::IoError(format!(
                            "could not send ponderhit: {err}"
                        )));
                    }
                }
            }
            Command::Stop => {
                let timeout = self.stop_timeout;
                self.begin_exit(ExitReason::UserStop, false, timeout);
            }
            Command::Kill => {
                let grace = self.kill_grace;
                self.begin_exit(ExitReason::UserKill, false, grace);
            }
        }
    }

    fn handle_uci_line(&mut self, line: UciLine) {
        match line {
            UciLine::Id { key, value } => {
                if self.state == EngineState::Handshaking
                    && self.handshake_stage == HandshakeStage::AwaitUciOk
                {
                    match key.as_str() {
                        "name" => self.info.name = value,
                        "author" => self.info.author = value,
                        _ => {}
                    }
                }
            }
            UciLine::Option(option) => {
                if self.state == EngineState::Handshaking
                    && self.handshake_stage == HandshakeStage::AwaitUciOk
                    && self.info.options.len() < MAX_UCI_OPTIONS
                {
                    self.info.options.push(option);
                }
            }
            UciLine::UciOk => self.on_uci_ok(),
            UciLine::ReadyOk => self.on_ready_ok(),
            UciLine::BestMove { best, ponder } => self.on_bestmove(best, ponder),
            UciLine::Info(info) => {
                if self.state == EngineState::Searching && !self.canceling {
                    if let Some(active) = self.active.as_ref() {
                        let search_id = active.search_id;
                        self.emit(EngineEventKind::AnalysisInfo(info), Some(search_id));
                    }
                }
            }
            UciLine::Other => {}
        }
    }

    fn on_uci_ok(&mut self) {
        if self.state != EngineState::Handshaking
            || self.handshake_stage != HandshakeStage::AwaitUciOk
        {
            return;
        }
        let options = std::mem::take(&mut self.initial_options);
        for (name, value) in options {
            let line = setoption_line(&name, Some(&value));
            if let Err(err) = self.send_line(&line) {
                self.fail_process(ExitReason::IoError(format!(
                    "could not apply option: {err}"
                )));
                return;
            }
        }
        if self.start_debug {
            if let Err(err) = self.send_line("debug on") {
                self.fail_process(ExitReason::IoError(format!(
                    "could not send debug mode: {err}"
                )));
                return;
            }
        }
        if let Err(err) = self.send_line("isready") {
            self.fail_process(ExitReason::IoError(format!(
                "could not send isready: {err}"
            )));
            return;
        }
        self.handshake_stage = HandshakeStage::AwaitReadyOk;
        self.handshake_deadline = Some(Instant::now() + self.handshake_timeout);
    }

    fn on_ready_ok(&mut self) {
        if self.state != EngineState::Handshaking
            || self.handshake_stage != HandshakeStage::AwaitReadyOk
        {
            return;
        }
        self.handshake_deadline = None;
        let info = self.info.clone();
        self.set_state(EngineState::Ready);
        self.emit(EngineEventKind::Ready(info), None);
        let deferred: Vec<Command> = self.deferred.drain(..).collect();
        for command in deferred {
            if self.process.is_none() {
                break;
            }
            self.handle_command(command);
        }
    }

    fn start_analyze(&mut self, request: SearchRequest) {
        match self.state {
            EngineState::Ready => self.launch(request),
            EngineState::Searching => {
                self.pending_analyze = Some(request);
                self.resume = None;
                self.cancel_active();
            }
            EngineState::Stopping => {
                if self.pending_exit.is_some() {
                    return;
                }
                self.pending_analyze = Some(request);
                self.resume = None;
            }
            _ => {}
        }
    }

    fn cancel_active(&mut self) {
        if self.active.is_none() {
            return;
        }
        if !self.canceling {
            self.canceling = true;
            if let Err(err) = self.send_line("stop") {
                self.fail_process(ExitReason::IoError(format!(
                    "could not send stop: {err}"
                )));
                return;
            }
            self.set_state(EngineState::Stopping);
        }
        let timeout = self.stop_timeout;
        self.search_stop_deadline = Some(Instant::now() + timeout);
    }

    fn apply_set_option(&mut self, name: String, value: Option<String>) {
        match self.state {
            EngineState::Ready => {
                let line = setoption_line(&name, value.as_deref());
                if let Err(err) = self.send_line(&line) {
                    self.fail_process(ExitReason::IoError(format!(
                        "could not set option: {err}"
                    )));
                }
            }
            EngineState::Searching => {
                if self.pending_analyze.is_none() && self.resume.is_none() {
                    self.resume = self.active.as_ref().map(|active| active.request.clone());
                }
                self.pending_options.push((name, value));
                self.cancel_active();
            }
            EngineState::Stopping => {
                if self.pending_exit.is_some() {
                    return;
                }
                self.pending_options.push((name, value));
                if self.search_stop_deadline.is_none() {
                    let timeout = self.stop_timeout;
                    self.search_stop_deadline = Some(Instant::now() + timeout);
                }
            }
            _ => {}
        }
    }

    fn request_new_game(&mut self) {
        match self.state {
            EngineState::Ready => {
                if let Err(err) = self.send_line("ucinewgame") {
                    self.fail_process(ExitReason::IoError(format!(
                        "could not send ucinewgame: {err}"
                    )));
                }
            }
            EngineState::Searching => {
                self.pending_new_game = true;
                self.pending_analyze = None;
                self.resume = None;
                self.cancel_active();
            }
            EngineState::Stopping => {
                if self.pending_exit.is_none() {
                    self.pending_new_game = true;
                    self.pending_analyze = None;
                    self.resume = None;
                }
            }
            _ => {}
        }
    }

    fn cancel_search(&mut self, owner: Option<OwnerTag>) {
        match self.state {
            EngineState::Searching => {
                let matches = owner.is_none_or(|tag| {
                    self.active
                        .as_ref()
                        .is_some_and(|active| active.owner == tag)
                });
                if matches {
                    self.pending_analyze = None;
                    self.resume = None;
                    self.pending_new_game = false;
                    self.cancel_active();
                }
            }
            EngineState::Stopping => {
                if self.pending_exit.is_some() {
                    return;
                }
                let matches = match owner {
                    None => true,
                    Some(tag) => {
                        self.active
                            .as_ref()
                            .is_some_and(|active| active.owner == tag)
                            || self
                                .pending_analyze
                                .as_ref()
                                .is_some_and(|request| request.owner == tag)
                            || self
                                .resume
                                .as_ref()
                                .is_some_and(|request| request.owner == tag)
                    }
                };
                if matches {
                    self.pending_analyze = None;
                    self.resume = None;
                    self.pending_new_game = false;
                }
            }
            _ => {}
        }
    }

    fn launch(&mut self, request: SearchRequest) {
        let position = request.position_command();
        if let Err(err) = self.send_line(&position) {
            self.fail_process(ExitReason::IoError(format!(
                "could not send position: {err}"
            )));
            return;
        }
        let go = request.go_command();
        if let Err(err) = self.send_line(&go) {
            self.fail_process(ExitReason::IoError(format!(
                "could not send go: {err}"
            )));
            return;
        }
        let search_id = request.search_id;
        let owner = request.owner;
        let pondering = request.ponder;
        self.active = Some(ActiveSearch {
            request,
            search_id,
            owner,
            pondering,
        });
        self.canceling = false;
        self.search_stop_deadline = None;
        self.set_state(EngineState::Searching);
    }

    fn on_bestmove(&mut self, best: Option<String>, ponder: Option<String>) {
        if self.active.is_none() {
            return;
        }
        if self.canceling {
            self.active = None;
            self.canceling = false;
            self.search_stop_deadline = None;
            let options = std::mem::take(&mut self.pending_options);
            for (name, value) in options {
                let line = setoption_line(&name, value.as_deref());
                if let Err(err) = self.send_line(&line) {
                    self.fail_process(ExitReason::IoError(format!(
                        "could not apply option: {err}"
                    )));
                    return;
                }
            }
            if self.pending_new_game {
                self.pending_new_game = false;
                if let Err(err) = self.send_line("ucinewgame") {
                    self.fail_process(ExitReason::IoError(format!(
                        "could not send ucinewgame: {err}"
                    )));
                    return;
                }
            }
            self.set_state(EngineState::Ready);
            if let Some(request) = self.pending_analyze.take() {
                self.launch(request);
            } else if let Some(request) = self.resume.take() {
                self.launch(request);
            }
        } else {
            let Some(active) = self.active.take() else {
                return;
            };
            self.search_stop_deadline = None;
            self.set_state(EngineState::Ready);
            self.emit(
                EngineEventKind::BestMove { best, ponder },
                Some(active.search_id),
            );
        }
    }

    fn clear_search_activity(&mut self) {
        self.active = None;
        self.canceling = false;
        self.search_stop_deadline = None;
        self.pending_analyze = None;
        self.resume = None;
        self.pending_options.clear();
        self.pending_new_game = false;
    }

    fn begin_exit(&mut self, reason: ExitReason, shutdown: bool, timeout: Duration) {
        if self.pending_exit.is_some() || self.process.is_none() {
            if shutdown {
                self.shutdown = true;
            }
            return;
        }
        let was_searching = self.active.is_some();
        self.clear_search_activity();
        self.deferred.clear();
        self.handshake_deadline = None;
        if !matches!(&reason, ExitReason::UserKill) && was_searching {
            let _ = self.send_line("stop");
        }
        let _ = self.send_line("quit");
        self.set_state(EngineState::Stopping);
        if shutdown {
            self.shutdown = true;
        }
        self.pending_exit = Some(PendingExit { reason, shutdown });
        self.exit_deadline = Some(Instant::now() + timeout);
    }

    fn fail_process(&mut self, reason: ExitReason) {
        let status = self
            .process
            .take()
            .and_then(|mut process| process.force_kill_and_reap());
        self.finish_exit(reason, status);
    }

    fn finish_exit(&mut self, reason: ExitReason, status: Option<String>) {
        self.clear_search_activity();
        self.pending_exit = None;
        self.exit_deadline = None;
        self.handshake_deadline = None;
        self.search_stop_deadline = None;
        self.deferred.clear();
        if let Some(status) = status {
            self.system_log(&format!("engine process ended ({status})"));
        }
        if reason.is_failure() {
            self.set_state(EngineState::Failed);
            self.emit(EngineEventKind::Failed(reason), None);
        } else {
            self.set_state(EngineState::Exited);
            self.emit(EngineEventKind::Exited(reason), None);
        }
    }

    fn on_handshake_timeout(&mut self) {
        self.handshake_deadline = None;
        self.fail_process(ExitReason::HandshakeTimeout);
    }

    fn on_search_stop_timeout(&mut self) {
        self.search_stop_deadline = None;
        self.fail_process(ExitReason::ProtocolError(String::from(
            "engine did not answer stop within timeout",
        )));
    }

    fn on_exit_timeout(&mut self) {
        let Some(pending) = self.pending_exit.take() else {
            self.exit_deadline = None;
            return;
        };
        self.exit_deadline = None;
        let status = self
            .process
            .take()
            .and_then(|mut process| process.force_kill_and_reap());
        self.system_log("engine did not exit before the grace period; force-killed");
        if pending.shutdown {
            self.shutdown = true;
        }
        self.finish_exit(pending.reason, status);
    }

    fn on_output_eof(&mut self) {
        if self.process.is_none() {
            return;
        }
        let status = self
            .process
            .take()
            .and_then(|mut process| process.reap_after_eof());
        if let Some(pending) = self.pending_exit.take() {
            if pending.shutdown {
                self.shutdown = true;
            }
            self.finish_exit(pending.reason, status);
        } else {
            let suffix = match &status {
                Some(status) => format!(" ({status})"),
                None => String::new(),
            };
            let message = if self.state == EngineState::Handshaking {
                format!("engine exited during handshake{suffix}")
            } else {
                format!("engine exited unexpectedly{suffix}")
            };
            self.finish_exit(ExitReason::Crash(message), None);
        }
    }
}

fn setoption_line(name: &str, value: Option<&str>) -> String {
    match value {
        Some(value) => format!("setoption name {name} value {value}"),
        None => format!("setoption name {name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setoption_formats_value_and_button() {
        assert_eq!(
            setoption_line("Hash", Some("64")),
            "setoption name Hash value 64"
        );
        assert_eq!(setoption_line("Clear Hash", None), "setoption name Clear Hash");
    }

    #[test]
    fn bounded_inbox_rejects_extra_commands() {
        let inbox = Inbox::new();
        for index in 0..MAX_PENDING_COMMANDS {
            assert!(inbox
                .push_command(Command::SetDebug(index % 2 == 0))
                .is_ok());
        }
        assert!(inbox.push_command(Command::Stop).is_err());
        inbox.request_shutdown();
        assert!(inbox.shutdown_requested());
    }
}
