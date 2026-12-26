//! Bridge wiring the `db` crate into the GPUI databases/files screens.
//! Provides real DB operations (query, import, export, maintenance, delete)
//! and file-inspection helpers. All DB work is synchronous; callers should
//! run heavy operations off the UI thread.

use std::path::{Path, PathBuf};

use db::legacy::LegacySqliteReader;
use db::models::{DatabaseInfo, Event, NormalizedGame, Player};
use db::query::{
    GameQuery, GameSort, PlayerQuery, PlayerSort, PositionQueryJs, QueryOptions, QueryResponse,
    Sides, SortDirection, TournamentQuery, TournamentSort,
};
use db::DatabaseFormat;
#[cfg(feature = "duckdb")]
use db::{Database, PgnImportOptions};
use insights::{
    DatasetAnalysisConfig, DatasetGoMode, SystemResources, VariantFilter, check_feasibility,
    estimate_dataset_analysis_time, format_duration,
};

/// Result of inspecting a discovered database file on disk without opening the
/// database engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatabaseInspection {
    pub format: DatabaseFormat,
    pub size_bytes: u64,
    pub status: String,
    pub needs_conversion: bool,
    pub title: String,
    pub description: String,
    pub game_count: Option<u64>,
    pub player_count: Option<u64>,
    pub event_count: Option<u64>,
    pub indexed: bool,
    pub error: Option<String>,
}

/// Human-readable label for a [`DatabaseFormat`].
pub fn database_format_label(format: DatabaseFormat) -> String {
    match format {
        DatabaseFormat::DuckDb => "DuckDB".to_owned(),
        DatabaseFormat::LegacySqlite => "Legacy SQLite".to_owned(),
        DatabaseFormat::Unknown => ui::i18n::t("Common.Unknown").to_owned(),
    }
}

/// Compact human-readable byte size (`G` / `M` / `K` / raw bytes).
pub fn format_database_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1}G", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0}K", bytes as f64 / 1024.0)
    } else {
        bytes.to_string()
    }
}

/// Inspects a database file using header magic and, when possible, reads
/// metadata (title/counts) without loading games.
pub fn inspect_database_file(path: &Path) -> DatabaseInspection {
    let format = DatabaseFormat::detect_file(path).unwrap_or(DatabaseFormat::Unknown);
    let size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let file_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("database")
        .to_owned();

    let mut inspection = DatabaseInspection {
        format,
        size_bytes,
        status: database_format_label(format),
        needs_conversion: format.is_legacy_sqlite(),
        title: file_name,
        description: String::new(),
        game_count: None,
        player_count: None,
        event_count: None,
        indexed: false,
        error: None,
    };

    match format {
        DatabaseFormat::DuckDb => {
            #[cfg(feature = "duckdb")]
            match Database::open_read_only(path) {
                Ok(db) => {
                    inspection.indexed = true;
                    if let Ok(info) = db.db_info(path) {
                        apply_db_info(&mut inspection, info);
                    }
                }
                Err(err) => {
                    inspection.status = format!("{} ({})", inspection.status, err);
                    inspection.error = Some(err.to_string());
                }
            }
            #[cfg(not(feature = "duckdb"))]
            {
                inspection.status = format!("{} (DuckDB feature disabled)", inspection.status);
                inspection.error = Some("DuckDB support is not enabled in this build".to_owned());
            }
        }
        DatabaseFormat::LegacySqlite => match LegacySqliteReader::open_read_only(path) {
            Ok(reader) => match reader.info() {
                Ok(info) => {
                    if let Some(title) = info.title.filter(|t| !t.trim().is_empty()) {
                        inspection.title = title;
                    }
                    inspection.description = info.description.unwrap_or_default();
                    inspection.game_count = Some(info.game_count);
                    inspection.player_count = Some(info.player_count);
                    inspection.event_count = Some(info.event_count);
                    inspection.status = "Legacy (conversion needed)".to_owned();
                }
                Err(err) => {
                    inspection.error = Some(err.to_string());
                }
            },
            Err(err) => {
                inspection.error = Some(err.to_string());
            }
        },
        DatabaseFormat::Unknown => {
            inspection.error = Some("Unknown database format".to_owned());
        }
    }

    inspection
}

