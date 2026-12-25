//! The nine supported variants and their metadata.
//!
//! Lichess keys, display labels, aliases, start FENs, PGN header names and
//! engine capability mirror `src/utils/variants.ts` from v0.3.3.
//! Adapted from Disservin/fast (GPL-3.0-or-later).

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use shakmaty::{Board, CastlingMode, fen::Fen, variant::Variant as ShakmatyVariant};

/// Standard chess, Chess960 and the seven Lichess variants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Variant {
    #[default]
    #[serde(rename = "standard")]
    Standard,
    #[serde(rename = "chess960")]
    Chess960,
    #[serde(rename = "antichess")]
    Antichess,
    #[serde(rename = "atomic")]
    Atomic,
    #[serde(rename = "crazyhouse")]
    Crazyhouse,
    #[serde(rename = "horde")]
    Horde,
    #[serde(rename = "kingOfTheHill")]
    KingOfTheHill,
    #[serde(rename = "racingKings")]
    RacingKings,
    #[serde(rename = "threeCheck")]
    ThreeCheck,
}

/// Error when a variant name is not recognized.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseVariantError;

impl fmt::Display for ParseVariantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("unknown variant")
    }
}

impl std::error::Error for ParseVariantError {}

impl Variant {
    /// All variants, in registry order.
    pub const ALL: [Variant; 9] = [
        Variant::Standard,
        Variant::Chess960,
        Variant::Antichess,
        Variant::Atomic,
        Variant::Crazyhouse,
        Variant::Horde,
        Variant::KingOfTheHill,
        Variant::RacingKings,
        Variant::ThreeCheck,
    ];

