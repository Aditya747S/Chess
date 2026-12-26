//! Integration tests driving the scripted `fake_uci` binary.

use std::path::PathBuf;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::{Duration, Instant};

use engine::{
    EVENT_QUEUE_CAPACITY, EngineConfig, EngineEvent, EngineEventKind, EngineId, EngineState,
    EngineSupervisor, EventReceiver, ExitReason, Generation, Limits, LOG_CAPACITY, LogKind,
    MAX_LINE_BYTES, OwnerTag, START_FEN, Score, SearchRequest, SupervisorHandle,
};

const TIMEOUT: Duration = Duration::from_secs(4);

fn fake_path() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_fake_uci"))
}

fn config(id: u64, mode: &str) -> EngineConfig {
    let mut config = EngineConfig::new(EngineId(id), fake_path());
    config.args = vec![mode.to_owned()];
    config.handshake_timeout = Duration::from_millis(1_000);
    config.stop_timeout = Duration::from_millis(180);
    config
}

fn depth_limits(depth: u32) -> Limits {
    Limits {
        depth: Some(depth),
        ..Limits::default()
    }
}

fn search(search_id: u64, owner: u64, limits: Limits) -> SearchRequest {
    SearchRequest::new(search_id, OwnerTag(owner), START_FEN, limits)
}

fn collect_until(
    rx: &EventReceiver,
    timeout: Duration,
    mut predicate: impl FnMut(&EngineEvent) -> bool,
) -> Vec<EngineEvent> {
    let deadline = Instant::now() + timeout;
    let mut events = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            panic!("timed out waiting for engine event; last events: {:?}", events.last());
        }
        match rx.recv_timeout(remaining) {
            Ok(event) => {
                let done = predicate(&event);
                events.push(event);
                if done {
                    return events;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                panic!("timed out waiting for engine event; last events: {:?}", events.last())
            }
            Err(RecvTimeoutError::Disconnected) => {
                panic!("event stream closed before expected event; events: {events:?}")
            }
        }
    }
}

fn wait_ready(
    rx: &EventReceiver,
    id: EngineId,
    generation: Generation,
) -> Vec<EngineEvent> {
    collect_until(rx, TIMEOUT, |event| {
        event.engine_id == id
            && event.generation == generation
            && matches!(&event.kind, EngineEventKind::Ready(_))
    })
}

fn wait_pid(handle: &SupervisorHandle, id: EngineId) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(pid) = handle.pid(id) {
            return pid;
        }
        assert!(Instant::now() < deadline, "engine never registered a pid");
        thread::sleep(Duration::from_millis(5));
    }
}

fn sent_lines(handle: &SupervisorHandle, id: EngineId) -> Vec<String> {
    handle
        .log_snapshot(id)
        .into_iter()
        .filter(|line| line.kind == LogKind::Sent)
        .map(|line| line.text.as_ref().to_owned())
        .collect()
}

fn state_changes(events: &[EngineEvent]) -> Vec<EngineState> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            EngineEventKind::StateChanged(state) => Some(*state),
            _ => None,
        })
        .collect()
}

#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "kill"]
    fn test_kill(pid: i32, sig: i32) -> i32;
}

#[cfg(unix)]
fn process_exists(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    // SAFETY: signal 0 only queries whether the process exists.
    unsafe { test_kill(pid as i32, 0) == 0 }
}

#[cfg(not(unix))]
fn process_exists(_pid: u32) -> bool {
    false
}

fn assert_process_gone(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while process_exists(pid) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!process_exists(pid), "child process {pid} is still alive");
}