#[cfg(feature = "duckdb")]
fn apply_db_info(inspection: &mut DatabaseInspection, info: DatabaseInfo) {
    if !info.title.trim().is_empty() {
        inspection.title = info.title;
    }
    inspection.description = info.description;
    inspection.game_count = Some(info.game_count.max(0) as u64);
    inspection.player_count = Some(info.player_count.max(0) as u64);
    inspection.event_count = Some(info.event_count.max(0) as u64);
}

// ---------------------------------------------------------------------------
// Real DB operations (synchronous; call off UI thread for large work)
// ---------------------------------------------------------------------------

#[cfg(feature = "duckdb")]
pub fn open_database(path: &Path) -> Result<Database, String> {
    Database::open_existing(path).map_err(|e| e.to_string())
}

#[cfg(feature = "duckdb")]
pub fn open_database_read_only(path: &Path) -> Result<Database, String> {
    Database::open_read_only(path).map_err(|e| e.to_string())
}

#[cfg(feature = "duckdb")]
pub fn create_database(path: &Path, title: &str, description: &str) -> Result<Database, String> {
    Database::create(path, title, description).map_err(|e| e.to_string())
}

pub fn delete_database_file(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Database not found: {}", path.display()));
    }
    std::fs::remove_file(path).map_err(|e| format!("Failed to delete {}: {e}", path.display()))?;
    // Also remove sidecar wal/shm if present.
    let wal = path.with_extension("duckdb.wal");
    if wal.exists() {
        let _ = std::fs::remove_file(wal);
    }
    let shm = path.with_extension("duckdb.wal.tmp");
    if shm.exists() {
        let _ = std::fs::remove_file(shm);
    }
    Ok(())
}

