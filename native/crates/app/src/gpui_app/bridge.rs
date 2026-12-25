//! Runtime bridge wiring for the GPUI shell.
//!
//! Owns the engine supervisor for the process lifetime and exposes the
//! handles/services the shell needs (engine commands/events, resource paths,
//! and platform open/reveal services).

use std::sync::Arc;

use engine::{EngineSupervisor, EventReceiver, SupervisorHandle};
use gpui::Global;
use platform::dialogs::{Opener, SystemOpener};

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
}

impl Global for ShellRuntime {}

impl ShellRuntime {
    pub fn new() -> Self {
        let engine_supervisor = EngineSupervisor::new();
        let engine_handle = engine_supervisor.handle();
        let engine_receiver = engine_supervisor.subscribe();
        let resources = ResourcePaths::discover();
        let opener: Arc<dyn Opener> = Arc::new(SystemOpener::new());
        Self {
            engine_supervisor,
            engine_handle,
            engine_receiver,
            resources,
            opener,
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

    /// Explicit shutdown hook; `Drop` on the owned supervisor is the fallback.
    pub fn shutdown(&self) {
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
pub fn install_runtime(cx: &mut gpui::App) -> EventReceiver {
    if cx.try_global::<ShellRuntime>().is_none() {
        cx.set_global(ShellRuntime::new());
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
