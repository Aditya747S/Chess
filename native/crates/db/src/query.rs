//! Query contracts and pure SQL-building helpers matching v0.3.3
//! (`src-tauri/src/db/mod.rs`, `search.rs`, generated TypeScript bindings).
//!
//! SQL clauses use the current DuckDB dialect/extension functions so the
//! eventual DuckDB reader has identical filter semantics. Do not feed these
//! clauses to SQLite; the legacy SQLite reader intentionally has its own
//! simple keyset contract.

use serde::{Deserialize, Serialize};

pub const DEFAULT_PAGE_SIZE: u32 = 25;
pub const MAX_PAGE_SIZE: u32 = 500;

/// SQL predicate excluding variant PGN blobs from aix-only position search
/// (from `src-tauri/src/db/annotations.rs`).
pub const STANDARD_MOVEDATA_SQL: &str =
    "(movedata IS NULL OR substr(movedata::VARCHAR, 1, 10) <> 'CHESSVPGN1')";
pub const VARIANT_PGN_MAGIC_LEN: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sides {
    BlackWhite,
    WhiteBlack,
    Any,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameSort {
    #[default]
    #[serde(rename = "id")]
    Id,
    #[serde(rename = "date")]
    Date,
    #[serde(rename = "whiteElo")]
    WhiteElo,
    #[serde(rename = "blackElo")]
    BlackElo,
    #[serde(rename = "averageElo")]
    AverageElo,
    #[serde(rename = "ply_count")]
    PlyCount,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SortDirection {
    #[serde(rename = "asc")]
    Asc,
    #[default]
    #[serde(rename = "desc")]
    Desc,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryOptions<SortT> {
    pub skip_count: bool,
    pub page: Option<i32>,
    pub page_size: Option<i32>,
    pub sort: SortT,
    pub direction: SortDirection,
}

impl<SortT: Default> Default for QueryOptions<SortT> {
    fn default() -> Self {
        Self {
            skip_count: false,
            page: None,
            page_size: None,
            sort: SortT::default(),
            direction: SortDirection::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PositionQueryJs {
    pub fen: String,
    pub type_: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameQuery {
    pub options: Option<QueryOptions<GameSort>>,
    pub player1: Option<String>,
    pub player2: Option<String>,
    pub tournament: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub range1: Option<(i32, i32)>,
    pub range2: Option<(i32, i32)>,
    pub sides: Option<Sides>,
    pub outcome: Option<String>,
    pub position: Option<PositionQueryJs>,
    /// Used by position search (`search.rs`), not by `get_games` at v0.3.3.
    pub wanted_result: Option<String>,
}

impl GameQuery {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn position(mut self, position: PositionQueryJs) -> Self {
        self.position = Some(position);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryResponse<T> {
    pub data: T,
    pub count: Option<i32>,
}

/// Bounded paged request derived from the current QueryOptions fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    page: u32,
    page_size: u32,
}

impl PageRequest {
    pub fn new(page: i32, page_size: i32) -> Self {
        let size = page_size.clamp(1, MAX_PAGE_SIZE as i32) as u32;
        let page = page.max(1) as u32;
        Self {
            page,
            page_size: size,
        }
    }

    pub fn from_options<SortT>(options: &QueryOptions<SortT>) -> Self {
        Self::new(
            options.page.unwrap_or(1),
            options.page_size.unwrap_or(DEFAULT_PAGE_SIZE as i32),
        )
    }

    pub fn page(&self) -> u32 {
        self.page
    }

    pub fn page_size(&self) -> u32 {
        self.page_size
    }

    pub fn limit(&self) -> u32 {
        self.page_size
    }

    pub fn offset(&self) -> u64 {
        u64::from(self.page.saturating_sub(1)) * u64::from(self.page_size)
    }
}

/// Returns `(limit, offset)` for SQL `LIMIT/OFFSET`, bounded to
/// `1..=MAX_PAGE_SIZE` and page >= 1.
pub fn normalize_pagination(page: Option<i32>, page_size: Option<i32>) -> (u32, u64) {
    let request = PageRequest::new(
        page.unwrap_or(1),
        page_size.unwrap_or(DEFAULT_PAGE_SIZE as i32),
    );
    (request.limit(), request.offset())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "PlayerSort")]
pub enum PlayerSort {
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "elo")]
    Elo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerQuery {
    pub options: QueryOptions<PlayerSort>,
    pub name: Option<String>,
    pub range: Option<(i32, i32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TournamentSort {
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "games_count")]
    GamesCount,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TournamentQuery {
    pub options: QueryOptions<TournamentSort>,
    pub name: Option<String>,
}

/// Escapes a value as a single-quoted SQL string, matching the current backend.
pub fn sql_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Lightweight FEN shape gate. The current backend calls shakmaty's
/// `Fen::from_ascii` here; full validation should be wired when `chess_core`
/// exposes it. Shape checks reject obviously invalid input so we never inject
/// a broken position call.
fn is_plausible_fen(fen: &str) -> bool {
    let fields: Vec<&str> = fen.split_whitespace().collect();
    if fields.len() < 4 {
        return false;
    }
    let ranks: Vec<&str> = fields[0].split('/').collect();
    if ranks.len() != 8 {
        return false;
    }
    for rank in ranks {
        let mut squares = 0u32;
        for ch in rank.chars() {
            if let Some(digit) = ch.to_digit(10) {
                if digit == 0 || digit > 8 {
                    return false;
                }
                squares += digit;
            } else if "pnbrqkPNBRQK".contains(ch) {
                squares += 1;
            } else {
                return false;
            }
        }
        if squares != 8 {
            return false;
        }
    }
    matches!(fields[1], "w" | "b") && fields[2].chars().all(|c| "KQkq-".contains(c))
}

/// Pure equivalent of `build_game_where_clauses` at v0.3.3. Returns SQL
/// predicates without the leading `WHERE`.
pub fn build_game_where_clauses(query: &GameQuery) -> Vec<String> {
    let mut clauses = Vec::new();

    if let Some(outcome) = query.outcome.as_deref() {
        clauses.push(format!("result = {}", sql_literal(outcome)));
    }

    if let Some(start_date) = query.start_date.as_deref() {
        clauses.push(format!(
            "utc_timestamp >= strptime({}, '%Y.%m.%d')",
            sql_literal(start_date)
        ));
    }

    if let Some(end_date) = query.end_date.as_deref() {
        clauses.push(format!(
            "utc_timestamp < strptime({}, '%Y.%m.%d') + INTERVAL 1 DAY",
            sql_literal(end_date)
        ));
    }

    if let Some(tournament) = query.tournament.as_deref() {
        clauses.push(format!("event = {}", sql_literal(tournament)));
    }

    match query.sides.as_ref() {
        Some(Sides::WhiteBlack) => {
            if let Some(player1) = query.player1.as_deref() {
                clauses.push(format!("white = {}", sql_literal(player1)));
            }
            if let Some(player2) = query.player2.as_deref() {
                clauses.push(format!("black = {}", sql_literal(player2)));
            }
            if let Some((low, high)) = query.range1 {
                clauses.push(format!("white_rating BETWEEN {low} AND {high}"));
            }
            if let Some((low, high)) = query.range2 {
                clauses.push(format!("black_rating BETWEEN {low} AND {high}"));
            }
        }
        Some(Sides::BlackWhite) => {
            if let Some(player1) = query.player1.as_deref() {
                clauses.push(format!("black = {}", sql_literal(player1)));
            }
            if let Some(player2) = query.player2.as_deref() {
                clauses.push(format!("white = {}", sql_literal(player2)));
            }
            if let Some((low, high)) = query.range1 {
                clauses.push(format!("black_rating BETWEEN {low} AND {high}"));
            }
            if let Some((low, high)) = query.range2 {
                clauses.push(format!("white_rating BETWEEN {low} AND {high}"));
            }
        }
        Some(Sides::Any) => {
            if let Some(player1) = query.player1.as_deref() {
                let lit = sql_literal(player1);
                clauses.push(format!("(white = {lit} OR black = {lit})"));
            }
            if let Some(player2) = query.player2.as_deref() {
                let lit = sql_literal(player2);
                clauses.push(format!("(white = {lit} OR black = {lit})"));
            }
            if let (Some(range1), Some(range2)) = (query.range1, query.range2) {
                clauses.push(format!(
                    "((white_rating BETWEEN {} AND {}) OR (black_rating BETWEEN {} AND {}) OR (white_rating BETWEEN {} AND {}) OR (black_rating BETWEEN {} AND {}))",
                    range1.0, range1.1, range1.0, range1.1, range2.0, range2.1, range2.0, range2.1,
                ));
            } else {
                if let Some(range1) = query.range1 {
                    clauses.push(format!(
                        "((white_rating BETWEEN {} AND {}) OR (black_rating BETWEEN {} AND {}))",
                        range1.0, range1.1, range1.0, range1.1,
                    ));
                }
                if let Some(range2) = query.range2 {
                    clauses.push(format!(
                        "((white_rating BETWEEN {} AND {}) OR (black_rating BETWEEN {} AND {}))",
                        range2.0, range2.1, range2.0, range2.1,
                    ));
                }
            }
        }
        None => {}
    }

    if let Some(position) = query.position.as_ref() {
        let position_clause = if position.type_ == "exact"
            && position.fen.split_whitespace().count() >= 2
            && is_plausible_fen(&position.fen)
        {
            Some(format!(
                "matches_fen(movedata, {}, fen)",
                sql_literal(&position.fen)
            ))
        } else if position.type_ == "scoutfish" {
            Some(format!(
                "scoutfish_query(movedata, {}, fen)",
                sql_literal(&position.fen)
            ))
        } else {
            None
        };
        if let Some(position_clause) = position_clause {
            // The aix position functions only understand standard games.
            clauses.push(STANDARD_MOVEDATA_SQL.to_owned());
            clauses.push(position_clause);
        }
    }

    clauses
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlParam {
    Text(String),
    Integer(i64),
}

impl SqlParam {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn integer(value: i64) -> Self {
        Self::Integer(value)
    }
}

/// Parameterized SQL predicate fragments. Every user value is a `?` bind
/// parameter; identifiers come only from fixed internal match arms.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SqlFilter {
    pub clauses: Vec<String>,
    pub params: Vec<SqlParam>,
}

impl SqlFilter {
    pub fn is_empty(&self) -> bool {
        self.clauses.is_empty()
    }

    pub fn push(&mut self, clause: impl Into<String>) {
        self.clauses.push(clause.into());
    }

    pub fn push_text(&mut self, clause: impl Into<String>, value: impl Into<String>) {
        self.clauses.push(clause.into());
        self.params.push(SqlParam::Text(value.into()));
    }

    pub fn push_integer(&mut self, clause: impl Into<String>, value: i64) {
        self.clauses.push(clause.into());
        self.params.push(SqlParam::Integer(value));
    }

    pub fn where_sql(&self) -> String {
        if self.clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", self.clauses.join(" AND "))
        }
    }
}

fn push_range(filter: &mut SqlFilter, column: &str, range: (i32, i32)) {
    filter.clauses.push(format!("{column} BETWEEN ? AND ?"));
    filter.params.push(SqlParam::Integer(range.0.into()));
    filter.params.push(SqlParam::Integer(range.1.into()));
}

fn push_any_rating_range(filter: &mut SqlFilter, range: (i32, i32)) {
    filter.clauses.push(format!(
        "((white_rating BETWEEN ? AND ?) OR (black_rating BETWEEN ? AND ?))"
    ));
    for _ in 0..2 {
        filter.params.push(SqlParam::Integer(range.0.into()));
        filter.params.push(SqlParam::Integer(range.1.into()));
    }
}

fn push_player_any(filter: &mut SqlFilter, player: &str) {
    filter.clauses.push("(white = ? OR black = ?)".into());
    filter.params.push(SqlParam::text(player));
    filter.params.push(SqlParam::text(player));
}

fn push_side_filters(filter: &mut SqlFilter, query: &GameQuery) {
    match query.sides.as_ref() {
        Some(Sides::WhiteBlack) => {
            if let Some(player1) = query.player1.as_deref() {
                filter.push_text("white = ?", player1);
            }
            if let Some(player2) = query.player2.as_deref() {
                filter.push_text("black = ?", player2);
            }
            if let Some(range1) = query.range1 {
                push_range(filter, "white_rating", range1);
            }
            if let Some(range2) = query.range2 {
                push_range(filter, "black_rating", range2);
            }
        }
        Some(Sides::BlackWhite) => {
            if let Some(player1) = query.player1.as_deref() {
                filter.push_text("black = ?", player1);
            }
            if let Some(player2) = query.player2.as_deref() {
                filter.push_text("white = ?", player2);
            }
            if let Some(range1) = query.range1 {
                push_range(filter, "black_rating", range1);
            }
            if let Some(range2) = query.range2 {
                push_range(filter, "white_rating", range2);
            }
        }
        Some(Sides::Any) => {
            if let Some(player1) = query.player1.as_deref() {
                push_player_any(filter, player1);
            }
            if let Some(player2) = query.player2.as_deref() {
                push_player_any(filter, player2);
            }
            if let (Some(range1), Some(range2)) = (query.range1, query.range2) {
                filter.clauses.push(
                    "((white_rating BETWEEN ? AND ?) OR (black_rating BETWEEN ? AND ?) OR (white_rating BETWEEN ? AND ?) OR (black_rating BETWEEN ? AND ?))"
                        .into(),
                );
                for range in [range1, range1, range2, range2] {
                    filter.params.push(SqlParam::Integer(range.0.into()));
                    filter.params.push(SqlParam::Integer(range.1.into()));
                }
            } else {
                if let Some(range1) = query.range1 {
                    push_any_rating_range(filter, range1);
                }
                if let Some(range2) = query.range2 {
                    push_any_rating_range(filter, range2);
                }
            }
        }
        None => {}
    }
}

fn push_date_filters(filter: &mut SqlFilter, query: &GameQuery) {
    if let Some(start_date) = query.start_date.as_deref() {
        filter.push_text(
            "utc_timestamp >= strptime(?, '%Y.%m.%d')",
            start_date,
        );
    }
    if let Some(end_date) = query.end_date.as_deref() {
        filter.push_text(
            "utc_timestamp < strptime(?, '%Y.%m.%d') + INTERVAL 1 DAY",
            end_date,
        );
    }
}

/// Parameterized equivalent of [`build_game_where_clauses`] for execution
/// against DuckDB. Same predicate order/semantics, but all user values are
/// bind parameters instead of interpolated literals.
pub fn build_game_filters(query: &GameQuery) -> SqlFilter {
    let mut filter = SqlFilter::default();

    if let Some(outcome) = query.outcome.as_deref() {
        filter.push_text("result = ?", outcome);
    }
    push_date_filters(&mut filter, query);
    if let Some(tournament) = query.tournament.as_deref() {
        filter.push_text("event = ?", tournament);
    }
    push_side_filters(&mut filter, query);

    if let Some(position) = query.position.as_ref() {
        let fen = position.fen.as_str();
        if position.type_ == "exact"
            && fen.split_whitespace().count() >= 2
            && is_plausible_fen(fen)
        {
            // The aix position functions only understand standard games.
            filter.clauses.push(STANDARD_MOVEDATA_SQL.to_owned());
            filter.clauses.push("matches_fen(movedata, ?, fen)".into());
            filter.params.push(SqlParam::text(fen));
        } else if position.type_ == "scoutfish" {
            filter.clauses.push(STANDARD_MOVEDATA_SQL.to_owned());
            filter.clauses.push("scoutfish_query(movedata, ?, fen)".into());
            filter.params.push(SqlParam::text(fen));
        }
    }

    filter
}

/// Mirrors `position_filters` in `src-tauri/src/db/search.rs` with bind
/// parameters. Unlike [`build_game_filters`], `Sides::Any` with two players
/// matches them on opposite sides and `Neither` defaults to White/Black.
pub fn position_filters(query: &GameQuery) -> SqlFilter {
    let mut filter = SqlFilter::default();
    if let Some(outcome) = query.outcome.as_deref() {
        filter.push_text("result = ?", outcome);
    }
    if let Some(wanted) = query.wanted_result.as_deref() {
        let mapped = match wanted {
            "whitewon" => Some("1-0"),
            "blackwon" => Some("0-1"),
            "draw" => Some("1/2-1/2"),
            _ => None,
        };
        if let Some(result) = mapped {
            filter.push_text("result = ?", result);
        }
    }
    push_date_filters(&mut filter, query);
    if let Some(tournament) = query.tournament.as_deref() {
        filter.push_text("event = ?", tournament);
    }

    match query.sides.as_ref() {
        Some(Sides::Any) => {
            match (query.player1.as_deref(), query.player2.as_deref()) {
                (Some(player1), Some(player2)) => {
                    filter.clauses.push(
                        "((white = ? AND black = ?) OR (white = ? AND black = ?))".into(),
                    );
                    filter.params.push(SqlParam::text(player1));
                    filter.params.push(SqlParam::text(player2));
                    filter.params.push(SqlParam::text(player2));
                    filter.params.push(SqlParam::text(player1));
                }
                (Some(player1), None) => push_player_any(&mut filter, player1),
                (None, Some(player2)) => push_player_any(&mut filter, player2),
                (None, None) => {}
            }
            if let (Some(range1), Some(range2)) = (query.range1, query.range2) {
                filter.clauses.push(
                    "((white_rating BETWEEN ? AND ?) OR (black_rating BETWEEN ? AND ?) OR (white_rating BETWEEN ? AND ?) OR (black_rating BETWEEN ? AND ?))"
                        .into(),
                );
                for range in [range1, range1, range2, range2] {
                    filter.params.push(SqlParam::Integer(range.0.into()));
                    filter.params.push(SqlParam::Integer(range.1.into()));
                }
            } else {
                if let Some(range1) = query.range1 {
                    push_any_rating_range(&mut filter, range1);
                }
                if let Some(range2) = query.range2 {
                    push_any_rating_range(&mut filter, range2);
                }
            }
        }
        None => {
            if let Some(player1) = query.player1.as_deref() {
                filter.push_text("white = ?", player1);
            }
            if let Some(player2) = query.player2.as_deref() {
                filter.push_text("black = ?", player2);
            }
            if let Some(range1) = query.range1 {
                push_range(&mut filter, "white_rating", range1);
            }
            if let Some(range2) = query.range2 {
                push_range(&mut filter, "black_rating", range2);
            }
        }
        Some(Sides::WhiteBlack) | Some(Sides::BlackWhite) => {
            match query.sides.as_ref() {
                Some(Sides::WhiteBlack) => {
                    if let Some(player1) = query.player1.as_deref() {
                        filter.push_text("white = ?", player1);
                    }
                    if let Some(player2) = query.player2.as_deref() {
                        filter.push_text("black = ?", player2);
                    }
                    if let Some(range1) = query.range1 {
                        push_range(&mut filter, "white_rating", range1);
                    }
                    if let Some(range2) = query.range2 {
                        push_range(&mut filter, "black_rating", range2);
                    }
                }
                Some(Sides::BlackWhite) => {
                    if let Some(player1) = query.player1.as_deref() {
                        filter.push_text("black = ?", player1);
                    }
                    if let Some(player2) = query.player2.as_deref() {
                        filter.push_text("white = ?", player2);
                    }
                    if let Some(range1) = query.range1 {
                        push_range(&mut filter, "black_rating", range1);
                    }
                    if let Some(range2) = query.range2 {
                        push_range(&mut filter, "white_rating", range2);
                    }
                }
                _ => {}
            }
        }
    }

    filter
}

/// Parameterized name search: each alphanumeric term must appear in the
/// normalized lowercased `name` column. Mirrors [`name_search_clauses`].
pub fn name_search_filters(query: &str) -> SqlFilter {
    let mut filter = SqlFilter::default();
    for term in query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
    {
        filter.clauses.push(
            r"contains(regexp_replace(lower(name), '[^\p{L}\p{N}]+', ' ', 'g'), lower(?))"
                .into(),
        );
        filter.params.push(SqlParam::text(term));
    }
    filter
}

/// SQL ORDER BY expression for a [`GameSort`].
///
/// Default sort is [`GameSort::Id`] (descending by default via
/// [`SortDirection::Desc`]). The expression is a fixed internal identifier,
/// never user input.
pub fn game_sort_expression(sort: &GameSort) -> &'static str {
    match sort {
        GameSort::Id => "id",
        GameSort::Date => "utc_timestamp",
        GameSort::WhiteElo => "white_rating",
        GameSort::BlackElo => "black_rating",
        GameSort::AverageElo => {
            "(COALESCE(white_rating::INTEGER, 0) + COALESCE(black_rating::INTEGER, 0)) / 2.0"
        }
        GameSort::PlyCount => "ply_count",
    }
}

/// Mirrors `name_search_clauses` in `src-tauri/src/db/mod.rs` (word-order
/// independent, punctuation-insensitive).
pub fn name_search_clauses(query: &str) -> Vec<String> {
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(|term| {
            format!(
                r"contains(regexp_replace(lower(name), '[^\p{{L}}\p{{N}}]+', ' ', 'g'), lower({}))",
                sql_literal(term)
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn query_serialization_matches_generated_typescript_shape() {
        let query = GameQuery {
            options: Some(QueryOptions {
                skip_count: true,
                page: Some(2),
                page_size: Some(25),
                sort: GameSort::AverageElo,
                direction: SortDirection::Asc,
            }),
            sides: Some(Sides::Any),
            position: Some(PositionQueryJs {
                fen: "8/8/8/8/8/8/8/8 w - - 0 1".into(),
                type_: "exact".into(),
            }),
            ..GameQuery::default()
        };
        let value = serde_json::to_value(query).unwrap();
        assert_eq!(value["options"]["skipCount"], json!(true));
        assert_eq!(value["options"]["pageSize"], json!(25));
        assert_eq!(value["options"]["sort"], json!("averageElo"));
        assert_eq!(value["options"]["direction"], json!("asc"));
        assert_eq!(value["sides"], json!("Any"));
        assert_eq!(value["position"]["type_"], json!("exact"));
        let roundtrip: GameQuery = serde_json::from_value(value).unwrap();
        assert_eq!(roundtrip.options.unwrap().sort, GameSort::AverageElo);
    }

    #[test]
    fn pagination_is_bounded_and_matches_defaults() {
        assert_eq!(normalize_pagination(None, None), (25, 0));
        assert_eq!(normalize_pagination(Some(2), Some(10)), (10, 10));
        assert_eq!(normalize_pagination(Some(0), Some(0)), (1, 0));
        assert_eq!(normalize_pagination(Some(-5), Some(-1)), (1, 0));
        assert_eq!(normalize_pagination(Some(1), Some(9999)), (MAX_PAGE_SIZE, 0));
        let options = QueryOptions::<GameSort> {
            page: Some(3),
            page_size: Some(50),
            ..Default::default()
        };
        let request = PageRequest::from_options(&options);
        assert_eq!(request.limit(), 50);
        assert_eq!(request.offset(), 100);
    }

    #[test]
    fn where_clauses_escape_and_match_current_semantics() {
        let mut query = GameQuery::new();
        query.outcome = Some("O'Brien".into());
        query.tournament = Some("Tata Steel".into());
        query.player1 = Some("Carlsen".into());
        query.range1 = Some((2700, 2900));
        query.sides = Some(Sides::WhiteBlack);
        query.start_date = Some("2024.01.01".into());
        query.end_date = Some("2024.12.31".into());
        let clauses = build_game_where_clauses(&query);
        assert_eq!(
            clauses,
            vec![
                "result = 'O''Brien'".to_owned(),
                "utc_timestamp >= strptime('2024.01.01', '%Y.%m.%d')".to_owned(),
                "utc_timestamp < strptime('2024.12.31', '%Y.%m.%d') + INTERVAL 1 DAY".to_owned(),
                "event = 'Tata Steel'".to_owned(),
                "white = 'Carlsen'".to_owned(),
                "white_rating BETWEEN 2700 AND 2900".to_owned(),
            ]
        );

        query.sides = Some(Sides::BlackWhite);
        assert!(build_game_where_clauses(&query)
            .iter()
            .any(|c| c == "black = 'Carlsen'"));
        query.sides = Some(Sides::Any);
        assert!(build_game_where_clauses(&query)
            .iter()
            .any(|c| c == "(white = 'Carlsen' OR black = 'Carlsen')"));
        assert_eq!(game_sort_expression(&GameSort::PlyCount), "ply_count");
    }

    #[test]
    fn position_clauses_require_valid_shape_and_skip_variant_games() {
        let mut query = GameQuery::new().position(PositionQueryJs {
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            type_: "exact".into(),
        });
        let clauses = build_game_where_clauses(&query);
        assert_eq!(clauses.len(), 2);
        assert_eq!(clauses[0], STANDARD_MOVEDATA_SQL);
        assert!(clauses[1].starts_with("matches_fen(movedata, "));

        query.position = Some(PositionQueryJs {
            fen: "not a fen".into(),
            type_: "exact".into(),
        });
        assert!(build_game_where_clauses(&query).is_empty());

        query.position = Some(PositionQueryJs {
            fen: "{\"query\":[]}".into(),
            type_: "scoutfish".into(),
        });
        let scout = build_game_where_clauses(&query);
        assert_eq!(scout.len(), 2);
        assert!(scout[1].starts_with("scoutfish_query(movedata, '{\"query\":[]}', fen)"));
    }

    #[test]
    fn name_search_splits_punctuation_and_escapes_terms() {
        let clauses = name_search_clauses("  Carlsen, Magnus ");
        assert_eq!(clauses.len(), 2);
        assert!(clauses[0].contains("lower('Carlsen')"));
        assert!(clauses[1].contains("lower('Magnus')"));
        assert!(clauses[0].contains(r"\p{L}"));
        assert!(name_search_clauses(" ,.- ").is_empty());
        // Current backend splits on non-alphanumeric characters, so the
        // apostrophe in O'Brien becomes a separator; literal escaping is
        // still correct for every generated term.
        assert_eq!(name_search_clauses("O'Brien").len(), 2);
        assert_eq!(sql_literal("O'Brien"), "'O''Brien'");
    }

    #[test]
    fn parameterized_filters_keep_values_out_of_sql() {
        let mut query = GameQuery::new();
        query.outcome = Some("1-0' OR TRUE --".into());
        query.tournament = Some("Tata Steel".into());
        query.player1 = Some("O'Brien".into());
        query.player2 = Some("Carlsen".into());
        query.sides = Some(Sides::Any);
        query.range1 = Some((2700, 2800));
        query.start_date = Some("2024.01.01".into());
        let filter = build_game_filters(&query);
        assert!(filter.clauses.iter().all(|clause| !clause.contains("O'Brien")));
        assert!(filter.clauses.iter().all(|clause| !clause.contains("1-0")));
        assert_eq!(
            filter.clauses.iter().map(|c| c.matches('?').count()).sum::<usize>(),
            filter.params.len()
        );
        assert!(filter.params.contains(&SqlParam::text("1-0' OR TRUE --")));
        assert!(filter.params.contains(&SqlParam::text("O'Brien")));
        assert!(filter.params.contains(&SqlParam::text("Carlsen")));

        let names = name_search_filters("Carlsen, Magnus");
        assert_eq!(names.clauses.len(), 2);
        assert_eq!(names.params, vec![SqlParam::text("Carlsen"), SqlParam::text("Magnus")]);
        assert!(names.clauses.iter().all(|clause| clause.contains("lower(?)")));
        assert!(name_search_filters(" ,.- ").is_empty());

        query.position = Some(PositionQueryJs {
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
            type_: "exact".into(),
        });
        let positioned = build_game_filters(&query);
        assert!(positioned.clauses.contains(&"matches_fen(movedata, ?, fen)".to_owned()));
        assert_eq!(
            positioned
                .clauses
                .iter()
                .map(|c| c.matches('?').count())
                .sum::<usize>(),
            positioned.params.len()
        );
    }

    #[test]
    fn position_filter_semantics_match_search_backend() {
        let mut query = GameQuery::new();
        query.sides = Some(Sides::Any);
        query.player1 = Some("Alice".into());
        query.player2 = Some("Bob".into());
        query.wanted_result = Some("whitewon".into());
        let filter = position_filters(&query);
        assert!(filter
            .clauses
            .iter()
            .any(|c| c.contains("white = ? AND black = ?")));
        assert!(filter.params.contains(&SqlParam::text("1-0")));
        // Alice/Bob swap: A white/B black OR B white/A black.
        let params: Vec<_> = filter
            .params
            .iter()
            .filter_map(|p| match p {
                SqlParam::Text(v) => Some(v.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(&params[..4], &["1-0", "Alice", "Bob", "Bob"][..]);

        query.sides = None;
        query.player1 = Some("Alice".into());
        query.player2 = Some("Bob".into());
        query.range1 = Some((2000, 2200));
        let filter = position_filters(&query);
        assert!(filter.clauses.contains(&"white = ?".to_owned()));
        assert!(filter.clauses.contains(&"black = ?".to_owned()));
        assert_eq!(
            filter.clauses.iter().map(|c| c.matches('?').count()).sum::<usize>(),
            filter.params.len()
        );
    }
}
