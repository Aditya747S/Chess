//! Per-tab engine ownership and visibility matching v0.3.3 `EvalListener.tsx`,
//! `engines.ts`, `kibitzers.ts` and the engine-side process rules.
//!
//! This module is pure: it never spawns or signals a process. Callers register
//! a `HostKey` with the `engine::EngineId` / `Generation` returned by the
//! supervisor, feed `engine::EngineEvent`s in through [`EngineStateModel::apply_event`],
//! and ask this model what should be visible/owned/searching. Stale generation
//! and stale search events are rejected.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use engine::{
    EngineEvent, EngineEventKind, EngineId, EngineState, ExitReason, Generation,
    KibitzerCandidate, select_kibitzer,
};
use serde::{Deserialize, Serialize};

use crate::tabs::TabType;

pub const KIBITZER_SUFFIX: &str = "::kibitzer";
pub const MAX_EXPLAIN_ENGINES: usize = 8;

/// App/UI instance id. A kibitzer process running the same binary as another
/// engine gets its own id with `::kibitzer` appended (`kibitzers.ts`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InstanceId(String);

impl InstanceId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn engine(id: impl Into<String>) -> Self {
        Self::new(id)
    }

    pub fn kibitzer(base_id: &str) -> Self {
        if base_id.ends_with(KIBITZER_SUFFIX) {
            Self::new(base_id)
        } else {
            Self::new(format!("{base_id}{KIBITZER_SUFFIX}"))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_kibitzer(&self) -> bool {
        self.0.ends_with(KIBITZER_SUFFIX)
    }

    pub fn base_id(&self) -> &str {
        self.0.strip_suffix(KIBITZER_SUFFIX).unwrap_or(&self.0)
    }
}

impl fmt::Display for InstanceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for InstanceId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for InstanceId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

pub fn kibitzer_instance_id(engine_id: &str) -> InstanceId {
    InstanceId::kibitzer(engine_id)
}

pub fn is_kibitzer_instance(instance_id: &str) -> bool {
    instance_id.ends_with(KIBITZER_SUFFIX)
}

/// One configured engine from the app's engine list. `supervisor_id` maps the
/// app's string id to the engine crate's numeric `EngineId` so
/// `engine::select_kibitzer` can be reused without respawning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineEntry {
    pub id: String,
    pub supervisor_id: EngineId,
    pub local: bool,
    pub loaded: bool,
    pub supports_variant: bool,
}

impl EngineEntry {
    pub fn new(id: impl Into<String>, supervisor_id: impl Into<EngineId>) -> Self {
        Self {
            id: id.into(),
            supervisor_id: supervisor_id.into(),
            local: true,
            loaded: true,
            supports_variant: true,
        }
    }

    pub fn local(mut self, local: bool) -> Self {
        self.local = local;
        self
    }

    pub fn loaded(mut self, loaded: bool) -> Self {
        self.loaded = loaded;
        self
    }

