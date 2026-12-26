//! Runtime bridge wiring for the GPUI shell.
//!
//! Owns the engine supervisor for the process lifetime and exposes the
//! handles/services the shell needs (engine commands/events, resource paths,
//! platform open/reveal services, single-instance handoff, launch events and
//! the rotating app log).

use std::sync::{Arc, Mutex};

use engine::{EngineSupervisor, EventReceiver, SupervisorHandle};
use gpui::Global;
use platform::dialogs::{Opener, SystemOpener};
use platform::instance::SingleInstance;
use platform::launch::{LaunchEvent, launch_events_from_handoff};
use platform::logging::{LogLevel, RotatingLogFile, now_unix_secs};
use platform::paths::AppPaths;

use crate::resources::ResourcePaths;

/// Process-lifetime runtime services installed as a GPUI global.
///
/// The `EngineSupervisor` is owned here (not leaked) so its `Drop` shuts down
/// and reaps engine child processes when the app exits.
pub struct ShellRuntime {
    engine_supervisor: EngineSupervisor,
    engine_handle: SupervisorHandle,
    engine_receiver: EventReceiver,
    resources: ResourcePaths,
    opener: Arc<dyn Opener>,
    instance: Mutex<Option<SingleInstance>>,
    pending_launch: Mutex<Vec<LaunchEvent>>,
    log: Mutex<Option<RotatingLogFile>>,
}

impl Global for ShellRuntime {}

impl ShellRuntime {
    pub fn new() -> Self {
        Self::with_services(
            ResourcePaths::discover(),
            None,
            None,
            Vec::new(),
        )
    }

    pub fn with_services(
        resources: ResourcePaths,
        instance: Option<SingleInstance>,
        log: Option<RotatingLogFile>,
        pending_launch: Vec<LaunchEvent>,
    ) -> Self {
        let engine_supervisor = EngineSupervisor::new();
        let engine_handle = engine_supervisor.handle();
        let engine_receiver = engine_supervisor.subscribe();
        let opener: Arc<dyn Opener> = Arc::new(SystemOpener::new());
        Self {
            engine_supervisor,
            engine_handle,
            engine_receiver,
            resources,
            opener,
            instance: Mutex::new(instance),
            pending_launch: Mutex::new(pending_launch),
            log: Mutex::new(log),
        }
    }

    pub fn engine_handle(&self) -> &SupervisorHandle {
        &self.engine_handle
    }

    pub fn engine_receiver(&self) -> EventReceiver {
        self.engine_receiver.clone()
    }

    pub fn resources(&self) -> &ResourcePaths {
        &self.resources
    }

    pub fn opener(&self) -> &Arc<dyn Opener> {
        &self.opener
    }

    /// Logs one line to the rotating app log (`chess.log`); no secrets.
    pub fn log(&self, level: LogLevel, target: &str, message: &str) {
        if let Ok(mut guard) = self.log.lock() {
            if let Some(log) = guard.as_mut() {
                let _ = log.write_line(level, target, message, now_unix_secs());
            }
        }
    }

    /// Drains queued launch events and polls the single-instance listener for
    /// second-instance handoffs. Returns all new events in order.
    pub fn take_launch_events(&self) -> Vec<LaunchEvent> {
        let mut events = self
            .pending_launch
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default();
        let payloads = {
            let Ok(instance) = self.instance.lock() else {
                return events;
            };
            match instance.as_ref() {
                Some(instance) => instance.poll().unwrap_or_default(),
                None => Vec::new(),
            }
        };
        for payload in payloads {
            match launch_events_from_handoff(&payload) {
                Ok(mut forwarded) => events.append(&mut forwarded),
                Err(err) => self.log(
                    LogLevel::Warn,
                    "instance",
                    &format!("invalid handoff payload: {err}"),
                ),
            }
        }
        events
    }

    /// Explicit shutdown hook; `Drop` on the owned supervisor is the fallback.
    pub fn shutdown(&self) {
        self.log(LogLevel::Info, "chess", "Shutting down");
        self.engine_supervisor.shutdown();
    }
}

impl Default for ShellRuntime {
    fn default() -> Self {
        Self::new()
    }
}

/// Installs the runtime global if absent and returns the engine event receiver
/// that should be wired into the shell view.
pub fn install_runtime(
    cx: &mut gpui::App,
    resources: ResourcePaths,
    instance: Option<SingleInstance>,
    log: Option<RotatingLogFile>,
    pending_launch: Vec<LaunchEvent>,
) -> EventReceiver {
    if cx.try_global::<ShellRuntime>().is_none() {
        cx.set_global(ShellRuntime::with_services(
            resources,
            instance,
            log,
            pending_launch,
        ));
    }
    cx.global::<ShellRuntime>().engine_receiver()
}

/// Returns the engine command handle when runtime is installed.
pub fn engine_handle(cx: &gpui::App) -> Option<SupervisorHandle> {
    cx.try_global::<ShellRuntime>()
        .map(|runtime| runtime.engine_handle().clone())
}

/// Returns resolved resource paths when runtime is installed.
pub fn resources(cx: &gpui::App) -> Option<ResourcePaths> {
    cx.try_global::<ShellRuntime>()
        .map(|runtime| runtime.resources().clone())
}

/// Returns the system opener when runtime is installed.
pub fn opener(cx: &gpui::App) -> Option<Arc<dyn Opener>> {
    cx.try_global::<ShellRuntime>()
        .map(|runtime| Arc::clone(runtime.opener()))
}

/// Drains startup/second-instance launch events (CLI files, deep links).
pub fn take_launch_events(cx: &gpui::App) -> Vec<LaunchEvent> {
    cx.try_global::<ShellRuntime>()
        .map(|runtime| runtime.take_launch_events())
        .unwrap_or_default()
}

/// Writes a line to `<app log dir>/chess.log`.
pub fn log(cx: &gpui::App, level: LogLevel, target: &str, message: &str) {
    if let Some(runtime) = cx.try_global::<ShellRuntime>() {
        runtime.log(level, target, message);
    }
}

/// Seeds bundled data once startup paths/resources are known. Called from
/// `open_main_window`; kept here so tests can exercise it without GPUI.
pub fn seed_startup_data(paths: &AppPaths, resources: &ResourcePaths, settings: &mut platform::settings::LegacySettings) -> Vec<String> {
    crate::gpui_app::startup::seed_bundled_data(paths, resources, settings)
}