#[test]
fn configured_options_are_applied_before_ready() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(17);
    let mut engine_config = config(17, "normal");
    engine_config
        .options
        .insert("Marker".to_owned(), "77".to_owned());
    let generation = handle.start(engine_config).unwrap();
    wait_ready(&rx, id, generation);

    let sent = sent_lines(&handle, id);
    let option_index = sent
        .iter()
        .position(|line| line == "setoption name Marker value 77")
        .expect("configured option sent");
    let uci_index = sent.iter().position(|line| line == "uci").unwrap();
    let ready_index = sent.iter().position(|line| line == "isready").unwrap();
    assert!(uci_index < option_index, "{sent:?}");
    assert!(option_index < ready_index, "{sent:?}");

    handle
        .analyze(id, search(1, 1, depth_limits(2)))
        .unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation
            && event.search_id == Some(1)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    assert!(events.iter().any(|event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if info.score == Some(Score::Cp(77))
                && info.pv.first().map(String::as_str) == Some("d2d4"))
    }));
    supervisor.shutdown();
}

#[test]
fn handshake_reports_ready_and_identity() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(1);
    let generation = handle.start(config(1, "normal")).unwrap();

    let events = wait_ready(&rx, id, generation);
    let ready = events.last().unwrap();
    assert_eq!(ready.engine_id, id);
    assert_eq!(ready.generation, generation);
    let EngineEventKind::Ready(info) = &ready.kind else {
        panic!("expected Ready event");
    };
    assert_eq!(info.name, "FakeFish 1.0");
    assert_eq!(info.author, "Tests");
    assert_eq!(info.options.len(), 3);
    assert_eq!(
        state_changes(&events),
        vec![
            EngineState::Starting,
            EngineState::Handshaking,
            EngineState::Ready
        ]
    );
    let sent = sent_lines(&handle, id);
    assert!(sent.iter().any(|line| line == "uci"));
    assert!(sent.iter().any(|line| line == "isready"));
    supervisor.shutdown();
}

#[test]
fn analysis_events_and_bestmove() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(2);
    let generation = handle.start(config(2, "normal")).unwrap();
    wait_ready(&rx, id, generation);

    handle
        .analyze(id, search(7, 1, depth_limits(4)))
        .unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation
            && event.search_id == Some(7)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    let best = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::BestMove { best, ponder } => {
                Some((event.search_id, best.clone(), ponder.clone()))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(best.0, Some(7));
    assert_eq!(best.1.as_deref(), Some("d2d4"));
    assert_eq!(best.2.as_deref(), Some("d7d5"));

    let analyses: Vec<&EngineEvent> = events
        .iter()
        .filter(|event| matches!(&event.kind, EngineEventKind::AnalysisInfo(_)))
        .collect();
    assert!(!analyses.is_empty());
    assert!(analyses
        .iter()
        .all(|event| event.search_id == Some(7) && event.generation == generation));
    assert!(analyses.iter().any(|event| match &event.kind {
        EngineEventKind::AnalysisInfo(info) => {
            info.pv.first().map(String::as_str) == Some("d2d4")
                && info.score == Some(Score::Cp(0))
        }
        _ => false,
    }));
    assert!(state_changes(&events).contains(&EngineState::Searching));
    assert!(state_changes(&events).contains(&EngineState::Ready));
    supervisor.shutdown();
}

#[test]
fn analyze_replaces_prior_search_and_drops_stale_output() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(3);
    let generation = handle.start(config(3, "normal")).unwrap();
    wait_ready(&rx, id, generation);

    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if event.search_id == Some(1) && !info.pv.is_empty())
    });

    handle
        .analyze(id, search(2, 1, depth_limits(4)))
        .unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation
            && event.search_id == Some(2)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    assert!(!events.iter().any(|event| {
        event.generation == generation
            && event.search_id == Some(1)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    }));
    assert!(!events.iter().any(|event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if event.search_id == Some(1) && info.score == Some(Score::Cp(99)))
    }));
    assert!(events.iter().any(|event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
            && event.search_id == Some(2)
    }));
    assert!(state_changes(&events).contains(&EngineState::Stopping));

    let sent = sent_lines(&handle, id);
    let stop = sent
        .iter()
        .position(|line| line == "stop")
        .expect("stop was sent");
    let second_go = sent
        .iter()
        .position(|line| line == "go depth 4")
        .expect("second search was sent");
    assert!(stop < second_go, "{sent:?}");
    supervisor.shutdown();
}

