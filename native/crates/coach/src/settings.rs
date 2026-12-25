//! Persisted report/Explain Moves settings and pure report-window layout
//! helpers ported from v0.3.3 `ReportModal.tsx`, `ExplainMovesModal.tsx`,
//! `GameReportHost.tsx`, `state/workbench.ts` and `utils/reportLayout.ts`.

use serde::{Deserialize, Serialize};

use crate::i18n::Message;
use crate::model::{EngineOption, GoMode};

pub const REPORT_SETTINGS_KEY: &str = "report-settings";
pub const EXPLAIN_MOVES_LIMIT_KEY: &str = "explain-moves-limit";
pub const EXPLAIN_MOVES_ENGINE_KEY: &str = "wb-explain-moves-engine";
pub const GAME_REPORT_GEOMETRY_KEY: &str = "wb-game-report-window";
pub const REPORT_DOCK_SIDE_KEY: &str = "wb-report-dock-side";
pub const ASSISTED_CALCULATION_SPLIT_KEY: &str = "assisted-calculation";
pub const REPORT_ID_PREFIX: &str = "report_";

/// Engine id used for Tauri commands and running-report close guards:
/// `report_${tab}`.
pub fn report_id(tab: &str) -> String {
    format!("{REPORT_ID_PREFIX}{tab}")
}

/// Engine option list built by `ReportModal.analyze`: engine settings minus
/// `UCI_Variant`, plus the variant rules option for variant engines.
pub fn report_engine_options(
    settings: Option<&[EngineOption]>,
    variant: Option<&str>,
) -> Vec<EngineOption> {
    let mut options: Vec<EngineOption> = settings
        .unwrap_or(&[])
        .iter()
        .filter(|option| !option.name_matches("uci_variant"))
        .cloned()
        .collect();
    if let Some(value) = crate::engines::uci_variant_option_value(variant) {
        options.push(EngineOption::new("UCI_Variant", value));
    }
    options
}

/// `report-settings` atom defaults from `ReportModal.tsx`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReportSettings {
    pub novelty: bool,
    pub reversed: bool,
    pub variations: bool,
    pub go_mode: GoMode,
    pub engine: String,
}

impl Default for ReportSettings {
    fn default() -> Self {
        Self {
            novelty: true,
            reversed: true,
            variations: true,
            go_mode: GoMode::Time(500),
            engine: String::new(),
        }
    }
}

impl ReportSettings {
    /// Form validation from `ReportModal.tsx`; returns translation-key errors.
    pub fn validate(&self, has_reference_db: bool) -> Vec<Message> {
        let mut errors = Vec::new();
        if self.engine.is_empty() {
            errors.push(Message::new("Board.Analysis.EngineRequired"));
        }
        if self.novelty && !has_reference_db {
            errors.push(Message::new("Board.Analysis.RefDBRequired"));
        }
        errors
    }

    /// Alias kept for parity with existing callers/tests.
    pub fn visit_errors(&self, has_reference_db: bool) -> Vec<Message> {
        self.validate(has_reference_db)
    }

    /// `useEffect` engine fixup: preserve the stored engine when still present,
    /// otherwise fall back to the first local engine (or empty).
    pub fn resolve_engine(&self, local_engine_ids: &[String]) -> String {
        if local_engine_ids.is_empty() {
            return String::new();
        }
        if !self.engine.is_empty() && local_engine_ids.contains(&self.engine) {
            self.engine.clone()
        } else {
            local_engine_ids[0].clone()
        }
    }

    pub fn normalized_with_engine(&self, local_engine_ids: &[String]) -> Self {
        let mut next = self.clone();
        next.engine = self.resolve_engine(local_engine_ids);
        next
    }

    /// Report go-mode constraints from the UI: depth/time/nodes values are at
    /// least 1; `Infinite` is not offered by the report form.
    pub fn go_mode_value(&self) -> Option<u32> {
        match self.go_mode {
            GoMode::Time(value) | GoMode::Depth(value) | GoMode::Nodes(value) => {
                Some(value.max(1))
            }
            GoMode::PlayersTime(_) | GoMode::Infinite => None,
        }
    }
}

