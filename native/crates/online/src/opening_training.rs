//! Opening training book policy ported from v0.3.3 `src/utils/openingTraining.ts`
//! (with the bundled opening entries parsed by `opening_book`).

use serde::{Deserialize, Serialize};

pub const OPENING_TRAINING_BOOK_JSON: &str = include_str!("../data/openingTraining.json");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpponentMode {
    #[default]
    Line,
    Uniform,
    Proportional,
    Top,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookCandidate {
    pub san: String,
    pub weight: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningTrainingOptions {
    /// null = whole bundled book; otherwise a family name.
    pub book_id: Option<String>,
    pub opponent_mode: OpponentMode,
    pub strict_top_move: bool,
    pub mandatory_plies: u32,
}

impl Default for OpeningTrainingOptions {
    fn default() -> Self {
        Self {
            book_id: None,
            opponent_mode: OpponentMode::Line,
            strict_top_move: false,
            mandatory_plies: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpeningBookEntry {
    pub pgn: String,
    #[serde(default)]
    pub family: Option<String>,
}

fn is_move_number_token(token: &str) -> bool {
    // JS `/^\d+\.+$/`: one or more digits followed by one or more dots.
    let digits_end = token.chars().take_while(|ch| ch.is_ascii_digit()).count();
    digits_end > 0
        && digits_end < token.chars().count()
        && token.chars().skip(digits_end).all(|ch| ch == '.')
}

pub fn tokenize_pgn(pgn: &str) -> Vec<String> {
    pgn.split_whitespace()
        .filter(|token| !token.is_empty() && !is_move_number_token(token))
        .map(str::to_owned)
        .collect()
}

/// Weighted continuations after `played_sans`, most popular first.
pub fn book_candidates(
    entries: &[OpeningBookEntry],
    played_sans: &[String],
    book_id: Option<&str>,
) -> Vec<BookCandidate> {
    let mut counts = std::collections::BTreeMap::<String, u32>::new();
    for entry in entries {
        if let Some(book_id) = book_id {
            if entry.family.as_deref() != Some(book_id) {
                continue;
            }
        }
        let tokens = tokenize_pgn(&entry.pgn);
        if tokens.len() <= played_sans.len() {
            continue;
        }
        if tokens
            .iter()
            .zip(played_sans.iter())
            .any(|(token, played)| token != played)
        {
            continue;
        }
        let san = tokens[played_sans.len()].clone();
        *counts.entry(san).or_insert(0) += 1;
    }
    let mut candidates: Vec<BookCandidate> = counts
        .into_iter()
        .map(|(san, weight)| BookCandidate { san, weight })
        .collect();
    candidates.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.san.cmp(&b.san)));
    candidates
}

/// The most popular continuation; ties break on SAN deterministically.
pub fn top_book_move(candidates: &[BookCandidate]) -> Option<String> {
    let mut best: Option<&BookCandidate> = None;
    for candidate in candidates {
        let better = match best {
            None => true,
            Some(best) => {
                candidate.weight > best.weight
                    || (candidate.weight == best.weight && candidate.san.cmp(&best.san) == std::cmp::Ordering::Less)
            }
        };
        if better {
            best = Some(candidate);
        }
    }
    best.map(|candidate| candidate.san.clone())
}

fn clamp_roll(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        0.0
    } else if value >= 1.0 {
        0.999_999_999
    } else {
        value
    }
}

/// Pick the opponent's next move. `rng` returns a number in [0, 1) and is
/// injected so the choice can be tested.
pub fn choose_book_move(
    candidates: &[BookCandidate],
    mode: OpponentMode,
    rng: &mut impl FnMut() -> f64,
) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    if mode == OpponentMode::Top {
        return top_book_move(candidates);
    }
    if mode == OpponentMode::Uniform {
        let index = (clamp_roll(rng()) * candidates.len() as f64).floor() as usize;
        return Some(candidates[index.min(candidates.len() - 1)].san.clone());
    }
    let filtered: Vec<&BookCandidate> = candidates
        .iter()
        .filter(|candidate| candidate.weight > 0)
        .collect();
    let pool: Vec<&BookCandidate> = if filtered.is_empty() {
        candidates.iter().collect()
    } else {
        filtered
    };
    let total: f64 = pool.iter().map(|candidate| candidate.weight as f64).sum();
    if total <= 0.0 {
        let index = (clamp_roll(rng()) * pool.len() as f64).floor() as usize;
        return Some(pool[index.min(pool.len() - 1)].san.clone());
    }
    let mut roll = clamp_roll(rng()) * total;
    for candidate in &pool {
        roll -= candidate.weight as f64;
        if roll < 0.0 {
            return Some(candidate.san.clone());
        }
    }
    pool.last().map(|candidate| candidate.san.clone())
}

/// Strict mode: the played move must be the most popular book continuation.
pub fn is_strict_move_acceptable(
    played_san: &str,
    candidates: &[BookCandidate],
    fallback_san: Option<&str>,
) -> bool {
    let top = top_book_move(candidates).or_else(|| fallback_san.map(str::to_owned));
    top.is_none_or(|top| played_san == top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<OpeningBookEntry> {
        vec![
            OpeningBookEntry {
                pgn: "1. e4 e5 2. Nf3".into(),
                family: Some("Open Game".into()),
            },
            OpeningBookEntry {
                pgn: "1. e4 c5 2. Nf3".into(),
                family: Some("Sicilian".into()),
            },
            OpeningBookEntry {
                pgn: "1. e4 c5 2. Nc3".into(),
                family: Some("Sicilian".into()),
            },
            OpeningBookEntry {
                pgn: "1. d4 d5 2. c4".into(),
                family: Some("Closed Game".into()),
            },
        ]
    }

    fn sequence(values: &'static [f64]) -> impl FnMut() -> f64 {
        let mut index = 0usize;
        move || {
            let value = values.get(index).copied().unwrap_or(0.0);
            index += 1;
            value
        }
    }

    #[test]
    fn counts_continuations_after_prefix() {
        assert_eq!(
            book_candidates(&entries(), &["e4".to_owned()], None),
            vec![
                BookCandidate {
                    san: "c5".into(),
                    weight: 2
                },
                BookCandidate {
                    san: "e5".into(),
                    weight: 1
                }
            ]
        );
        assert_eq!(
            book_candidates(&entries(), &["e4".to_owned()], Some("Sicilian")),
            vec![BookCandidate {
                san: "c5".into(),
                weight: 2
            }]
        );
        assert!(book_candidates(
            &entries(),
            &["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()],
            None
        )
        .is_empty());
        assert!(book_candidates(&entries(), &["a3".to_owned()], None).is_empty());
    }

    #[test]
    fn top_move_and_tie_breaking_are_deterministic() {
        assert_eq!(
            top_book_move(&book_candidates(&entries(), &["e4".to_owned()], None)).as_deref(),
            Some("c5")
        );
        assert_eq!(top_book_move(&[]), None);
        assert_eq!(
            top_book_move(&[
                BookCandidate {
                    san: "Nf3".into(),
                    weight: 1
                },
                BookCandidate {
                    san: "Nc3".into(),
                    weight: 1
                }
            ])
            .as_deref(),
            Some("Nc3")
        );
    }

    #[test]
    fn chooses_moves_in_each_mode() {
        let candidates = vec![
            BookCandidate {
                san: "c5".into(),
                weight: 3,
            },
            BookCandidate {
                san: "e5".into(),
                weight: 1,
            },
        ];
        assert_eq!(
            choose_book_move(&[], OpponentMode::Proportional, &mut || 0.0),
            None
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Top, &mut || 0.99).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || 0.0).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || 0.5).as_deref(),
            Some("e5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.0).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.74).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut || 0.76).as_deref(),
            Some("e5")
        );
        let zero = vec![
            BookCandidate {
                san: "a3".into(),
                weight: 0,
            },
            BookCandidate {
                san: "h3".into(),
                weight: 0,
            },
        ];
        assert_eq!(
            choose_book_move(&zero, OpponentMode::Proportional, &mut || 0.0).as_deref(),
            Some("a3")
        );
        assert_eq!(
            choose_book_move(&zero, OpponentMode::Proportional, &mut || 0.9).as_deref(),
            Some("h3")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || 1.0).as_deref(),
            Some("e5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Uniform, &mut || -1.0).as_deref(),
            Some("c5")
        );
        let mut rng = sequence(&[0.1, 0.9]);
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut rng).as_deref(),
            Some("c5")
        );
        assert_eq!(
            choose_book_move(&candidates, OpponentMode::Proportional, &mut rng).as_deref(),
            Some("e5")
        );
    }

    #[test]
    fn strict_move_acceptance_matches_policy() {
        let candidates = book_candidates(&entries(), &["e4".to_owned()], None);
        assert!(is_strict_move_acceptable("c5", &candidates, None));
        assert!(!is_strict_move_acceptable("e5", &candidates, None));
        assert!(is_strict_move_acceptable("a3", &[], None));
        assert!(is_strict_move_acceptable("Nf3", &[], Some("Nf3")));
        assert!(!is_strict_move_acceptable("Nc3", &[], Some("Nf3")));
    }

    #[test]
    fn tokenizes_pgn_removing_move_numbers_only() {
        assert_eq!(
            tokenize_pgn("1. e4 e5 2. Nf3"),
            vec!["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()]
        );
        assert_eq!(tokenize_pgn("1... e4"), vec!["e4".to_owned()]);
    }
}