    /// Lichess variant key, also used as the stable serialized name.
    pub const fn key(self) -> &'static str {
        match self {
            Variant::Standard => "standard",
            Variant::Chess960 => "chess960",
            Variant::Antichess => "antichess",
            Variant::Atomic => "atomic",
            Variant::Crazyhouse => "crazyhouse",
            Variant::Horde => "horde",
            Variant::KingOfTheHill => "kingOfTheHill",
            Variant::RacingKings => "racingKings",
            Variant::ThreeCheck => "threeCheck",
        }
    }

    /// Display label matching the app's variant registry.
    pub const fn label(self) -> &'static str {
        match self {
            Variant::Standard => "Standard",
            Variant::Chess960 => "Chess960",
            Variant::Antichess => "Giveaway (Antichess)",
            Variant::Atomic => "Atomic",
            Variant::Crazyhouse => "Crazyhouse",
            Variant::Horde => "Horde",
            Variant::KingOfTheHill => "King of the Hill",
            Variant::RacingKings => "Racing Kings",
            Variant::ThreeCheck => "Three-check",
        }
    }

    /// Compact display label.
    pub const fn short_label(self) -> &'static str {
        match self {
            Variant::Standard => "Standard",
            Variant::Chess960 => "960",
            Variant::Antichess => "Giveaway",
            Variant::Atomic => "Atomic",
            Variant::Crazyhouse => "Crazyhouse",
            Variant::Horde => "Horde",
            Variant::KingOfTheHill => "KOTH",
            Variant::RacingKings => "Racing",
            Variant::ThreeCheck => "3-check",
        }
    }

    /// Canonical PGN `Variant` header value.
    pub const fn pgn_header(self) -> &'static str {
        match self {
            Variant::Standard => "Standard",
            Variant::Chess960 => "Chess960",
            Variant::Antichess => "Antichess",
            Variant::Atomic => "Atomic",
            Variant::Crazyhouse => "Crazyhouse",
            Variant::Horde => "Horde",
            Variant::KingOfTheHill => "King of the Hill",
            Variant::RacingKings => "Racing Kings",
            Variant::ThreeCheck => "Three-check",
        }
    }

    /// Accepted names and aliases for this variant.
    pub const fn aliases(self) -> &'static [&'static str] {
        match self {
            Variant::Standard => &["standard", "chess", "classical", "from position"],
            Variant::Chess960 => &[
                "chess960",
                "fischerandom",
                "fischer random",
                "fischerrandom",
                "960",
                "frc",
            ],
            Variant::Antichess => &[
                "antichess",
                "giveaway",
                "giveaway chess",
                "giveaway (antichess)",
                "suicide",
                "suicide chess",
                "losing chess",
            ],
            Variant::Atomic => &["atomic"],
            Variant::Crazyhouse => &["crazyhouse"],
            Variant::Horde => &["horde"],
            Variant::KingOfTheHill => &["king of the hill", "kingofthehill", "koth"],
            Variant::RacingKings => &["racing kings", "racingkings"],
            Variant::ThreeCheck => &[
                "three-check",
                "three check",
                "threecheck",
                "3check",
                "3-check",
                "3 check",
            ],
        }
    }

    /// Other spellings (`giveaway`, `suicide`, `Fischerandom`, `3check`, ...)
    /// normalized to a variant. Returns `None` for unknown names.
    pub fn from_name(name: &str) -> Option<Self> {
        let key = normalize_name(name);
        Some(match key.as_str() {
            "standard" | "chess" | "classical" | "fromposition" => Variant::Standard,
            "chess960" | "fischerandom" | "fischerrandom" | "960" | "frc" => Variant::Chess960,
            "antichess" | "giveaway" | "giveawaychess" | "giveawayantichess" | "suicide"
            | "suicidechess" | "losingchess" => Variant::Antichess,
            "atomic" => Variant::Atomic,
            "crazyhouse" => Variant::Crazyhouse,
            "horde" => Variant::Horde,
            "kingofthehill" | "koth" => Variant::KingOfTheHill,
            "racingkings" => Variant::RacingKings,
            "threecheck" | "3check" | "threechecks" | "3checks" => Variant::ThreeCheck,
            _ => return None,
        })
    }

    /// PGN `Variant` tag value; unknown names fall back to Standard.
    pub fn from_tag(tag: &str) -> Self {
        Self::from_name(tag).unwrap_or_default()
    }

    /// Detects the variant a FEN describes when unambiguous: Crazyhouse pockets,
    /// Three-check checks, the exact Horde/Racing Kings start boards, or Chess960
    /// castling rights. Otherwise `None` (callers choose Standard or the PGN tag).
    pub fn from_fen(fen: &str) -> Option<Self> {
        let parsed: Fen = fen.trim().parse().ok()?;
        let setup = parsed.as_setup();
        if setup.pockets.is_some() {
            return Some(Variant::Crazyhouse);
        }
        if setup.remaining_checks.is_some() {
            return Some(Variant::ThreeCheck);
        }
        if setup.board == Board::horde() {
            return Some(Variant::Horde);
        }
        if setup.board == Board::racing_kings() {
            return Some(Variant::RacingKings);
        }
        crate::chess960::fen_variant(fen)
    }

    /// The shakmaty variant rules. Chess960 uses `Chess` with Chess960 castling.
    pub const fn shakmaty_variant(self) -> ShakmatyVariant {
        match self {
            Variant::Standard | Variant::Chess960 => ShakmatyVariant::Chess,
            Variant::Antichess => ShakmatyVariant::Antichess,
            Variant::Atomic => ShakmatyVariant::Atomic,
            Variant::Crazyhouse => ShakmatyVariant::Crazyhouse,
            Variant::Horde => ShakmatyVariant::Horde,
            Variant::KingOfTheHill => ShakmatyVariant::KingOfTheHill,
            Variant::RacingKings => ShakmatyVariant::RacingKings,
            Variant::ThreeCheck => ShakmatyVariant::ThreeCheck,
        }
    }

    /// `UCI_Variant` option value; Chess960 is standard chess with the
    /// `UCI_Chess960` option set separately.
    pub fn uci_variant(self) -> &'static str {
        self.shakmaty_variant().uci()
    }

    /// Whether a variant-capable engine such as Fairy-Stockfish is required.
    /// Standard and Chess960 work with a normal UCI engine.
    pub const fn requires_variant_engine(self) -> bool {
        !matches!(self, Variant::Standard | Variant::Chess960)
    }

    /// Whether this is Chess960.
    pub const fn is_chess960(self) -> bool {
        matches!(self, Variant::Chess960)
    }

    /// Castling rules for the variant.
    pub const fn castling_mode(self) -> CastlingMode {
        if self.is_chess960() {
            CastlingMode::Chess960
        } else {
            CastlingMode::Standard
        }
    }

    /// Start position FEN. Chess960 uses position 518 (the standard back rank)
    /// with Shredder file-letter castling rights; use [`Variant::start_fen_960`]
    /// for any of the 960 positions.
    pub fn start_fen(self) -> String {
        match self {
            Variant::Chess960 => crate::chess960::start_fen(518),
            _ => crate::GamePosition::start(self).to_fen(),
        }
    }

    /// Start FEN for Chess960 position `number` (0–959, wrapping above 959).
    pub fn start_fen_960(number: u16) -> String {
        crate::chess960::start_fen(number)
    }
}