pub fn get_db_info(path: &Path) -> Result<DatabaseInfo, String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        db.db_info(path).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = path;
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn query_games(path: &Path, query: &GameQuery) -> Result<QueryResponse<Vec<NormalizedGame>>, String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        db.query_games(query).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, query);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn get_players(path: &Path, query: &PlayerQuery) -> Result<QueryResponse<Vec<Player>>, String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        db.query_players(query).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, query);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn get_tournaments(path: &Path, query: &TournamentQuery) -> Result<QueryResponse<Vec<Event>>, String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        db.query_tournaments(query).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, query);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn search_position(path: &Path, query: &GameQuery) -> Result<QueryResponse<Vec<NormalizedGame>>, String> {
    // Position search uses the same query_games path (it builds position filters).
    // Extension loading is best-effort; query_games still works for exact/partial fen.
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        db.query_games(query).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, query);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn get_game(path: &Path, id: i32) -> Result<Option<NormalizedGame>, String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        db.get_game(id).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, id);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn delete_game(path: &Path, id: i32) -> Result<bool, String> {
    #[cfg(feature = "duckdb")]
    {
        let mut db = Database::open_existing(path).map_err(|e| e.to_string())?;
        db.delete_game(id).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, id);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn delete_games(path: &Path, ids: &[i32]) -> Result<usize, String> {
    #[cfg(feature = "duckdb")]
    {
        let mut db = Database::open_existing(path).map_err(|e| e.to_string())?;
        db.delete_games(ids).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, ids);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn merge_players(path: &Path, player1: &str, player2: &str) -> Result<(), String> {
    #[cfg(feature = "duckdb")]
    {
        let mut db = Database::open_existing(path).map_err(|e| e.to_string())?;
        db.merge_players(player1, player2).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, player1, player2);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn remove_duplicate_games(path: &Path) -> Result<(), String> {
    #[cfg(feature = "duckdb")]
    {
        let mut db = Database::open_existing(path).map_err(|e| e.to_string())?;
        db.delete_duplicated_games().map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = path;
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn remove_empty_games(path: &Path) -> Result<u64, String> {
    #[cfg(feature = "duckdb")]
    {
        let mut db = Database::open_existing(path).map_err(|e| e.to_string())?;
        db.delete_empty_games().map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = path;
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn compact_database(path: &Path) -> Result<(), String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_existing(path).map_err(|e| e.to_string())?;
        db.checkpoint().map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = path;
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn export_pgn(path: &Path, dest: &Path) -> Result<usize, String> {
    #[cfg(feature = "duckdb")]
    {
        let db = Database::open_read_only(path).map_err(|e| e.to_string())?;
        // Export all games in pages.
        let mut page = 1i32;
        let mut count = 0usize;
        let mut out = String::new();
        loop {
            let query = GameQuery {
                options: Some(QueryOptions {
                    skip_count: true,
                    page: Some(page),
                    page_size: Some(200),
                    sort: GameSort::Id,
                    direction: SortDirection::Asc,
                }),
                ..GameQuery::default()
            };
            let resp = db.query_games(&query).map_err(|e| e.to_string())?;
            if resp.data.is_empty() {
                break;
            }
            for game in &resp.data {
                out.push_str(&normalized_game_to_pgn(game));
                out.push_str("\n\n");
                count += 1;
            }
            if (resp.data.len() as i32) < 200 {
                break;
            }
            page += 1;
        }
        if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(dest, out).map_err(|e| e.to_string())?;
        Ok(count)
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, dest);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn import_pgn(path: &Path, pgn_files: &[PathBuf]) -> Result<u64, String> {
    #[cfg(feature = "duckdb")]
    {
        let mut db = Database::open_existing(path).map_err(|e| e.to_string())?;
        let options = PgnImportOptions::default();
        let cancel = NoopCancel;
        let report = db
            .import_pgn_files(pgn_files, &options, &cancel, |_| {})
            .map_err(|e| e.to_string())?;
        if let Some(err) = report.error {
            return Err(err);
        }
        Ok(report.imported())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (path, pgn_files);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

#[cfg(feature = "duckdb")]
struct NoopCancel;
#[cfg(feature = "duckdb")]
impl db::import::Cancellation for NoopCancel {
    fn is_cancelled(&self) -> bool { false }
}

pub fn convert_legacy_database(source: &Path, dest: &Path, _title: &str) -> Result<u64, String> {
    #[cfg(feature = "duckdb")]
    {
        let cancel = NoopCancel;
        let report = db::migration::convert_legacy_database(source, dest, &cancel, |_| {})
            .map_err(|e| e.to_string())?;
        if let Some(err) = report.error {
            return Err(err);
        }
        Ok(report.imported())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (source, dest);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

pub fn create_db_from_pgn(dest: &Path, title: &str, pgn_files: &[PathBuf]) -> Result<u64, String> {
    #[cfg(feature = "duckdb")]
    {
        if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let options = PgnImportOptions::default();
        let cancel = NoopCancel;
        let report = db::pgn_import::import_pgn_to_file(pgn_files, dest, title, Some(""), &options, &cancel, |_| {})
            .map_err(|e| e.to_string())?;
        if let Some(err) = report.error {
            return Err(err);
        }
        Ok(report.imported())
    }
    #[cfg(not(feature = "duckdb"))]
    {
        let _ = (dest, title, pgn_files);
        Err("DuckDB support is not enabled in this build".to_owned())
    }
}

/// Summary of dataset analysis feasibility and time estimation for the UI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatasetFeasibilitySummary {
    pub feasible: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub cpu_cores: u32,
    pub usable_ram_mb: u64,
    pub cpu_utilization_pct: i64,
    pub ram_utilization_pct: i64,
    pub total_positions: u64,
    pub estimated_duration: String,
}

/// Computes resource feasibility and estimated duration for analyzing
/// `game_count` games using default single-worker settings.
pub fn dataset_feasibility_summary(
    game_count: usize,
    variant_filter: VariantFilter,
) -> DatasetFeasibilitySummary {
    let resources = SystemResources::detect();
    let config = DatasetAnalysisConfig {
        database_file: String::new(),
        engine_id: String::new(),
        cores_per_analysis: 1,
        ram_per_analysis_mb: 256,
        parallel_analyses: 1,
        go_mode: DatasetGoMode::Depth(12),
        skip_already_analyzed: true,
        annotate_variations: false,
    };
    let feasibility = check_feasibility(&config, &resources);
    let avg_plies = match variant_filter {
        VariantFilter::All | VariantFilter::Standard | VariantFilter::Variants => 80.0,
    };
    let estimate = estimate_dataset_analysis_time(
        game_count as f64,
        avg_plies,
        &config.go_mode,
        config.parallel_analyses as f64,
        config.cores_per_analysis as f64,
    );
    DatasetFeasibilitySummary {
        feasible: feasibility.ok,
        errors: feasibility.errors,
        warnings: feasibility.warnings,
        cpu_cores: resources.cpu_cores,
        usable_ram_mb: resources.usable_ram_mb,
        cpu_utilization_pct: feasibility.cpu_utilization_pct,
        ram_utilization_pct: feasibility.ram_utilization_pct,
        total_positions: estimate.total_positions,
        estimated_duration: format_duration(estimate.total_seconds),
    }
}

/// Build a `GameQuery` from the UI filter state fields.
pub fn build_game_query(
    page: i32,
    page_size: i32,
    sort: GameSort,
    direction: SortDirection,
    player1: Option<String>,
    player2: Option<String>,
    sides: Option<Sides>,
    outcome: Option<String>,
    event: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    range1: Option<(i32, i32)>,
    range2: Option<(i32, i32)>,
    position_fen: Option<String>,
) -> GameQuery {
    let position = position_fen.and_then(|fen| {
        let fen = fen.trim().to_owned();
        if fen.is_empty() {
            None
        } else {
            Some(PositionQueryJs {
                fen,
                type_: "exact".to_owned(),
            })
        }
    });
    GameQuery {
        options: Some(QueryOptions {
            skip_count: false,
            page: Some(page),
            page_size: Some(page_size),
            sort,
            direction,
        }),
        player1: player1.filter(|s| !s.trim().is_empty()),
        player2: player2.filter(|s| !s.trim().is_empty()),
        tournament: event.filter(|s| !s.trim().is_empty()),
        start_date: start_date.filter(|s| !s.trim().is_empty()),
        end_date: end_date.filter(|s| !s.trim().is_empty()),
        range1,
        range2,
        sides,
        outcome: outcome.filter(|s| !s.trim().is_empty()),
        position,
        wanted_result: None,
    }
}

pub fn build_player_query(page: i32, page_size: i32, name: Option<String>, sort: PlayerSort) -> PlayerQuery {
    PlayerQuery {
        options: QueryOptions {
            skip_count: false,
            page: Some(page),
            page_size: Some(page_size),
            sort,
            direction: SortDirection::Asc,
        },
        name: name.filter(|s| !s.trim().is_empty()),
        range: None,
    }
}

pub fn build_tournament_query(page: i32, page_size: i32, name: Option<String>) -> TournamentQuery {
    TournamentQuery {
        options: QueryOptions {
            skip_count: false,
            page: Some(page),
            page_size: Some(page_size),
            sort: TournamentSort::Name,
            direction: SortDirection::Asc,
        },
        name: name.filter(|s| !s.trim().is_empty()),
    }
}

#[cfg(feature = "duckdb")]
fn normalized_game_to_pgn(game: &NormalizedGame) -> String {
    let mut out = String::new();
    let date = game.date.clone().unwrap_or_else(|| "????.??.??".to_owned());
    let round = game.round.clone().unwrap_or_else(|| "-".to_owned());
    out.push_str(&format!("[Event \"{}\"]\n", escape_pgn(&game.event)));
    out.push_str(&format!("[Site \"{}\"]\n", escape_pgn(&game.site)));
    out.push_str(&format!("[Date \"{}\"]\n", escape_pgn(&date)));
    out.push_str(&format!("[Round \"{}\"]\n", escape_pgn(&round)));
    out.push_str(&format!("[White \"{}\"]\n", escape_pgn(&game.white)));
    out.push_str(&format!("[Black \"{}\"]\n", escape_pgn(&game.black)));
    out.push_str(&format!("[Result \"{}\"]\n", game.result));
    if let Some(elo) = game.white_elo {
        out.push_str(&format!("[WhiteElo \"{elo}\"]\n"));
    }
    if let Some(elo) = game.black_elo {
        out.push_str(&format!("[BlackElo \"{elo}\"]\n"));
    }
    if let Some(tc) = &game.time_control {
        out.push_str(&format!("[TimeControl \"{}\"]\n", escape_pgn(tc)));
    }
    if let Some(eco) = game.other.as_ref().and_then(|m| m.get("ECO")) {
        out.push_str(&format!("[ECO \"{}\"]\n", escape_pgn(eco)));
    }
    if let Some(other) = &game.other {
        for (k, v) in other {
            if k == "ECO" { continue; }
            out.push_str(&format!("[{} \"{}\"]\n", escape_pgn(k), escape_pgn(v)));
        }
    }
    out.push('\n');
    let moves = game.moves.trim();
    if moves.is_empty() {
        out.push_str(game.result.as_str());
    } else {
        out.push_str(moves);
        if !moves.ends_with(game.result.as_str()) {
            out.push(' ');
            out.push_str(game.result.as_str());
        }
    }
    out
}

#[cfg(feature = "duckdb")]
fn escape_pgn(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Minimal PGN game preview parser for the files screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PgnGamePreview {
    pub index: usize,
    pub white: String,
    pub black: String,
    pub result: String,
    pub event: String,
    pub date: String,
}

pub fn parse_pgn_previews(path: &Path, limit: usize) -> Vec<PgnGamePreview> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    parse_pgn_previews_str(&raw, limit)
}

pub fn parse_pgn_previews_str(raw: &str, limit: usize) -> Vec<PgnGamePreview> {
    let mut games = Vec::new();
    let mut current: Option<PgnGamePreview> = None;
    let mut idx = 0usize;
    for line in raw.lines() {
        let line = line.trim();
        if line.starts_with("[Event ") {
            if let Some(g) = current.take() {
                games.push(g);
                if games.len() >= limit { return games; }
            }
            let mut g = PgnGamePreview::default();
            g.index = idx;
            idx += 1;
            g.event = parse_tag_value(line).unwrap_or_default();
            current = Some(g);
        } else if let Some(g) = current.as_mut() {
            if line.starts_with("[White ") { g.white = parse_tag_value(line).unwrap_or_default(); }
            else if line.starts_with("[Black ") { g.black = parse_tag_value(line).unwrap_or_default(); }
            else if line.starts_with("[Result ") { g.result = parse_tag_value(line).unwrap_or_default(); }
            else if line.starts_with("[Date ") { g.date = parse_tag_value(line).unwrap_or_default(); }
        }
    }
    if let Some(g) = current {
        if games.len() < limit { games.push(g); }
    }
    if games.is_empty() && !raw.trim().is_empty() {
        games.push(PgnGamePreview { index: 0, white: "?".into(), black: "?".into(), result: "*".into(), event: "(PGN)".into(), date: "".into() });
    }
    games
}

fn parse_tag_value(line: &str) -> Option<String> {
    let start = line.find('"')?;
    let end = line.rfind('"')?;
    if end <= start { return None; }
    Some(line[start + 1..end].to_owned())
}