/// Pure report dock layout tree matching react-mosaic's `MosaicNode<T>`.
#[derive(Clone, Debug, PartialEq)]
pub enum MosaicNode<T> {
    Leaf(T),
    Split {
        direction: SplitDirection,
        first: Box<MosaicNode<T>>,
        second: Box<MosaicNode<T>>,
        split_percentage: Option<f64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitDirection {
    Row,
    Column,
}

fn layout_contains<T: PartialEq>(node: &MosaicNode<T>, id: &T) -> bool {
    match node {
        MosaicNode::Leaf(value) => value == id,
        MosaicNode::Split { first, second, .. } => {
            layout_contains(first, id) || layout_contains(second, id)
        }
    }
}

/// `placeReportBesideBoard` from `reportLayout.ts`.
pub fn place_report_beside_board<T: Clone + PartialEq>(
    node: &MosaicNode<T>,
    side: ReportSide,
    board: &T,
    report: &T,
) -> MosaicNode<T> {
    match node {
        MosaicNode::Leaf(value) if value == board => {
            let (first, second, split_percentage) = match side {
                ReportSide::Left => (
                    MosaicNode::Leaf(report.clone()),
                    MosaicNode::Leaf(board.clone()),
                    Some(45.0),
                ),
                ReportSide::Right => (
                    MosaicNode::Leaf(board.clone()),
                    MosaicNode::Leaf(report.clone()),
                    Some(55.0),
                ),
            };
            MosaicNode::Split {
                direction: SplitDirection::Row,
                first: Box::new(first),
                second: Box::new(second),
                split_percentage,
            }
        }
        MosaicNode::Leaf(_) => node.clone(),
        MosaicNode::Split {
            direction,
            first,
            second,
            split_percentage,
        } => {
            let first_has = layout_contains(first, board);
            let second_has = layout_contains(second, board);
            if first_has && !second_has {
                MosaicNode::Split {
                    direction: *direction,
                    first: Box::new(place_report_beside_board(first, side, board, report)),
                    second: second.clone(),
                    split_percentage: *split_percentage,
                }
            } else if second_has && !first_has {
                MosaicNode::Split {
                    direction: *direction,
                    first: first.clone(),
                    second: Box::new(place_report_beside_board(second, side, board, report)),
                    split_percentage: *split_percentage,
                }
            } else {
                node.clone()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportSide {
    Left,
    Right,
}

/// Persisted `wb-game-report-window` geometry.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportGeometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl ReportGeometry {
    pub fn clamp(mut self, viewport_width: f64, viewport_height: f64) -> Self {
        self.width = self.width.clamp(520.0, (viewport_width - 24.0).max(520.0));
        self.height = self.height.clamp(420.0, (viewport_height - 48.0).max(420.0));
        self.x = self.x.clamp(0.0, (viewport_width - self.width).max(0.0));
        self.y = self.y.clamp(0.0, (viewport_height - 48.0).max(0.0));
        self
    }

    pub fn default_for(viewport_width: f64, viewport_height: f64) -> Self {
        let width = (viewport_width - 120.0).max(600.0).min(920.0);
        let height = (viewport_height - 120.0).max(480.0).min(720.0);
        Self {
            x: (viewport_width - width - 36.0).max(24.0),
            y: 72.0,
            width,
            height,
        }
        .clamp(viewport_width, viewport_height)
    }

    pub fn parse(raw: &str, viewport_width: f64, viewport_height: f64) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(raw).ok()?;
        let number = |key: &str| value.get(key).and_then(serde_json::Value::as_f64);
        let geometry = Self {
            x: number("x")?,
            y: number("y")?,
            width: number("width")?,
            height: number("height")?,
        };
        if [geometry.x, geometry.y, geometry.width, geometry.height]
            .iter()
            .all(|value| value.is_finite())
        {
            Some(geometry.clamp(viewport_width, viewport_height))
        } else {
            None
        }
    }

    pub fn to_json(self) -> String {
        serde_json::to_string(&self).unwrap_or_else(|_| "{}".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum View {
        Left,
        Right,
        Report,
        Extra,
    }

    #[test]
    fn report_settings_defaults_and_validation() {
        let settings = ReportSettings::default();
        assert!(settings.novelty && settings.reversed && settings.variations);
        assert_eq!(settings.go_mode, GoMode::Time(500));
        assert_eq!(settings.engine, "");
        assert_eq!(settings.visit_errors(false).len(), 2);
        assert_eq!(settings.visit_errors(true).len(), 1);
        assert_eq!(
            settings.resolve_engine(&["a".into(), "b".into()]),
            "a"
        );
        let mut chosen = settings.clone();
        chosen.engine = "b".into();
        assert_eq!(chosen.resolve_engine(&["a".into(), "b".into()]), "b");
        assert_eq!(REPORT_SETTINGS_KEY, "report-settings");
    }

    #[test]
    fn report_settings_serde_round_trip() {
        let mut settings = ReportSettings::default();
        settings.engine = "engine-1".into();
        settings.go_mode = GoMode::Depth(20);
        let json = serde_json::to_string(&settings).unwrap();
        assert!(json.contains("\"goMode\":{\"t\":\"Depth\",\"c\":20}"));
        let parsed: ReportSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, settings);
        let legacy: ReportSettings =
            serde_json::from_str("{\"engine\":\"e\",\"goMode\":{\"t\":\"Time\",\"c\":700}}")
                .unwrap();
        assert_eq!(legacy.engine, "e");
        assert_eq!(legacy.go_mode, GoMode::Time(700));
        assert!(legacy.novelty);
    }

    #[test]
    fn go_mode_serializes_and_converts_to_limits() {
        assert_eq!(GoMode::Time(2000).to_uci_string(), "go movetime 2000");
        assert_eq!(GoMode::Depth(12).to_uci_string(), "go depth 12");
        assert_eq!(
            GoMode::PlayersTime(crate::model::PlayersTime {
                white: 60000,
                black: 60000,
                winc: 1000,
                binc: 1000
            })
            .to_uci_string(),
            "go wtime 60000 btime 60000 winc 1000 binc 1000"
        );
        let infinite = GoMode::Infinite.to_limits();
        assert!(infinite.infinite);
        assert_eq!(
            serde_json::to_string(&GoMode::Infinite).unwrap(),
            "{\"t\":\"Infinite\"}"
        );
        assert_eq!(
            serde_json::to_string(&GoMode::Time(50)).unwrap(),
            "{\"t\":\"Time\",\"c\":50}"
        );
    }

    #[test]
    fn report_layout_matches_v033() {
        let layout = MosaicNode::Split {
            direction: SplitDirection::Row,
            first: Box::new(MosaicNode::Leaf(View::Left)),
            second: Box::new(MosaicNode::Leaf(View::Right)),
            split_percentage: Some(68.0),
        };
        let placed = place_report_beside_board(&layout, ReportSide::Right, &View::Left, &View::Report);
        let expected = MosaicNode::Split {
            direction: SplitDirection::Row,
            first: Box::new(MosaicNode::Split {
                direction: SplitDirection::Row,
                first: Box::new(MosaicNode::Leaf(View::Left)),
                second: Box::new(MosaicNode::Leaf(View::Report)),
                split_percentage: Some(55.0),
            }),
            second: Box::new(MosaicNode::Leaf(View::Right)),
            split_percentage: Some(68.0),
        };
        assert_eq!(placed, expected);

        let absent = MosaicNode::Split {
            direction: SplitDirection::Row,
            first: Box::new(MosaicNode::Leaf(View::Extra)),
            second: Box::new(MosaicNode::Leaf(View::Report)),
            split_percentage: Some(50.0),
        };
        assert_eq!(
            place_report_beside_board(&absent, ReportSide::Left, &View::Left, &View::Report),
            absent
        );
    }

    #[test]
    fn report_geometry_clamps_and_parses() {
        let geometry = ReportGeometry::default_for(1280.0, 800.0);
        assert!(geometry.width >= 520.0 && geometry.width <= 920.0);
        assert!(geometry.x >= 0.0 && geometry.y >= 0.0);
        let tiny = ReportGeometry {
            x: -100.0,
            y: 9999.0,
            width: 100.0,
            height: 100.0,
        }
        .clamp(800.0, 600.0);
        assert_eq!(tiny.width, 520.0);
        assert_eq!(tiny.height, 420.0);
        assert_eq!(tiny.x, 0.0);
        assert_eq!(tiny.y, 600.0 - 48.0);
        let parsed = ReportGeometry::parse(
            "{\"x\":10,\"y\":20,\"width\":700,\"height\":500}",
            1280.0,
            800.0,
        )
        .unwrap();
        assert_eq!((parsed.x, parsed.y, parsed.width, parsed.height), (10.0, 20.0, 700.0, 500.0));
        assert!(ReportGeometry::parse("{\"x\":1}", 1280.0, 800.0).is_none());
    }
}