#[test]
fn option_change_while_searching_stops_applies_and_resumes() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(4);
    let generation = handle.start(config(4, "normal")).unwrap();
    wait_ready(&rx, id, generation);

    handle
        .analyze(id, search(4, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if event.search_id == Some(4)
                && info.score == Some(Score::Cp(30))
                && !info.pv.is_empty())
    });

    handle.set_option(id, "Marker", "55").unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if event.generation == generation
                && event.search_id == Some(4)
                && info.score == Some(Score::Cp(55)))
    });
    assert!(!events.iter().any(|event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if event.search_id == Some(4) && info.score == Some(Score::Cp(99)))
    }));

    let sent = sent_lines(&handle, id);
    let stop = sent
        .iter()
        .position(|line| line == "stop")
        .expect("stop was sent");
    let option = sent
        .iter()
        .position(|line| line == "setoption name Marker value 55")
        .expect("option was applied");
    let goes: Vec<usize> = sent
        .iter()
        .enumerate()
        .filter(|(_, line)| line.as_str() == "go infinite")
        .map(|(index, _)| index)
        .collect();
    assert!(goes.len() >= 2, "{sent:?}");
    let resumed_go = *goes.last().unwrap();
    assert!(stop < option, "{sent:?}");
    assert!(option < resumed_go, "{sent:?}");
    supervisor.shutdown();
}

#[test]
fn kill_is_immediate_while_streaming_and_clears_owner_state() {
    let mut engine_config = config(5, "slow_stop");
    // kill must not wait for stop_timeout (or any grace) when the busy engine
    // ignores quit.
    engine_config.stop_timeout = Duration::from_millis(1_500);
    assert_eq!(engine_config.kill_grace, Duration::ZERO);

    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(5);
    let generation = handle.start(engine_config).unwrap();
    wait_ready(&rx, id, generation);
    let pid = wait_pid(&handle, id);

    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
            && event.search_id == Some(1)
    });

    let started = Instant::now();
    handle.kill(id).unwrap();
    let events = collect_until(&rx, Duration::from_millis(500), |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Exited(_))
    });
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "kill waited instead of force-killing immediately"
    );
    assert!(state_changes(&events).contains(&EngineState::Exited));
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Exited(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(reason, ExitReason::UserKill);
    let sent = sent_lines(&handle, id);
    assert!(sent.iter().any(|line| line == "quit"), "{sent:?}");
    assert!(!sent.iter().any(|line| line == "stop"), "{sent:?}");
    assert!(handle.pid(id).is_none());
    assert_process_gone(pid);

    // Owner/running state was cleared: the worker ignores further searches.
    handle
        .analyze(id, search(2, 1, depth_limits(2)))
        .unwrap();
    thread::sleep(Duration::from_millis(30));
    supervisor.shutdown();
}

#[test]
fn stop_waits_grace_then_force_kills_with_user_stop_reason() {
    let mut engine_config = config(6, "slow_stop");
    engine_config.stop_timeout = Duration::from_millis(120);

    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(6);
    let generation = handle.start(engine_config).unwrap();
    wait_ready(&rx, id, generation);
    let pid = wait_pid(&handle, id);

    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
            && event.search_id == Some(1)
    });

    handle.stop(id).unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Exited(_))
    });
    assert!(state_changes(&events).contains(&EngineState::Stopping));
    assert!(state_changes(&events).contains(&EngineState::Exited));
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Exited(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(reason, ExitReason::UserStop);
    assert!(handle.pid(id).is_none());
    assert_process_gone(pid);
    supervisor.shutdown();
}