fn normalize_name(name: &str) -> String {
    name.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

impl fmt::Display for Variant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

impl FromStr for Variant {
    type Err = ParseVariantError;

    fn from_str(s: &str) -> Result<Variant, ParseVariantError> {
        Variant::from_name(s).ok_or(ParseVariantError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, GamePosition};

    #[test]
    fn registry_metadata_covers_all_nine_variants() {
        assert_eq!(Variant::ALL.len(), 9);
        let expected = [
            ("standard", "Standard", "Standard", "Standard", false),
            ("chess960", "Chess960", "960", "Chess960", false),
            (
                "antichess",
                "Giveaway (Antichess)",
                "Giveaway",
                "Antichess",
                true,
            ),
            ("atomic", "Atomic", "Atomic", "Atomic", true),
            (
                "crazyhouse",
                "Crazyhouse",
                "Crazyhouse",
                "Crazyhouse",
                true,
            ),
            ("horde", "Horde", "Horde", "Horde", true),
            (
                "kingOfTheHill",
                "King of the Hill",
                "KOTH",
                "King of the Hill",
                true,
            ),
            (
                "racingKings",
                "Racing Kings",
                "Racing",
                "Racing Kings",
                true,
            ),
            ("threeCheck", "Three-check", "3-check", "Three-check", true),
        ];
        for (variant, (key, label, short, header, needs_engine)) in
            Variant::ALL.into_iter().zip(expected)
        {
            assert_eq!(variant.key(), key);
            assert_eq!(variant.label(), label);
            assert_eq!(variant.short_label(), short);
            assert_eq!(variant.pgn_header(), header);
            assert_eq!(variant.requires_variant_engine(), needs_engine);
            assert_eq!(variant.to_string(), key);
            assert_eq!(key.parse::<Variant>().unwrap(), variant);
        }
    }

    #[test]
    fn normalizes_lichess_pgn_and_uci_aliases() {
        for (name, expected) in [
            ("Standard", Variant::Standard),
            ("Chess", Variant::Standard),
            ("From Position", Variant::Standard),
            ("Chess960", Variant::Chess960),
            ("Fischerandom", Variant::Chess960),
            ("Fischer Random", Variant::Chess960),
            ("FRC", Variant::Chess960),
            ("Giveaway", Variant::Antichess),
            ("Giveaway (Antichess)", Variant::Antichess),
            ("Giveaway chess", Variant::Antichess),
            ("Suicide", Variant::Antichess),
            ("Antichess", Variant::Antichess),
            ("Atomic", Variant::Atomic),
            ("Crazyhouse", Variant::Crazyhouse),
            ("Horde", Variant::Horde),
            ("King of the Hill", Variant::KingOfTheHill),
            ("kingOfTheHill", Variant::KingOfTheHill),
            ("KOTH", Variant::KingOfTheHill),
            ("Racing Kings", Variant::RacingKings),
            ("racingKings", Variant::RacingKings),
            ("Three-check", Variant::ThreeCheck),
            ("threeCheck", Variant::ThreeCheck),
            ("3check", Variant::ThreeCheck),
            ("3-check", Variant::ThreeCheck),
        ] {
            assert_eq!(Variant::from_name(name), Some(expected), "{name}");
            assert_eq!(Variant::from_tag(name), expected, "{name}");
        }
        assert_eq!(Variant::from_name("nonsense"), None);
        assert_eq!(Variant::from_tag("nonsense"), Variant::Standard);
        assert!("nonsense".parse::<Variant>().is_err());
    }

    #[test]
    fn aliases_all_resolve_to_their_variant() {
        for variant in Variant::ALL {
            for alias in variant.aliases() {
                assert_eq!(Variant::from_name(alias), Some(variant), "{alias}");
            }
        }
    }

    #[test]
    fn start_fens_are_legal_for_every_variant() {
        for variant in Variant::ALL {
            let fen = variant.start_fen();
            let pos = GamePosition::from_fen_variant(&fen, variant)
                .unwrap_or_else(|err| panic!("{variant:?}: {fen}: {err}"));
            assert_eq!(pos.variant(), variant);
            assert!(!pos.legal_moves().is_empty(), "{variant:?}: {fen}");
            assert_eq!(pos.turn(), Color::White);
        }
        assert!(Variant::Standard.start_fen().starts_with(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
        ));
        assert_eq!(
            Variant::Chess960.start_fen(),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w HAha - 0 1"
        );
        assert!(Variant::Antichess.start_fen().contains(" w - - 0 1"));
        assert!(Variant::Crazyhouse.start_fen().contains("[]"));
        assert!(Variant::ThreeCheck.start_fen().contains("3+3"));
    }

    #[test]
    fn detects_variant_from_fen_features() {
        assert_eq!(
            Variant::from_fen("4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1"),
            Some(Variant::Crazyhouse)
        );
        assert_eq!(
            Variant::from_fen("4k3/8/8/8/8/8/8/4K3 w - - 1+3 0 1"),
            Some(Variant::ThreeCheck)
        );
        assert_eq!(
            Variant::from_fen("bqnbrkrn/pppppppp/8/8/8/8/PPPPPPPP/BQNBRKRN w GEge - 0 1"),
            Some(Variant::Chess960)
        );
        assert_eq!(
            Variant::from_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"),
            Some(Variant::Standard)
        );
        assert_eq!(Variant::from_fen("nonsense"), None);
    }
}