    pub fn supports_variant(mut self, supports_variant: bool) -> Self {
        self.supports_variant = supports_variant;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GamePhase {
    #[default]
    SettingUp,
    Playing,
    GameOver,
}

/// Pure `kibitzerNeededAtom`: kibitzers only run for a live play game, never in
/// Position Setup, and only when a coach feature asks for one.
pub fn kibitzer_needed(
    tab_type: TabType,
    game_phase: GamePhase,
    position_setup_active: bool,
    coach_engine_wanted: bool,
) -> bool {
    tab_type == TabType::Play
        && game_phase == GamePhase::Playing
        && !position_setup_active
        && coach_engine_wanted
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainOwner {
    pub tab: String,
    pub engines: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessOwner {
    Analysis,
    Game,
    Kibitzer,
    ExplainMoves,
    DetachedEval,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OwnershipContext<'a> {
    pub position_setup_active: bool,
    pub kibitzer_needed: bool,
    pub configured_kibitzer_default: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostKey {
    pub tab: String,
    pub instance: InstanceId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineHost {
    pub tab: String,
    pub instance: InstanceId,
    pub supervisor_id: EngineId,
    pub generation: Generation,
    pub state: EngineState,
    pub search_id: Option<u64>,
    pub last_search_id: u64,
    pub last_exit: Option<ExitReason>,
}

impl EngineHost {
    pub fn is_searching(&self) -> bool {
        self.search_id.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreReason {
    UnknownHost,
    StaleGeneration,
    FutureGeneration,
    StaleSearch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventApply {
    Applied(HostKey),
    Ignored(IgnoreReason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KibitzerSelection {
    pub engine_id: String,
    pub process_id: InstanceId,
    pub supervisor_id: EngineId,
    pub second_process: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TabPlaying {
    engines: Vec<String>,
}

/// Pure per-tab engine ownership, visibility and search state.
#[derive(Clone, Debug, Default)]
pub struct EngineStateModel {
    engines: Vec<EngineEntry>,
    pinned_ids: Vec<String>,
    playing: BTreeMap<String, TabPlaying>,
    explain_owner: Option<ExplainOwner>,
    detached_engine_id: Option<String>,
    detached_enabled: bool,
    tab_enabled: BTreeMap<String, BTreeSet<String>>,
    tab_paused: BTreeSet<String>,
    hosts: BTreeMap<HostKey, EngineHost>,
    supervisor_index: BTreeMap<EngineId, HostKey>,
}

impl EngineStateModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_engines(engines: Vec<EngineEntry>) -> Self {
        let mut model = Self::new();
        model.set_engines(engines);
        model
    }

    /// Replaces the configured engine list, dropping duplicate ids or
    /// supervisor ids while keeping the caller's priority order.
    pub fn set_engines(&mut self, engines: Vec<EngineEntry>) {
        let mut ids = BTreeSet::new();
        let mut supervisor_ids = BTreeSet::new();
        self.engines = engines
            .into_iter()
            .filter(|entry| {
                ids.insert(entry.id.clone()) && supervisor_ids.insert(entry.supervisor_id)
            })
            .collect();
        // Drop stale per-tab enabled entries for engines no longer configured.
        let known: BTreeSet<String> = self.engines.iter().map(|e| e.id.clone()).collect();
        let mut empty_tabs = Vec::new();
        for (tab, enabled) in &mut self.tab_enabled {
            enabled.retain(|instance| {
                let base = instance
                    .strip_suffix(KIBITZER_SUFFIX)
                    .unwrap_or(instance.as_str());
                known.contains(base)
            });
            if enabled.is_empty() {
                empty_tabs.push(tab.clone());
            }
        }
        for tab in empty_tabs {
            self.tab_enabled.remove(&tab);
        }
        if self
            .detached_engine_id
            .as_ref()
            .is_some_and(|id| !known.contains(id))
        {
            self.detached_engine_id = None;
            self.detached_enabled = false;
        }
        // Drop playing/explain references to engines that no longer exist.
        let mut empty_playing = Vec::new();
        for (tab, playing) in &mut self.playing {
            playing.engines.retain(|id| known.contains(id));
            if playing.engines.is_empty() {
                empty_playing.push(tab.clone());
            }
        }
        for tab in empty_playing {
            self.playing.remove(&tab);
        }
        if let Some(owner) = &mut self.explain_owner {
            owner.engines.retain(|id| known.contains(id));
            if owner.engines.is_empty() {
                self.explain_owner = None;
            }
        }
    }

    pub fn engines(&self) -> &[EngineEntry] {
        &self.engines
    }

    pub fn set_pinned_ids<I>(&mut self, ids: I)
    where
        I: IntoIterator<Item = String>,
    {
        let mut seen = BTreeSet::new();
        self.pinned_ids = ids
            .into_iter()
            .filter(|id| !id.is_empty() && seen.insert(id.clone()))
            .collect();
    }

    pub fn pinned_ids(&self) -> &[String] {
        &self.pinned_ids
    }

    /// Stores the active game's playing engine ids for a tab (white, black).
    /// At most two engines can play a game in v0.3.3.
    pub fn set_playing<I>(&mut self, tab: impl Into<String>, active: bool, engines: I)
    where
        I: IntoIterator<Item = String>,
    {
        let tab = tab.into();
        if !active {
            self.playing.remove(&tab);
            return;
        }
        let mut ids = Vec::new();
        for id in engines {
            if !ids.contains(&id) {
                ids.push(id);
            }
            if ids.len() == 2 {
                break;
            }
        }
        if ids.is_empty() {
            self.playing.remove(&tab);
        } else {
            self.playing.insert(tab, TabPlaying { engines: ids });
        }
    }

    pub fn playing_ids(&self, tab: &str) -> Vec<String> {
        self.playing
            .get(tab)
            .map(|playing| playing.engines.clone())
            .unwrap_or_default()
    }

    pub fn is_playing_instance(&self, tab: &str, instance: &InstanceId) -> bool {
        self.playing
            .get(tab)
            .is_some_and(|playing| playing.engines.iter().any(|id| id.as_str() == instance.as_str()))
    }

    pub fn set_explain_owner(&mut self, owner: Option<ExplainOwner>) {
        self.explain_owner = owner.and_then(|owner| {
            let mut engines = Vec::new();
            for id in owner.engines {
                if !id.is_empty() && !engines.contains(&id) {
                    engines.push(id);
                }
                if engines.len() >= MAX_EXPLAIN_ENGINES {
                    break;
                }
            }
            if engines.is_empty() {
                None
            } else {
                Some(ExplainOwner {
                    tab: owner.tab,
                    engines,
                })
            }
        });
    }

    pub fn explain_owner(&self) -> Option<&ExplainOwner> {
        self.explain_owner.as_ref()
    }

    pub fn is_explain_owned(&self, tab: &str, instance: &InstanceId) -> bool {
        self.explain_owner.as_ref().is_some_and(|owner| {
            owner.tab == tab
                && owner
                    .engines
                    .iter()
                    .any(|id| id.as_str() == instance.as_str())
        })
    }

    pub fn set_detached_engine(&mut self, engine_id: Option<String>) {
        let next = engine_id.filter(|id| !id.is_empty());
        if self.detached_engine_id != next {
            self.detached_enabled = false;
        }
        self.detached_engine_id = next;
    }

    pub fn detached_engine_id(&self) -> Option<&str> {
        self.detached_engine_id.as_deref()
    }

    pub fn set_detached_enabled(&mut self, enabled: bool) {
        self.detached_enabled = enabled && self.detached_engine_id.is_some();
    }

    pub fn detached_enabled(&self) -> bool {
        self.detached_enabled
    }

    /// Process instance the detached eval uses in `tab`: the base engine unless
    /// that engine is playing, in which case a `::kibitzer` alias is used.
    pub fn detached_instance_for(&self, tab: &str) -> Option<InstanceId> {
        let engine_id = self.detached_engine_id.as_deref()?;
        let alias = self
            .playing_ids(tab)
            .iter()
            .any(|id| id.as_str() == engine_id);
        Some(if alias {
            InstanceId::kibitzer(engine_id)
        } else {
            InstanceId::engine(engine_id)
        })
    }

    pub fn set_analysis_enabled(
        &mut self,
        tab: impl Into<String>,
        instance_id: &str,
        enabled: bool,
    ) -> bool {
        if instance_id.is_empty() {
            return false;
        }
        let base = instance_id
            .strip_suffix(KIBITZER_SUFFIX)
            .unwrap_or(instance_id);
        if !self.engines.iter().any(|entry| entry.id.as_str() == base) {
            return false;
        }
        let tab = tab.into();
        if enabled {
            self.tab_enabled
                .entry(tab)
                .or_default()
                .insert(instance_id.to_owned());
        } else {
            let mut remove_tab = false;
            if let Some(enabled_set) = self.tab_enabled.get_mut(&tab) {
                enabled_set.remove(instance_id);
                remove_tab = enabled_set.is_empty();
            }
            if remove_tab {
                self.tab_enabled.remove(&tab);
            }
        }
        true
    }

    pub fn is_analysis_enabled(&self, tab: &str, instance_id: &str) -> bool {
        self.tab_enabled
            .get(tab)
            .is_some_and(|enabled| enabled.contains(instance_id))
    }

    /// Pausing a tab clears active search ids so late search results are stale.
    pub fn set_tab_paused(&mut self, tab: impl Into<String>, paused: bool) {
        let tab = tab.into();
        if paused {
            self.tab_paused.insert(tab.clone());
            for (key, host) in &mut self.hosts {
                if key.tab == tab {
                    host.search_id = None;
                }
            }
        } else {
            self.tab_paused.remove(&tab);
        }
    }

    pub fn is_tab_paused(&self, tab: &str) -> bool {
        self.tab_paused.contains(tab)
    }

    pub fn tab_searching(&self, tab: &str) -> Vec<InstanceId> {
        if self.tab_paused.contains(tab) {
            return Vec::new();
        }
        self.hosts
            .iter()
            .filter(|(key, host)| key.tab == tab && host.is_searching())
            .map(|(_, host)| host.instance.clone())
            .collect()
    }

    /// Registers or replaces the process backing `(tab, instance)`. The
    /// `supervisor_id`/`generation` come from the `EngineSupervisor::start`
    /// result; events from any other generation are rejected.
    pub fn register_host(
        &mut self,
        tab: impl Into<String>,
        instance: InstanceId,
        supervisor_id: EngineId,
        generation: Generation,
    ) -> HostKey {
        let tab = tab.into();
        let key = HostKey {
            tab: tab.clone(),
            instance: instance.clone(),
        };
        if let Some(existing) = self.hosts.get(&key) {
            if existing.supervisor_id != supervisor_id
                && self.supervisor_index.get(&existing.supervisor_id) == Some(&key)
            {
                self.supervisor_index.remove(&existing.supervisor_id);
            }
        }
        if let Some(previous) = self.supervisor_index.insert(supervisor_id, key.clone()) {
            if previous != key {
                self.hosts.remove(&previous);
            }
        }
        let host = EngineHost {
            tab,
            instance,
            supervisor_id,
            generation,
            state: EngineState::Starting,
            search_id: None,
            last_search_id: 0,
            last_exit: None,
        };
        self.hosts.insert(key.clone(), host);
        key
    }

    pub fn remove_host(&mut self, tab: &str, instance: &InstanceId) -> Option<EngineHost> {
        let key = HostKey {
            tab: tab.to_owned(),
            instance: instance.clone(),
        };
        let host = self.hosts.remove(&key)?;
        if self.supervisor_index.get(&host.supervisor_id) == Some(&key) {
            self.supervisor_index.remove(&host.supervisor_id);
        }
        Some(host)
    }

    /// Releases everything a closing tab owns (`releaseTab` / `killEngines`).
    pub fn release_tab(&mut self, tab: &str) -> usize {
        let keys: Vec<HostKey> = self
            .hosts
            .keys()
            .filter(|key| key.tab == tab)
            .cloned()
            .collect();
        for key in &keys {
            if let Some(host) = self.hosts.remove(key) {
                if self.supervisor_index.get(&host.supervisor_id) == Some(key) {
                    self.supervisor_index.remove(&host.supervisor_id);
                }
            }
        }
        self.tab_enabled.remove(tab);
        self.tab_paused.remove(tab);
        self.playing.remove(tab);
        if self
            .explain_owner
            .as_ref()
            .is_some_and(|owner| owner.tab == tab)
        {
            self.explain_owner = None;
        }
        keys.len()
    }

    pub fn host(&self, tab: &str, instance: &InstanceId) -> Option<&EngineHost> {
        self.hosts
            .get(&HostKey {
                tab: tab.to_owned(),
                instance: instance.clone(),
            })
    }

    pub fn host_for_supervisor(&self, supervisor_id: EngineId) -> Option<&EngineHost> {
        let key = self.supervisor_index.get(&supervisor_id)?;
        self.hosts.get(key)
    }

    pub fn hosts_for_tab(&self, tab: &str) -> Vec<&EngineHost> {
        self.hosts
            .iter()
            .filter(|(key, _)| key.tab == tab)
            .map(|(_, host)| host)
            .collect()
    }

    pub fn begin_search(&mut self, tab: &str, instance: &InstanceId, search_id: u64) -> bool {
        let Some(host) = self.hosts.get_mut(&HostKey {
            tab: tab.to_owned(),
            instance: instance.clone(),
        }) else {
            return false;
        };
        if matches!(host.state, EngineState::Exited | EngineState::Failed) {
            return false;
        }
        host.search_id = Some(search_id);
        host.last_search_id = host.last_search_id.max(search_id);
        true
    }

    pub fn cancel_search(&mut self, tab: &str, instance: &InstanceId) -> bool {
        let Some(host) = self.hosts.get_mut(&HostKey {
            tab: tab.to_owned(),
            instance: instance.clone(),
        }) else {
            return false;
        };
        host.search_id = None;
        true
    }

    /// Applies one supervisor event. Rejects unknown hosts, non-matching
    /// generations (stale or future) and stale search-scoped events.
    pub fn apply_event(&mut self, event: &EngineEvent) -> EventApply {
        let Some(key) = self.supervisor_index.get(&event.engine_id).cloned() else {
            return EventApply::Ignored(IgnoreReason::UnknownHost);
        };
        let Some(host) = self.hosts.get_mut(&key) else {
            return EventApply::Ignored(IgnoreReason::UnknownHost);
        };

        if event.generation < host.generation {
            return EventApply::Ignored(IgnoreReason::StaleGeneration);
        }
        if event.generation > host.generation {
            return EventApply::Ignored(IgnoreReason::FutureGeneration);
        }

        match &event.kind {
            EngineEventKind::Log { .. } => {}
            EngineEventKind::AnalysisInfo(_) => {
                if !search_matches(host, event.search_id) {
                    return EventApply::Ignored(IgnoreReason::StaleSearch);
                }
            }
            EngineEventKind::BestMove { .. } => {
                if !search_matches(host, event.search_id) {
                    return EventApply::Ignored(IgnoreReason::StaleSearch);
                }
                host.search_id = None;
                if matches!(
                    host.state,
                    EngineState::Searching | EngineState::Stopping
                ) {
                    host.state = EngineState::Ready;
                }
            }
            EngineEventKind::StateChanged(new_state) => {
                if *new_state == EngineState::Searching {
                    if let Some(search_id) = event.search_id {
                        if host.search_id != Some(search_id) {
                            if host.search_id.is_none() && search_id > host.last_search_id {
                                host.search_id = Some(search_id);
                                host.last_search_id = search_id;
                            } else {
                                return EventApply::Ignored(IgnoreReason::StaleSearch);
                            }
                        }
                    }
                } else if !matches!(*new_state, EngineState::Stopping) {
                    host.search_id = None;
                }
                host.state = *new_state;
            }
            EngineEventKind::Ready(_) => {
                host.state = EngineState::Ready;
                host.search_id = None;
                host.last_exit = None;
            }
            EngineEventKind::Exited(reason) | EngineEventKind::Failed(reason) => {
                host.state = if matches!(&event.kind, EngineEventKind::Failed(_)) {
                    EngineState::Failed
                } else {
                    EngineState::Exited
                };
                host.search_id = None;
                host.last_exit = Some(reason.clone());
            }
        }
        EventApply::Applied(key)
    }

    /// Pinned engines plus engines playing the game on the active tab; falls
    /// back to every engine when nothing is pinned and no game runs. An unknown
    /// pinned id does not resurrect the full list (`visibleEngines.test.ts`).
    pub fn visible_engine_ids(&self, active_tab: Option<&str>) -> Vec<String> {
        let playing = active_tab
            .map(|tab| self.playing_ids(tab))
            .unwrap_or_default();
        let pinned: BTreeSet<&str> = self.pinned_ids.iter().map(String::as_str).collect();
        let playing_set: BTreeSet<&str> = playing.iter().map(String::as_str).collect();
        if self.pinned_ids.is_empty() && playing_set.is_empty() {
            return self.engines.iter().map(|entry| entry.id.clone()).collect();
        }
        self.engines
            .iter()
            .filter(|entry| {
                pinned.contains(entry.id.as_str()) || playing_set.contains(entry.id.as_str())
            })
            .map(|entry| entry.id.clone())
            .collect()
    }

    /// Uses `engine::select_kibitzer` (v0.3.3 multi-owner rules) and maps the
    /// chosen target back to the app instance id, adding `::kibitzer` when a
    /// second process is needed.
    pub fn kibitzer_selection(
        &self,
        active_tab: Option<&str>,
        configured_default: Option<&str>,
    ) -> Option<KibitzerSelection> {
        let candidates: Vec<KibitzerCandidate> = self
            .engines
            .iter()
            .map(|entry| {
                KibitzerCandidate::new(
                    entry.supervisor_id,
                    entry.local,
                    entry.loaded,
                    entry.supports_variant,
                )
            })
            .collect();
        let playing_ids: Vec<EngineId> = active_tab
            .map(|tab| self.playing_ids(tab))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| {
                self.engines
                    .iter()
                    .find(|entry| entry.id.as_str() == id.as_str())
                    .map(|entry| entry.supervisor_id)
            })
            .collect();
        let default_supervisor = configured_default.and_then(|id| {
            self.engines
                .iter()
                .find(|entry| entry.id.as_str() == id)
                .map(|entry| entry.supervisor_id)
        });
        let target = select_kibitzer(&candidates, &playing_ids, default_supervisor)?;
        let entry = self
            .engines
            .iter()
            .find(|entry| entry.supervisor_id == target.engine_id)?;
        let process_id = if target.second_process {
            InstanceId::kibitzer(&entry.id)
        } else {
            InstanceId::engine(entry.id.clone())
        };
        Some(KibitzerSelection {
            engine_id: entry.id.clone(),
            process_id,
            supervisor_id: target.engine_id,
            second_process: target.second_process,
        })
    }

    /// Engines the EvalListener should mount for the active tab: loaded visible
    /// engines, the required kibitzer, and Explain Moves owned engines.
    pub fn analysis_instances(
        &self,
        active_tab: Option<&str>,
        kibitzer_needed: bool,
        configured_kibitzer_default: Option<&str>,
    ) -> Vec<InstanceId> {
        let visible: BTreeSet<String> = self
            .visible_engine_ids(active_tab)
            .into_iter()
            .collect();
        let mut out = Vec::new();
        for entry in &self.engines {
            if entry.loaded && visible.contains(&entry.id) {
                push_unique(&mut out, InstanceId::engine(entry.id.clone()));
            }
        }
        if kibitzer_needed {
            if let Some(selection) =
                self.kibitzer_selection(active_tab, configured_kibitzer_default)
            {
                push_unique(&mut out, selection.process_id);
            }
        }
        if let (Some(tab), Some(owner)) = (active_tab, self.explain_owner.as_ref()) {
            if owner.tab == tab {
                for engine_id in &owner.engines {
                    if self
                        .engines
                        .iter()
                        .any(|entry| entry.id.as_str() == engine_id.as_str())
                    {
                        push_unique(&mut out, InstanceId::engine(engine_id.clone()));
                    }
                }
            }
        }
        out
    }

    /// Effective owner for one process instance using the v0.3.3 priorities:
    /// Position Setup suspends everything; Explain Moves owns its process;
    /// a playing game owns its engine; a paused tab suspends analysis,
    /// kibitzer and detached-eval searches; then detached eval, kibitzer and
    /// enabled analysis.
    pub fn owner_of(
        &self,
        tab: &str,
        instance: &InstanceId,
        ctx: OwnershipContext<'_>,
    ) -> Option<ProcessOwner> {
        if ctx.position_setup_active {
            return None;
        }
        if self.is_explain_owned(tab, instance) {
            return Some(ProcessOwner::ExplainMoves);
        }
        if self.is_playing_instance(tab, instance) {
            return Some(ProcessOwner::Game);
        }
        if self.is_tab_paused(tab) {
            return None;
        }
        if self.detached_enabled {
            if let Some(detached) = self.detached_instance_for(tab) {
                if &detached == instance {
                    return Some(ProcessOwner::DetachedEval);
                }
            }
        }
        if ctx.kibitzer_needed {
            if let Some(selection) =
                self.kibitzer_selection(Some(tab), ctx.configured_kibitzer_default)
            {
                if &selection.process_id == instance {
                    return Some(ProcessOwner::Kibitzer);
                }
            }
        }
        if self.is_analysis_enabled(tab, instance.as_str()) {
            return Some(ProcessOwner::Analysis);
        }
        None
    }
}

fn push_unique(list: &mut Vec<InstanceId>, id: InstanceId) {
    if !list.contains(&id) {
        list.push(id);
    }
}

fn search_matches(host: &EngineHost, event_search_id: Option<u64>) -> bool {
    match (host.search_id, event_search_id) {
        (Some(active), Some(incoming)) => active == incoming,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::{EngineEvent, EngineEventKind, EngineInfo, EngineState, ExitReason};

    fn entry(id: &str, supervisor_id: u64) -> EngineEntry {
        EngineEntry::new(id, supervisor_id)
    }

    fn model() -> EngineStateModel {
        EngineStateModel::with_engines(vec![
            entry("a", 1),
            entry("b", 2),
            entry("c", 3),
        ])
    }

    fn event(
        engine_id: u64,
        generation: u64,
        search_id: Option<u64>,
        kind: EngineEventKind,
    ) -> EngineEvent {
        EngineEvent {
            engine_id: EngineId::new(engine_id),
            generation: Generation::new(generation),
            search_id,
            kind,
        }
    }

    #[test]
    fn visible_ids_match_v033_fallback_rules() {
        let mut m = model();
        m.set_pinned_ids(vec!["b".to_owned()]);
        m.set_playing("tab", true, vec!["c".to_owned()]);
        assert_eq!(
            m.visible_engine_ids(Some("tab")),
            vec!["b".to_owned(), "c".to_owned()]
        );

        let mut m = model();
        m.set_playing("tab", true, vec!["b".to_owned()]);
        assert_eq!(m.visible_engine_ids(Some("tab")), vec!["b".to_owned()]);
        // Another tab does not see tab's playing engine.
        assert_eq!(
            m.visible_engine_ids(Some("other")),
            vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
        );

        let mut m = model();
        m.set_pinned_ids(vec!["deleted".to_owned()]);
        assert!(m.visible_engine_ids(None).is_empty());

        // No pins and no playing ids falls back to all engines.
        assert_eq!(
            model().visible_engine_ids(None),
            vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
        );
        assert_eq!(
            model().visible_engine_ids(Some("tab")),
            vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
        );
    }

    #[test]
    fn kibitzer_identity_is_single_suffix_and_maps_base_id() {
        let kib = kibitzer_instance_id("stockfish");
        assert_eq!(kib.as_str(), "stockfish::kibitzer");
        assert_eq!(kib.base_id(), "stockfish");
        assert!(kib.is_kibitzer());
        assert!(is_kibitzer_instance("stockfish::kibitzer"));
        assert!(!is_kibitzer_instance("stockfish"));
        assert_eq!(
            kibitzer_instance_id("stockfish::kibitzer"),
            kib
        );
        assert_eq!(InstanceId::kibitzer("a").to_string(), "a::kibitzer");
    }

    #[test]
    fn kibitzer_selection_follows_engine_crate_rules() {
        let mut m = EngineStateModel::with_engines(vec![
            entry("remote", 1).local(false),
            entry("local", 2),
            entry("playing", 3),
        ]);
        m.set_playing("tab", true, vec!["playing".to_owned()]);
        // Configured default wins even while playing -> second process.
        let sel = m
            .kibitzer_selection(Some("tab"), Some("playing"))
            .unwrap();
        assert_eq!(sel.engine_id, "playing");
        assert!(sel.second_process);
        assert_eq!(sel.process_id, InstanceId::new("playing::kibitzer"));

        // Playing ids are respected when choosing the fallback.
        let mut m2 = EngineStateModel::with_engines(vec![
            entry("remote", 1).local(false),
            entry("local", 2),
        ]);
        m2.set_playing("tab", true, vec!["local".to_owned()]);
        let sel = m2.kibitzer_selection(Some("tab"), None).unwrap();
        assert_eq!(sel.engine_id, "remote");
        assert!(!sel.second_process);
        assert_eq!(sel.process_id, InstanceId::new("remote"));

        // Only a playing compatible engine left -> second process alias.
        let mut m3 = EngineStateModel::with_engines(vec![
            entry("local", 1).local(false).loaded(false),
            entry("playing", 2),
        ]);
        m3.set_playing("tab", true, vec!["playing".to_owned()]);
        let sel = m3.kibitzer_selection(Some("tab"), None).unwrap();
        assert_eq!(sel.engine_id, "playing");
        assert!(sel.second_process);
        assert_eq!(sel.process_id, InstanceId::new("playing::kibitzer"));

        // Unloaded configured default is started as a second process.
        let m4 = EngineStateModel::with_engines(vec![
            entry("idle", 1),
            entry("default", 2).loaded(false),
        ]);
        let sel = m4.kibitzer_selection(Some("tab"), Some("default")).unwrap();
        assert_eq!(sel.engine_id, "default");
        assert!(sel.second_process);
        assert_eq!(sel.process_id, InstanceId::new("default::kibitzer"));
    }

    #[test]
    fn analysis_instances_add_kibitzer_and_explain_engines() {
        let mut m = EngineStateModel::with_engines(vec![
            entry("a", 1),
            entry("b", 2).loaded(false),
            entry("c", 3),
        ]);
        m.set_pinned_ids(vec!["a".to_owned()]);
        m.set_playing("tab", true, vec!["a".to_owned()]);
        // Without kibitzers: only the loaded visible pin.
        assert_eq!(
            m.analysis_instances(Some("tab"), false, None),
            vec![InstanceId::new("a")]
        );
        // Kibitzer wanted: configured default "c" is loaded and idle -> reuse.
        assert_eq!(
            m.analysis_instances(Some("tab"), true, Some("c")),
            vec![InstanceId::new("a"), InstanceId::new("c")]
        );
        // Explain Moves may expose an engine that is not visible/loaded.
        m.set_explain_owner(Some(ExplainOwner {
            tab: "tab".to_owned(),
            engines: vec!["b".to_owned(), "b".to_owned()],
        }));
        assert_eq!(m.explain_owner().unwrap().engines, vec!["b".to_owned()]);
        assert_eq!(
            m.analysis_instances(Some("tab"), false, None),
            vec![InstanceId::new("a"), InstanceId::new("b")]
        );
    }

    #[test]
    fn owner_transitions_cover_game_explain_kibitzer_detached_and_pause() {
        let mut m = model();
        m.set_playing("tab", true, vec!["a".to_owned()]);
        let a = InstanceId::new("a");
        let ctx = OwnershipContext {
            position_setup_active: false,
            kibitzer_needed: true,
            configured_kibitzer_default: Some("a"),
        };
        assert_eq!(m.owner_of("tab", &a, ctx), Some(ProcessOwner::Game));
        assert_eq!(
            m.owner_of("tab", &InstanceId::new("a::kibitzer"), ctx),
            Some(ProcessOwner::Kibitzer)
        );
        assert_eq!(
            m.owner_of(
                "tab",
                &a,
                OwnershipContext {
                    position_setup_active: true,
                    ..ctx
                }
            ),
            None
        );

        // Explain Moves takes ownership priority.
        m.set_explain_owner(Some(ExplainOwner {
            tab: "tab".to_owned(),
            engines: vec!["a".to_owned()],
        }));
        assert_eq!(
            m.owner_of("tab", &a, ctx),
            Some(ProcessOwner::ExplainMoves)
        );
        m.set_explain_owner(None);

        // Detached eval on a non-playing engine uses the base instance.
        m.set_detached_engine(Some("b".to_owned()));
        m.set_detached_enabled(true);
        assert_eq!(
            m.detached_instance_for("tab"),
            Some(InstanceId::new("b"))
        );
        assert_eq!(
            m.owner_of("tab", &InstanceId::new("b"), ctx),
            Some(ProcessOwner::DetachedEval)
        );
        // Detached eval on a playing engine uses its kibitzer alias.
        m.set_detached_engine(Some("a".to_owned()));
        m.set_detached_enabled(true);
        assert_eq!(
            m.detached_instance_for("tab"),
            Some(InstanceId::new("a::kibitzer"))
        );
        assert_eq!(
            m.owner_of("tab", &InstanceId::new("a::kibitzer"), ctx),
            Some(ProcessOwner::DetachedEval)
        );

        // Analysis owner only when enabled on the tab.
        assert!(m.set_analysis_enabled("tab", "c", true));
        assert_eq!(
            m.owner_of("tab", &InstanceId::new("c"), ctx),
            Some(ProcessOwner::Analysis)
        );
        assert!(!m.set_analysis_enabled("tab", "unknown", true));
        assert!(m.set_analysis_enabled("tab", "c::kibitzer", true));
        assert!(m.is_analysis_enabled("tab", "c::kibitzer"));

        // Pausing suppresses analysis/kibitzer/detached ownership and searching.
        m.set_tab_paused("tab", true);
        assert_eq!(
            m.owner_of("tab", &InstanceId::new("c"), ctx),
            None
        );
        assert!(m.tab_searching("tab").is_empty());
        // Game ownership is retained so a game can still consume bestmove.
        assert_eq!(m.owner_of("tab", &a, ctx), Some(ProcessOwner::Game));
    }

    #[test]
    fn kibitzer_needed_matches_live_play_only() {
        assert!(kibitzer_needed(
            TabType::Play,
            GamePhase::Playing,
            false,
            true
        ));
        assert!(!kibitzer_needed(
            TabType::Analysis,
            GamePhase::Playing,
            false,
            true
        ));
        assert!(!kibitzer_needed(
            TabType::Play,
            GamePhase::SettingUp,
            false,
            true
        ));
        assert!(!kibitzer_needed(
            TabType::Play,
            GamePhase::GameOver,
            false,
            true
        ));
        assert!(!kibitzer_needed(
            TabType::Play,
            GamePhase::Playing,
            true,
            true
        ));
        assert!(!kibitzer_needed(
            TabType::Play,
            GamePhase::Playing,
            false,
            false
        ));
    }

    #[test]
    fn stale_generations_and_future_generations_are_rejected() {
        let mut m = model();
        let instance = InstanceId::new("a");
        let key = m.register_host("tab", instance.clone(), EngineId::new(1), Generation::new(2));
        let ready = EngineEventKind::Ready(EngineInfo {
            name: "Test".to_owned(),
            author: "Test".to_owned(),
            options: vec![],
        });
        let stale = event(1, 1, None, ready.clone());
        assert_eq!(
            m.apply_event(&stale),
            EventApply::Ignored(IgnoreReason::StaleGeneration)
        );
        assert_eq!(m.host("tab", &instance).unwrap().state, EngineState::Starting);

        let future = event(1, 3, None, ready.clone());
        assert_eq!(
            m.apply_event(&future),
            EventApply::Ignored(IgnoreReason::FutureGeneration)
        );

        let current = event(1, 2, None, ready);
        assert_eq!(m.apply_event(&current), EventApply::Applied(key));
        assert_eq!(m.host("tab", &instance).unwrap().state, EngineState::Ready);

        // Unknown engine ids are ignored too.
        let unknown = event(99, 1, None, EngineEventKind::Exited(ExitReason::UserStop));
        assert_eq!(
            m.apply_event(&unknown),
            EventApply::Ignored(IgnoreReason::UnknownHost)
        );
    }

    #[test]
    fn search_ids_track_activity_and_reject_stale_search_events() {
        let mut m = model();
        let instance = InstanceId::new("a");
        let key = m.register_host("tab", instance.clone(), EngineId::new(1), Generation::new(1));
        let searching = event(
            1,
            1,
            Some(10),
            EngineEventKind::StateChanged(EngineState::Searching),
        );
        assert_eq!(m.apply_event(&searching), EventApply::Applied(key.clone()));
        assert_eq!(m.host("tab", &instance).unwrap().search_id, Some(10));
        assert_eq!(m.tab_searching("tab"), vec![instance.clone()]);

        // Older/different search id is stale.
        let stale_info = event(
            1,
            1,
            Some(9),
            EngineEventKind::AnalysisInfo(engine::AnalysisInfo::default()),
        );
        assert_eq!(
            m.apply_event(&stale_info),
            EventApply::Ignored(IgnoreReason::StaleSearch)
        );

        let bestmove = event(
            1,
            1,
            Some(10),
            EngineEventKind::BestMove {
                best: Some("e2e4".to_owned()),
                ponder: None,
            },
        );
        assert_eq!(m.apply_event(&bestmove), EventApply::Applied(key.clone()));
        assert_eq!(m.host("tab", &instance).unwrap().search_id, None);
        assert!(m.tab_searching("tab").is_empty());
        // Duplicate bestmove for the finished search is stale.
        assert_eq!(
            m.apply_event(&bestmove),
            EventApply::Ignored(IgnoreReason::StaleSearch)
        );

        // Explicit search begin + pause clears active search and ignores late
        // results for the cleared id.
        assert!(m.begin_search("tab", &instance, 11));
        assert_eq!(m.tab_searching("tab"), vec![instance.clone()]);
        let info_11 = event(
            1,
            1,
            Some(11),
            EngineEventKind::AnalysisInfo(engine::AnalysisInfo::default()),
        );
        assert_eq!(
            m.apply_event(&info_11),
            EventApply::Applied(key.clone())
        );
        m.set_tab_paused("tab", true);
        assert!(m.tab_searching("tab").is_empty());
        assert_eq!(
            m.apply_event(&info_11),
            EventApply::Ignored(IgnoreReason::StaleSearch)
        );
        m.set_tab_paused("tab", false);

        // Exit clears search and records the reason.
        let exited = event(1, 1, None, EngineEventKind::Exited(ExitReason::UserKill));
        assert_eq!(m.apply_event(&exited), EventApply::Applied(key));
        let host = m.host("tab", &instance).unwrap();
        assert_eq!(host.state, EngineState::Exited);
        assert_eq!(host.last_exit, Some(ExitReason::UserKill));
        assert_eq!(host.search_id, None);
        assert!(!m.begin_search("tab", &instance, 12));
    }

    #[test]
    fn release_tab_removes_hosts_index_and_tab_state() {
        let mut m = model();
        let a = InstanceId::new("a");
        let b = InstanceId::new("b");
        m.register_host("tab", a.clone(), EngineId::new(1), Generation::new(1));
        m.register_host("tab", b.clone(), EngineId::new(2), Generation::new(1));
        m.register_host("other", InstanceId::new("c"), EngineId::new(3), Generation::new(1));
        m.set_playing("tab", true, vec!["a".to_owned()]);
        m.set_analysis_enabled("tab", "a", true);
        m.set_tab_paused("tab", true);
        m.set_explain_owner(Some(ExplainOwner {
            tab: "tab".to_owned(),
            engines: vec!["a".to_owned()],
        }));

        assert_eq!(m.release_tab("tab"), 2);
        assert!(m.host_for_supervisor(EngineId::new(1)).is_none());
        assert!(m.host_for_supervisor(EngineId::new(2)).is_none());
        assert!(m.host_for_supervisor(EngineId::new(3)).is_some());
        assert!(m.playing_ids("tab").is_empty());
        assert!(!m.is_analysis_enabled("tab", "a"));
        assert!(!m.is_tab_paused("tab"));
        assert!(m.explain_owner().is_none());
        assert_eq!(m.hosts_for_tab("other").len(), 1);
    }

    #[test]
    fn bounded_explain_owner_and_detached_state() {
        let mut m = model();
        m.set_explain_owner(Some(ExplainOwner {
            tab: "tab".to_owned(),
            engines: (0..20).map(|i| format!("e{i}")).collect(),
        }));
        assert_eq!(
            m.explain_owner().unwrap().engines.len(),
            MAX_EXPLAIN_ENGINES
        );
        m.set_explain_owner(Some(ExplainOwner {
            tab: "tab".to_owned(),
            engines: vec![],
        }));
        assert!(m.explain_owner().is_none());

        m.set_detached_engine(Some("b".to_owned()));
        m.set_detached_enabled(true);
        assert!(m.detached_enabled());
        m.set_detached_engine(Some("c".to_owned()));
        assert!(!m.detached_enabled(), "changing engine resets pause state");
        m.set_detached_engine(None);
        assert!(m.detached_engine_id().is_none());
    }
}