#[test]
fn crash_during_search_is_exited_with_crash_reason() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(7);
    let generation = handle.start(config(7, "crash_on_go")).unwrap();
    wait_ready(&rx, id, generation);
    let pid = wait_pid(&handle, id);

    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Exited(_))
    });
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Exited(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(&reason, ExitReason::Crash(message) if message.contains("exited unexpectedly")),
        "unexpected reason: {reason:?}"
    );
    assert!(state_changes(&events).contains(&EngineState::Exited));
    assert!(handle.pid(id).is_none());
    assert_process_gone(pid);
    supervisor.shutdown();
}

#[test]
fn handshake_timeout_fails_and_reaps_child() {
    let mut engine_config = config(8, "hang_handshake");
    engine_config.handshake_timeout = Duration::from_millis(200);
    engine_config.stop_timeout = Duration::from_millis(100);

    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(8);
    let generation = handle.start(engine_config).unwrap();
    let pid = wait_pid(&handle, id);

    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Failed(_))
    });
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Failed(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(reason, ExitReason::HandshakeTimeout);
    assert!(state_changes(&events).contains(&EngineState::Failed));
    assert!(handle.pid(id).is_none());
    assert_process_gone(pid);
    supervisor.shutdown();
}

#[test]
fn spawn_failure_reports_failed_with_spawn_error() {
    let missing = std::env::temp_dir().join("chess-engine-missing-for-engine-tests");
    let mut engine_config = EngineConfig::new(EngineId(9), missing);
    engine_config.handshake_timeout = Duration::from_millis(100);

    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(9);
    let generation = handle.start(engine_config).unwrap();

    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Failed(_))
    });
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Failed(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(&reason, ExitReason::SpawnError(message) if message.contains("could not start")),
        "unexpected reason: {reason:?}"
    );
    assert!(state_changes(&events).contains(&EngineState::Failed));
    assert!(handle.pid(id).is_none());
    supervisor.shutdown();
}

#[test]
fn malformed_output_fails_with_protocol_error() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(10);
    let generation = handle.start(config(10, "garbage")).unwrap();

    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Failed(_))
    });
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Failed(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(&reason, ExitReason::ProtocolError(message) if message.contains("malformed")),
        "unexpected reason: {reason:?}"
    );
    assert!(state_changes(&events).contains(&EngineState::Failed));
    assert!(handle.pid(id).is_none());
    supervisor.shutdown();
}

#[test]
fn stale_generation_events_are_dropped() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(11);

    let first_generation = handle.start(config(11, "normal")).unwrap();
    wait_ready(&rx, id, first_generation);
    let first_pid = wait_pid(&handle, id);
    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(info)
            if event.generation == first_generation
                && event.search_id == Some(1)
                && !info.pv.is_empty())
    });

    let second_generation = handle.start(config(11, "normal")).unwrap();
    assert!(second_generation > first_generation);
    handle
        .analyze(id, search(2, 2, depth_limits(4)))
        .unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.engine_id == id
            && event.generation == second_generation
            && event.search_id == Some(2)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    assert!(!events.iter().any(|event| {
        event.generation == first_generation
            && matches!(
                &event.kind,
                EngineEventKind::AnalysisInfo(_) | EngineEventKind::BestMove { .. }
            )
    }));
    assert!(!events.iter().any(|event| {
        event.generation == second_generation && event.search_id == Some(1)
    }));
    assert_process_gone(first_pid);
    let second_pid = wait_pid(&handle, id);
    assert_ne!(first_pid, second_pid);
    supervisor.shutdown();
}

