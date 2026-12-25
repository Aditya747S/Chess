//! Pure kibitzer selection matching the v0.3.3 multi-owner rules.
//!
//! Selection is data-only so the app can reuse it without starting processes.
//! The supervisor then starts (or reuses) whatever target is selected; a target
//! with `second_process = true` must be launched as its own process even when
//! another process is already running the same binary (for example the playing
//! engine).

use crate::types::EngineId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KibitzerCandidate {
    pub id: EngineId,
    /// Local UCI binary (as opposed to a remote/cloud engine).
    pub local: bool,
    /// The engine is configured/loaded and can be started or reused.
    pub loaded: bool,
    /// Compatible with the requested variant (standard chess accepts all).
    pub supports_variant: bool,
}

impl KibitzerCandidate {
    pub fn new(
        id: impl Into<EngineId>,
        local: bool,
        loaded: bool,
        supports_variant: bool,
    ) -> Self {
        Self {
            id: id.into(),
            local,
            loaded,
            supports_variant,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KibitzerTarget {
    pub engine_id: EngineId,
    /// Start a separate process of this engine's binary instead of reusing it.
    pub second_process: bool,
}

/// Select the kibitzer engine for a variant, matching v0.3.3
/// `src/utils/kibitzers.ts::findKibitzerEngines`.
///
/// Order:
/// 1. Configured default wins, even if it is playing or not loaded; in those
///    cases it becomes a second process of that binary. Incompatible defaults
///    are skipped.
/// 2. Idle loaded compatible local engine.
/// 3. Idle loaded compatible non-local engine.
/// 4. Second process of a playing compatible local engine.
/// 5. Second process of another playing compatible engine.
pub fn select_kibitzer(
    candidates: &[KibitzerCandidate],
    playing: &[EngineId],
    configured_default: Option<EngineId>,
) -> Option<KibitzerTarget> {
    let is_playing = |id: EngineId| playing.contains(&id);
    let find = |id: EngineId| candidates.iter().find(|item| item.id == id);

    if let Some(id) = configured_default {
        if let Some(candidate) = find(id) {
            if candidate.supports_variant {
                let reuse = candidate.loaded && !is_playing(candidate.id);
                return Some(KibitzerTarget {
                    engine_id: candidate.id,
                    second_process: !reuse,
                });
            }
        }
    }

    if let Some(candidate) = candidates.iter().find(|candidate| {
        candidate.supports_variant
            && candidate.loaded
            && candidate.local
            && !is_playing(candidate.id)
    }) {
        return Some(KibitzerTarget {
            engine_id: candidate.id,
            second_process: false,
        });
    }

    if let Some(candidate) = candidates.iter().find(|candidate| {
        candidate.supports_variant && candidate.loaded && !is_playing(candidate.id)
    }) {
        return Some(KibitzerTarget {
            engine_id: candidate.id,
            second_process: false,
        });
    }

    if let Some(candidate) = candidates.iter().find(|candidate| {
        candidate.supports_variant && candidate.loaded && candidate.local && is_playing(candidate.id)
    }) {
        return Some(KibitzerTarget {
            engine_id: candidate.id,
            second_process: true,
        });
    }

    if let Some(candidate) = candidates.iter().find(|candidate| {
        candidate.supports_variant && candidate.loaded && is_playing(candidate.id)
    }) {
        return Some(KibitzerTarget {
            engine_id: candidate.id,
            second_process: true,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(id: u64, loaded: bool, supports_variant: bool) -> KibitzerCandidate {
        KibitzerCandidate::new(id, true, loaded, supports_variant)
    }

    fn remote(id: u64, loaded: bool, supports_variant: bool) -> KibitzerCandidate {
        KibitzerCandidate::new(id, false, loaded, supports_variant)
    }

    #[test]
    fn configured_default_wins_even_when_playing_or_not_loaded() {
        let candidates = vec![local(1, true, true), local(2, true, true)];
        let target = select_kibitzer(&candidates, &[], Some(EngineId(2))).unwrap();
        assert_eq!(target.engine_id, EngineId(2));
        assert!(!target.second_process);

        // Playing default becomes a second process of the playing binary.
        let target = select_kibitzer(&candidates, &[EngineId(2)], Some(EngineId(2))).unwrap();
        assert_eq!(target.engine_id, EngineId(2));
        assert!(target.second_process);

        // Not-yet-loaded default is started as its own process.
        let candidates = vec![local(1, true, true), local(2, false, true)];
        let target = select_kibitzer(&candidates, &[], Some(EngineId(2))).unwrap();
        assert!(target.second_process);
    }

    #[test]
    fn prefers_idle_loaded_compatible_local_engine() {
        let candidates = vec![
            remote(1, true, true),
            local(2, false, true),
            local(3, true, false),
            local(4, true, true),
        ];
        let target = select_kibitzer(&candidates, &[EngineId(1)], None).unwrap();
        assert_eq!(target.engine_id, EngineId(4));
        assert!(!target.second_process);
    }

    #[test]
    fn falls_back_to_idle_loaded_compatible_non_local_engine() {
        let candidates = vec![remote(1, true, true), local(2, false, true)];
        let target = select_kibitzer(&candidates, &[], None).unwrap();
        assert_eq!(target.engine_id, EngineId(1));
        assert!(!target.second_process);
    }

    #[test]
    fn second_process_of_playing_local_then_other_playing() {
        let candidates = vec![remote(1, true, true), local(2, true, true)];
        let playing = [EngineId(1), EngineId(2)];
        let target = select_kibitzer(&candidates, &playing, None).unwrap();
        assert_eq!(target.engine_id, EngineId(2));
        assert!(target.second_process);

        // No idle engine: an unloaded local is not compatible, so the loaded
        // playing remote engine is the last fallback, also as a second process.
        let candidates = vec![remote(1, true, true), local(2, false, true)];
        let playing = [EngineId(1)];
        let target = select_kibitzer(&candidates, &playing, None).unwrap();
        assert_eq!(target.engine_id, EngineId(1));
        assert!(target.second_process);
    }

    #[test]
    fn incompatible_default_is_skipped_and_none_is_returned_when_empty() {
        let candidates = vec![local(1, true, false), local(2, true, true)];
        let target = select_kibitzer(&candidates, &[], Some(EngineId(1))).unwrap();
        assert_eq!(target.engine_id, EngineId(2));
        assert!(!target.second_process);
        assert_eq!(
            select_kibitzer(&[local(1, true, false)], &[], None),
            None
        );
    }
}
