//! Shared value types for engine lines, options and search modes.

use serde::{Deserialize, Serialize};

use crate::score::ScoreValue;

/// An engine line compatible with the app's `BestMoves`/`AnnotatedLine`.
/// Scores are side-to-move relative for `annotatedPgn` and White-relative for
/// `GameReport` lines, exactly as in v0.3.3.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineLine {
    pub score: ScoreValue,
    #[serde(default)]
    pub uci_moves: Vec<String>,
    #[serde(default)]
    pub san_moves: Vec<String>,
    #[serde(default)]
    pub depth: u32,
    #[serde(default = "default_multipv")]
    pub multipv: u16,
    #[serde(default)]
    pub nodes: u64,
    #[serde(default)]
    pub nps: u32,
    #[serde(default)]
    pub wdl: Option<[i32; 3]>,
}

fn default_multipv() -> u16 {
    1
}

impl EngineLine {
    pub fn new(score: ScoreValue) -> Self {
        Self {
            score,
            ..Self::default()
        }
    }

    pub fn first_uci(&self) -> Option<&str> {
        self.uci_moves.first().map(String::as_str)
    }

    pub fn first_san(&self) -> Option<&str> {
        self.san_moves.first().map(String::as_str)
    }
}

impl Default for ScoreValue {
    fn default() -> Self {
        Self::Cp(0)
    }
}

/// UCI engine option matching the app's `EngineOption`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineOption {
    pub name: String,
    pub value: String,
}

impl EngineOption {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }

    pub fn name_matches(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }
}

/// Search limits matching the app's `GoMode` bindings, including the adjacent
/// `t`/`c` serialization shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", content = "c")]
pub enum GoMode {
    PlayersTime(PlayersTime),
    Depth(u32),
    Time(u32),
    Nodes(u32),
    Infinite,
}

impl Default for GoMode {
    fn default() -> Self {
        Self::Infinite
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayersTime {
    pub white: u32,
    pub black: u32,
    pub winc: u32,
    pub binc: u32,
}

impl GoMode {
    pub fn to_uci_string(self) -> String {
        match self {
            Self::PlayersTime(players) => format!(
                "go wtime {} btime {} winc {} binc {}",
                players.white, players.black, players.winc, players.binc
            ),
            Self::Depth(depth) => format!("go depth {depth}"),
            Self::Time(ms) => format!("go movetime {ms}"),
            Self::Nodes(nodes) => format!("go nodes {nodes}"),
            Self::Infinite => "go infinite".to_owned(),
        }
    }

    /// Convert to the engine supervisor's `go` limits. `Infinite` sends
    /// `go infinite`; finite limits map to their single field.
    pub fn to_limits(self) -> engine::Limits {
        match self {
            Self::PlayersTime(players) => engine::Limits {
                white_ms: Some(u64::from(players.white)),
                black_ms: Some(u64::from(players.black)),
                white_inc_ms: Some(u64::from(players.winc)),
                black_inc_ms: Some(u64::from(players.binc)),
                ..engine::Limits::default()
            },
            Self::Depth(depth) => engine::Limits {
                depth: Some(depth),
                ..engine::Limits::default()
            },
            Self::Time(ms) => engine::Limits {
                movetime_ms: Some(u64::from(ms)),
                ..engine::Limits::default()
            },
            Self::Nodes(nodes) => engine::Limits {
                nodes: Some(u64::from(nodes)),
                ..engine::Limits::default()
            },
            Self::Infinite => engine::Limits {
                infinite: true,
                ..engine::Limits::default()
            },
        }
    }
}

/// Board overlay shape. Brush values are the existing chessground names
/// (`red`, `yellow`, `green`, `blue`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardShape {
    pub orig: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dest: Option<String>,
    pub brush: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<ShapePiece>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapePiece {
    #[serde(with = "role_serde")]
    pub role: chess_core::Role,
    #[serde(with = "color_serde")]
    pub color: chess_core::Color,
    pub scale: f64,
}

/// `shakmaty` types are not built with its optional serde feature here, so
/// domain records serialize their own lowercase color/role strings.
pub(crate) mod color_serde {
    use chess_core::Color;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(color: &Color, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(if color.is_white() { "white" } else { "black" })
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
        let text = String::deserialize(deserializer)?;
        match text.trim().to_ascii_lowercase().as_str() {
            "white" | "w" => Ok(Color::White),
            "black" | "b" => Ok(Color::Black),
            _ => Err(serde::de::Error::custom("invalid color")),
        }
    }
}

pub(crate) mod role_serde {
    use chess_core::Role;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn role_name(role: Role) -> &'static str {
        match role {
            Role::Pawn => "pawn",
            Role::Knight => "knight",
            Role::Bishop => "bishop",
            Role::Rook => "rook",
            Role::Queen => "queen",
            Role::King => "king",
        }
    }

    pub fn serialize<S: Serializer>(role: &Role, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(role_name(*role))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Role, D::Error> {
        let text = String::deserialize(deserializer)?;
        let first = text.trim().chars().next();
        first
            .and_then(Role::from_char)
            .ok_or_else(|| serde::de::Error::custom("invalid role"))
    }
}