#[test]
fn flood_is_bounded_and_critical_bestmove_survives() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let draining = handle.subscribe();
    let ignored = handle.subscribe();
    let id = EngineId(12);
    let generation = handle.start(config(12, "flood")).unwrap();
    wait_ready(&draining, id, generation);

    handle
        .analyze(id, search(9, 1, depth_limits(2)))
        .unwrap();
    let events = collect_until(&draining, Duration::from_secs(8), |event| {
        event.generation == generation
            && event.search_id == Some(9)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    let best = events.iter().find_map(|event| match &event.kind {
        EngineEventKind::BestMove { best, .. } => best.clone(),
        _ => None,
    });
    assert_eq!(best.as_deref(), Some("e2e4"));

    let queued = ignored.drain();
    assert!(
        queued.len() <= EVENT_QUEUE_CAPACITY,
        "subscriber queue exceeded capacity: {}",
        queued.len()
    );
    assert!(
        queued.iter().any(|event| {
            event.generation == generation
                && event.search_id == Some(9)
                && matches!(&event.kind, EngineEventKind::BestMove { .. })
        }),
        "critical BestMove was evicted from the bounded queue"
    );

    let log = handle.log(id).expect("log ring exists");
    let snapshot = log.snapshot();
    assert!(!snapshot.is_empty());
    assert!(snapshot.len() <= LOG_CAPACITY);
    assert!(snapshot
        .iter()
        .all(|line| line.text.len() <= MAX_LINE_BYTES));
    supervisor.shutdown();
    let after_exit = handle.log(id).expect("log retained after shutdown");
    let snapshot = after_exit.snapshot();
    assert!(!snapshot.is_empty());
    assert!(snapshot.len() <= LOG_CAPACITY);
}

#[test]
fn cancellation_timeout_kills_engine_that_ignores_stop() {
    let mut engine_config = config(13, "slow_stop");
    engine_config.stop_timeout = Duration::from_millis(120);

    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(13);
    let generation = handle.start(engine_config).unwrap();
    wait_ready(&rx, id, generation);
    let pid = wait_pid(&handle, id);

    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
            && event.search_id == Some(1)
    });

    handle
        .analyze(id, search(2, 1, depth_limits(4)))
        .unwrap();
    let events = collect_until(&rx, TIMEOUT, |event| {
        event.generation == generation && matches!(&event.kind, EngineEventKind::Failed(_))
    });
    let reason = events
        .iter()
        .find_map(|event| match &event.kind {
            EngineEventKind::Failed(reason) => Some(reason.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(&reason, ExitReason::ProtocolError(message) if message.contains("stop")),
        "unexpected reason: {reason:?}"
    );
    assert!(state_changes(&events).contains(&EngineState::Failed));
    assert!(!events
        .iter()
        .any(|event| matches!(&event.kind, EngineEventKind::BestMove { .. })));
    assert!(handle.pid(id).is_none());
    assert_process_gone(pid);
    supervisor.shutdown();
}

#[test]
fn shutdown_force_kills_children_immediately() {
    let mut engine_config = config(14, "slow_stop");
    // Even a long stop timeout is not waited on during shutdown.
    engine_config.stop_timeout = Duration::from_millis(1_500);

    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(14);
    let generation = handle.start(engine_config).unwrap();
    wait_ready(&rx, id, generation);
    let pid = wait_pid(&handle, id);
    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
            && event.search_id == Some(1)
    });
    assert!(process_exists(pid));

    let started = Instant::now();
    supervisor.shutdown();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "shutdown waited instead of force-killing immediately"
    );
    assert!(handle.pid(id).is_none());
    assert_process_gone(pid);

    let events = collect_until(&rx, Duration::from_millis(300), |event| {
        event.generation == generation
            && matches!(&event.kind, EngineEventKind::Exited(ExitReason::AppShutdown))
    });
    assert!(events.iter().any(|event| {
        matches!(&event.kind, EngineEventKind::Exited(ExitReason::AppShutdown))
    }));
}

#[test]
fn drop_force_kills_all_children() {
    let (first_pid, second_pid) = {
        let supervisor = EngineSupervisor::new();
        let handle = supervisor.handle();
        let rx = handle.subscribe();
        let first_id = EngineId(15);
        let second_id = EngineId(18);
        let mut first_config = config(15, "slow_stop");
        first_config.stop_timeout = Duration::from_millis(1_500);
        let mut second_config = config(18, "slow_stop");
        second_config.stop_timeout = Duration::from_millis(1_500);
        let first_generation = handle.start(first_config).unwrap();
        wait_ready(&rx, first_id, first_generation);
        let second_generation = handle.start(second_config).unwrap();
        wait_ready(&rx, second_id, second_generation);
        let first_pid = wait_pid(&handle, first_id);
        let second_pid = wait_pid(&handle, second_id);
        handle
            .analyze(first_id, search(1, 1, Limits::default()))
            .unwrap();
        handle
            .analyze(second_id, search(2, 2, Limits::default()))
            .unwrap();
        let mut seen_first = false;
        let mut seen_second = false;
        collect_until(&rx, TIMEOUT, |event| {
            if matches!(&event.kind, EngineEventKind::AnalysisInfo(_)) {
                if event.search_id == Some(1) {
                    seen_first = true;
                } else if event.search_id == Some(2) {
                    seen_second = true;
                }
            }
            seen_first && seen_second
        });
        (first_pid, second_pid)
    };
    assert_process_gone(first_pid);
    assert_process_gone(second_pid);
}

#[test]
fn restart_while_stop_is_exiting_force_kills_old_generation() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(19);

    let mut slow = config(19, "slow_stop");
    slow.stop_timeout = Duration::from_millis(1_500);
    let first_generation = handle.start(slow).unwrap();
    wait_ready(&rx, id, first_generation);
    let first_pid = wait_pid(&handle, id);
    handle
        .analyze(id, search(1, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
            && event.generation == first_generation
            && event.search_id == Some(1)
    });

    // Start graceful stop; it would wait stop_timeout for the engine to honour
    // quit. Immediately restart the same engine id instead.
    handle.stop(id).unwrap();
    let second_generation = handle.start(config(19, "normal")).unwrap();
    assert!(second_generation > first_generation);
    handle
        .analyze(id, search(2, 2, depth_limits(3)))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        event.engine_id == id
            && event.generation == second_generation
            && event.search_id == Some(2)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    assert_process_gone(first_pid);
    let second_pid = wait_pid(&handle, id);
    assert_ne!(first_pid, second_pid);
    supervisor.shutdown();
    assert_process_gone(second_pid);
}

#[test]
fn rapid_restart_replaces_busy_engine_and_reaps_old_child() {
    let supervisor = EngineSupervisor::new();
    let handle = supervisor.handle();
    let rx = handle.subscribe();
    let id = EngineId(16);
    let mut last_generation = Generation(0);

    for round in 1..=3u64 {
        let generation = handle.start(config(16, "normal")).unwrap();
        assert!(generation > last_generation);
        last_generation = generation;
        handle
            .analyze(id, search(round, 1, depth_limits(2)))
            .unwrap();
        collect_until(&rx, TIMEOUT, |event| {
            event.engine_id == id
                && event.generation == generation
                && event.search_id == Some(round)
                && matches!(&event.kind, EngineEventKind::BestMove { .. })
        });
    }

    // Restart while the current generation is busy searching.
    let busy_generation = last_generation;
    handle
        .analyze(id, search(10, 1, Limits::default()))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        event.generation == busy_generation
            && event.search_id == Some(10)
            && matches!(&event.kind, EngineEventKind::AnalysisInfo(_))
    });
    let old_pid = wait_pid(&handle, id);

    let new_generation = handle.start(config(16, "normal")).unwrap();
    assert!(new_generation > busy_generation);
    handle
        .analyze(id, search(11, 2, depth_limits(3)))
        .unwrap();
    collect_until(&rx, TIMEOUT, |event| {
        event.engine_id == id
            && event.generation == new_generation
            && event.search_id == Some(11)
            && matches!(&event.kind, EngineEventKind::BestMove { .. })
    });
    assert_process_gone(old_pid);
    let current_pid = wait_pid(&handle, id);
    assert_ne!(old_pid, current_pid);
    supervisor.shutdown();
    assert_process_gone(current_pid);
}
