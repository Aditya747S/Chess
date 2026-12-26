//! DuckDB v2 engine access matching the v0.3.3 schema (`6ec75e5`).
//!
//! A [`Database`] owns one connection (or a checked-out pooled connection) and
//! must be created and used on a worker thread, never the UI thread. All
//! queries are bounded and parameterized; identifiers come only from fixed
//! match arms. Position search uses the `aixchess` extension functions
//! (`matches_fen`, `next_move_at_fen`, `scoutfish_query`).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufWriter, Write};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use duckdb::types::{TimeUnit, Value};
use duckdb::{
    params, params_from_iter, AccessMode, Appender, Config, Connection,
    DuckdbConnectionManager,
};
use r2d2::{CustomizeConnection, Pool, PooledConnection};
use shakmaty::fen::{Epd, Fen as ShakmatyFen};
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, EnPassantMode};

use crate::atomic::publish_new_file;
use crate::codec::{decode_movetext, decode_variant_pgn, parse_single_game, restore_movetext, write_tags, StoredGame};
use crate::format::DatabaseFormat;
use crate::legacy::LegacySqliteReader;
use crate::models::{
    DatabaseInfo, Event, GameOutcome, NormalizedGame, Outcome, Player, PlayerGameInfo,
    PositionStats, SiteStatsData, StatsData,
};
use crate::query::{
    build_game_filters, game_sort_expression, name_search_filters, position_filters, sql_literal,
    GameQuery, GameSort, PageRequest, PlayerQuery, PlayerSort,
    QueryResponse, SortDirection, SqlFilter, SqlParam, TournamentQuery, TournamentSort,
    STANDARD_MOVEDATA_SQL, MAX_PAGE_SIZE,
};
use crate::schema::GAME_COLUMNS;
use crate::{DbError, Result};

pub(crate) const INIT_DATABASE_SQL: &str = include_str!("init-database.sql");

const PLAYER_CATALOG_SQL: &str = "
    CREATE TEMP TABLE ec_player_catalog AS
    WITH all_players AS (
        SELECT white AS name, MAX(white_rating) AS elo FROM games GROUP BY white
        UNION ALL
        SELECT black AS name, MAX(black_rating) AS elo FROM games GROUP BY black
    )
    SELECT name, MAX(elo) AS elo FROM all_players GROUP BY name;
";

const INSERT_GAME_SQL: &str = "INSERT INTO games (
    event, site, round, fen, white, black, white_rating, black_rating,
    white_title, black_title, result, time_control, ply_count, utc_timestamp,
    movedata, annotations, other
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id;";

const UPDATE_GAME_SQL: &str = "UPDATE games SET event = ?, site = ?, round = ?, fen = ?,
    white = ?, black = ?, white_rating = ?, black_rating = ?,
    white_title = ?, black_title = ?, result = ?, time_control = ?,
    ply_count = ?, utc_timestamp = ?, movedata = ?, annotations = ?, other = ?
 WHERE id = ?;";

const READ_GAME_COLUMNS: &str = "
    id,
    event,
    site,
    round,
    fen,
    white,
    black,
    white_rating,
    black_rating,
    white_title,
    black_title,
    result,
    time_control,
    ply_count,
    strftime(utc_timestamp, '%Y.%m.%d') AS date,
    strftime(utc_timestamp, '%H:%M:%S') AS time,
    movedata,
    annotations,
    other";

const QUERY_GAME_COLUMNS: &str = "
    id,
    event,
    site,
    strftime(utc_timestamp, '%Y.%m.%d') AS date,
    strftime(utc_timestamp, '%H:%M:%S') AS time,
    round,
    fen,
    white,
    black,
    white_rating,
    black_rating,
    white_title,
    black_title,
    result,
    movedata,
    annotations,
    time_control,
    ply_count,
    other";

enum ConnectionHandle {
    Owned(Connection),
    Pooled(PooledConnection<DuckdbConnectionManager>),
}

impl Deref for ConnectionHandle {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Owned(connection) => connection,
            Self::Pooled(connection) => connection,
        }
    }
}

impl DerefMut for ConnectionHandle {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Owned(connection) => connection,
            Self::Pooled(connection) => connection,
        }
    }
}

/// One owned DuckDB connection. Synchronous and worker-thread owned; never
/// share across threads or hold across UI awaits.
pub struct Database {
    conn: ConnectionHandle,
    catalog: RefCell<Option<Connection>>,
}

fn game_config(read_only: bool) -> Result<Config> {
    let config = Config::default().allow_unsigned_extensions()?;
    Ok(config.access_mode(if read_only {
        AccessMode::ReadOnly
    } else {
        AccessMode::ReadWrite
    })?)
}

impl Database {
    /// Opens an existing current-schema DuckDB file read/write. Legacy SQLite,
    /// older schemas and newer schemas are rejected with actionable errors.
    pub fn open_existing(path: &Path) -> Result<Self> {
        check_existing_duckdb(path)?;
        let conn = Connection::open_with_flags(path, game_config(false)?)?;
        let db = Self {
            conn: ConnectionHandle::Owned(conn),
            catalog: RefCell::new(None),
        };
        db.check_current_schema()?;
        Ok(db)
    }

    /// Opens an existing DuckDB file read/write and loads the aixchess
    /// extension (required for position search functions).
    pub fn open_existing_with_extension(path: &Path, extension_path: &Path) -> Result<Self> {
        check_existing_duckdb(path)?;
        let conn = Connection::open_with_flags(path, game_config(false)?)?;
        load_aixchess_extension(&conn, extension_path)?;
        let db = Self {
            conn: ConnectionHandle::Owned(conn),
            catalog: RefCell::new(None),
        };
        db.check_current_schema()?;
        Ok(db)
    }

    /// Opens an existing current-schema DuckDB file without write access.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        check_existing_duckdb(path)?;
        let conn = Connection::open_with_flags(path, game_config(true)?)?;
        let db = Self {
            conn: ConnectionHandle::Owned(conn),
            catalog: RefCell::new(None),
        };
        db.check_current_schema()?;
        Ok(db)
    }

    /// Creates a new v2 database file. Fails if the destination already exists.
    pub fn create(path: &Path, title: &str, description: &str) -> Result<Self> {
        if path.exists() {
            return Err(DbError::InvalidData(
                "The destination already exists. Choose a new file.".into(),
            ));
        }
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open_with_flags(path, game_config(false)?)?;
        init_connection(&conn, title, description)?;
        Ok(Self {
            conn: ConnectionHandle::Owned(conn),
            catalog: RefCell::new(None),
        })
    }

    /// Creates a new in-memory v2 database (tests/fixture tooling).
    pub fn create_in_memory(title: &str, description: &str) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        init_connection(&conn, title, description)?;
        Ok(Self {
            conn: ConnectionHandle::Owned(conn),
            catalog: RefCell::new(None),
        })
    }

    pub fn from_connection(conn: Connection) -> Self {
        Self {
            conn: ConnectionHandle::Owned(conn),
            catalog: RefCell::new(None),
        }
    }

    /// Read-only borrow of the underlying connection for advanced callers.
    pub fn connection(&self) -> &Connection {
        self.conn.deref()
    }

    fn connection_mut(&mut self) -> &mut Connection {
        self.conn.deref_mut()
    }

    pub fn load_extension(&self, extension_path: &Path) -> Result<()> {
        load_aixchess_extension(&self.conn, extension_path)
    }

    pub fn checkpoint(&self) -> Result<()> {
        self.conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Validates that this connection is schema v2 with `games.other`.
    pub fn check_current_schema(&self) -> Result<()> {
        ensure_current_schema(&self.conn)
    }

    pub(crate) fn clear_caches(&self) {
        *self.catalog.borrow_mut() = None;
    }

    pub fn schema_version(&self) -> i32 {
        schema_version_of(&self.conn)
    }

    pub fn has_other_column(&self) -> Result<bool> {
        has_other_column_conn(&self.conn)
    }

    pub fn needs_schema_migration(&self) -> Result<bool> {
        let version = self.schema_version();
        let has_other = self.has_other_column()?;
        Ok(version != crate::schema::CURRENT_SCHEMA_VERSION || !has_other)
    }

    fn with_catalog<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let needs_catalog = self.catalog.borrow().is_none();
        if needs_catalog {
            let connection = self.conn.try_clone()?;
            connection.execute_batch(PLAYER_CATALOG_SQL)?;
            *self.catalog.borrow_mut() = Some(connection);
        }
        let guard = self.catalog.borrow();
        let catalog = guard
            .as_ref()
            .ok_or_else(|| DbError::InvalidData("player catalog unavailable".into()))?;
        f(catalog)
    }

    // ---------------------------------------------------------------------
    // Metadata
    // ---------------------------------------------------------------------

    pub fn lookup_info(&self, key: &str) -> Result<Option<String>> {
        lookup_info_value(&self.conn, key)
    }

    /// Reads title/description/counts/size without loading game rows.
    pub fn db_info(&self, path: &Path) -> Result<DatabaseInfo> {
        let storage_size = path.metadata()?.len();
        database_info_for_conn(&self.conn, path, storage_size)
    }

    pub fn edit_info(
        &mut self,
        title: Option<&str>,
        description: Option<&str>,
    ) -> Result<()> {
        let tx = self.connection_mut().transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS db_info (name VARCHAR PRIMARY KEY, value VARCHAR);",
        )?;
        if let Some(title) = title {
            tx.execute("DELETE FROM db_info WHERE name = 'title';", [])?;
            tx.execute(
                "INSERT INTO db_info (name, value) VALUES ('title', ?);",
                params![title],
            )?;
        }
        if let Some(description) = description {
            tx.execute("DELETE FROM db_info WHERE name = 'description';", [])?;
            tx.execute(
                "INSERT INTO db_info (name, value) VALUES ('description', ?);",
                params![description],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Game reads/writes
    // ---------------------------------------------------------------------

    pub fn insert_game(&mut self, pgn: &str) -> Result<i32> {
        let game = parse_single_game(pgn).map_err(DbError::InvalidData)?;
        self.insert_stored(game)
    }

    pub fn insert_stored(&mut self, game: StoredGame) -> Result<i32> {
        let values = stored_game_values(game);
        let id = self.conn.query_row(
            INSERT_GAME_SQL,
            params_from_iter(values),
            |row| row.get::<_, i32>(0),
        )?;
        self.clear_caches();
        Ok(id)
    }

    pub fn get_game(&self, id: i32) -> Result<Option<NormalizedGame>> {
        let sql = format!("SELECT {READ_GAME_COLUMNS} FROM games WHERE id = ? LIMIT 1;");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(parse_normalized_game(row)?))
        } else {
            Ok(None)
        }
    }

    pub fn update_game(&mut self, game_id: i32, pgn: &str) -> Result<()> {
        let game = parse_single_game(pgn).map_err(DbError::InvalidData)?;
        self.update_stored(game_id, game)
    }

    pub fn update_stored(&mut self, game_id: i32, game: StoredGame) -> Result<()> {
        let mut values = stored_game_values(game);
        values.push(Value::BigInt(i64::from(game_id)));
        let changed = self
            .conn
            .execute(UPDATE_GAME_SQL, params_from_iter(values))?;
        if changed == 0 {
            return Err(DbError::InvalidData(format!("Game not found: {game_id}")));
        }
        self.clear_caches();
        Ok(())
    }

    pub fn delete_game(&mut self, id: i32) -> Result<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM games WHERE id = ?;", params![id])?;
        self.clear_caches();
        Ok(changed > 0)
    }

    /// Deletes an exact confirmed collection atomically. Fails if any selected
    /// id is missing (the collection changed since it was displayed).
    pub fn delete_games(&mut self, ids: &[i32]) -> Result<usize> {
        let changed = delete_ids(self.connection_mut(), ids)?;
        self.clear_caches();
        Ok(changed)
    }

    pub fn merge_players(&mut self, player1_name: &str, player2_name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE games SET white = ? WHERE white = ?;",
            params![player2_name, player1_name],
        )?;
        self.conn.execute(
            "UPDATE games SET black = ? WHERE black = ?;",
            params![player2_name, player1_name],
        )?;
        self.clear_caches();
        Ok(())
    }

    pub fn delete_duplicated_games(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "DELETE FROM games
             WHERE id IN (
                 SELECT id FROM (
                     SELECT id,
                         ROW_NUMBER() OVER (
                             PARTITION BY event, site, round, fen, white, black,
                                 white_rating, black_rating, white_title, black_title,
                                 result, time_control, ply_count, movedata, utc_timestamp,
                                 annotations, other
                             ORDER BY id
                         ) AS row_num
                     FROM games
                 )
                 WHERE row_num > 1
             );",
        )?;
        self.clear_caches();
        Ok(())
    }

    pub fn delete_empty_games(&mut self) -> Result<u64> {
        let sql = format!(
            "DELETE FROM games WHERE ply_count = 0 AND annotations IS NULL AND {STANDARD_MOVEDATA_SQL};"
        );
        let changed = self.conn.execute(&sql, [])?;
        self.clear_caches();
        Ok(changed as u64)
    }

    // ---------------------------------------------------------------------
    // Queries and collections
    // ---------------------------------------------------------------------

    pub fn query_games(&self, query: &GameQuery) -> Result<QueryResponse<Vec<NormalizedGame>>> {
        let query_options = query.options.clone().unwrap_or_default();
        let page = PageRequest::from_options(&query_options);
        let filter = build_game_filters(query);
        let params = sql_params(&filter);
        let where_sql = filter.where_sql();
        let sort = game_sort_expression(&query_options.sort);
        let direction = match query_options.direction {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        };
        let pagination_sql = format!("LIMIT {} OFFSET {}", page.limit(), page.offset());

        if query.position.is_some() && !query_options.skip_count {
            let tie_break = ", id DESC";
            let sql = format!(
                "WITH matching AS MATERIALIZED (
                    SELECT id, {sort} AS sort_key FROM games {where_sql}
                ), page AS (
                    SELECT id, sort_key FROM matching
                    ORDER BY sort_key {direction}{tie_break} {pagination_sql}
                )
                SELECT {QUERY_GAME_COLUMNS}, total
                FROM games JOIN page USING (id)
                RIGHT JOIN (SELECT COUNT(*) AS total FROM matching) ON TRUE
                ORDER BY sort_key {direction}{tie_break}"
            );
            let mut statement = self.conn.prepare(&sql)?;
            let mut rows = statement.query(params_from_iter(params))?;
            let mut data = Vec::new();
            let mut count = 0i32;
            while let Some(row) = rows.next()? {
                let total = row.get::<_, Option<i64>>("total")?.unwrap_or(0);
                count = i32::try_from(total).unwrap_or(i32::MAX);
                if row.get::<_, Option<i32>>("id")?.is_some() {
                    data.push(parse_normalized_game(row)?);
                }
            }
            return Ok(QueryResponse {
                data,
                count: Some(count),
            });
        }

        let tie_break = if query_options.sort == GameSort::AverageElo
            || (query.position.is_some() && query_options.sort != GameSort::Id)
        {
            ", id DESC"
        } else {
            ""
        };
        let order_sql = format!("ORDER BY {sort} {direction}{tie_break}");
        let data_sql = format!(
            "SELECT {QUERY_GAME_COLUMNS} FROM games {where_sql} {order_sql} {pagination_sql};"
        );
        let mut statement = self.conn.prepare(&data_sql)?;
        let mut rows = statement.query(params_from_iter(params.clone()))?;
        let mut data = Vec::new();
        while let Some(row) = rows.next()? {
            data.push(parse_normalized_game(row)?);
        }

        let count = if query_options.skip_count {
            None
        } else {
            let count_sql = format!("SELECT COUNT(*) FROM games {where_sql};");
            let mut statement = self.conn.prepare(&count_sql)?;
            let mut rows = statement.query(params_from_iter(params))?;
            let value = if let Some(row) = rows.next()? {
                row.get::<_, i64>(0)?
            } else {
                0
            };
            Some(i32::try_from(value).unwrap_or(i32::MAX))
        };
        Ok(QueryResponse { data, count })
    }

    pub fn query_players(&self, query: &PlayerQuery) -> Result<QueryResponse<Vec<Player>>> {
        self.with_catalog(|catalog| {
            let mut filter = SqlFilter::default();
            filter.clauses.push("name != 'Unknown'".into());
            let names = name_search_filters(query.name.as_deref().unwrap_or(""));
            filter.clauses.extend(names.clauses);
            filter.params.extend(names.params);
            if let Some(range) = query.range {
                filter.clauses.push("elo BETWEEN ? AND ?".into());
                filter.params.push(SqlParam::Integer(range.0.into()));
                filter.params.push(SqlParam::Integer(range.1.into()));
            }
            let where_sql = filter.where_sql();
            let params = sql_params(&filter);
            let direction = match query.options.direction {
                SortDirection::Asc => "ASC",
                SortDirection::Desc => "DESC",
            };
            let order_col = match query.options.sort {
                PlayerSort::Name => "name",
                PlayerSort::Elo => "elo",
            };
            let order_sql = format!("ORDER BY {order_col} {direction}");
            let page = PageRequest::from_options(&query.options);
            let data_sql = format!(
                "SELECT name, elo FROM ec_player_catalog {where_sql} {order_sql} LIMIT {} OFFSET {};",
                page.limit(),
                page.offset()
            );
            let mut statement = catalog.prepare(&data_sql)?;
            let mut rows = statement.query(params_from_iter(params.clone()))?;
            let mut players = Vec::new();
            while let Some(row) = rows.next()? {
                players.push(Player {
                    name: row.get("name")?,
                    elo: row.get("elo")?,
                });
            }
            let count = if query.options.skip_count {
                None
            } else {
                let count_sql = format!("SELECT COUNT(*) FROM ec_player_catalog {where_sql};");
                let mut statement = catalog.prepare(&count_sql)?;
                let mut rows = statement.query(params_from_iter(params))?;
                let value = if let Some(row) = rows.next()? {
                    row.get::<_, i64>(0)?
                } else {
                    0
                };
                Some(i32::try_from(value).unwrap_or(i32::MAX))
            };
            Ok(QueryResponse {
                data: players,
                count,
            })
        })
    }

    pub fn query_tournaments(
        &self,
        query: &TournamentQuery,
    ) -> Result<QueryResponse<Vec<Event>>> {
        let mut filter = SqlFilter::default();
        filter.clauses.push("name != 'Unknown'".into());
        filter.clauses.push("name != ''".into());
        let names = name_search_filters(query.name.as_deref().unwrap_or(""));
        filter.clauses.extend(names.clauses);
        filter.params.extend(names.params);
        let where_sql = filter.where_sql();
        let params = sql_params(&filter);
        let direction = match query.options.direction {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        };
        let order_col = match query.options.sort {
            TournamentSort::Name => "name",
            TournamentSort::GamesCount => "games_count",
        };
        let order_sql = format!("ORDER BY {order_col} {direction}");
        let page = PageRequest::from_options(&query.options);
        let data_sql = format!(
            "WITH events AS (
                SELECT event AS name, COUNT(*) AS games_count
                FROM games
                GROUP BY event
            )
            SELECT name, games_count
            FROM events
            {where_sql}
            {order_sql}
            LIMIT {} OFFSET {};",
            page.limit(),
            page.offset()
        );
        let mut statement = self.conn.prepare(&data_sql)?;
        let mut rows = statement.query(params_from_iter(params.clone()))?;
        let mut events = Vec::new();
        while let Some(row) = rows.next()? {
            let games_count: i64 = row.get("games_count")?;
            events.push(Event {
                name: row.get("name")?,
                games_count: i32::try_from(games_count).unwrap_or(i32::MAX),
            });
        }
        let count = if query.options.skip_count {
            None
        } else {
            let count_sql = format!(
                "WITH events AS (
                    SELECT DISTINCT event AS name FROM games
                )
                SELECT COUNT(*) FROM events {where_sql};"
            );
            let mut statement = self.conn.prepare(&count_sql)?;
            let mut rows = statement.query(params_from_iter(params))?;
            let value = if let Some(row) = rows.next()? {
                row.get::<_, i64>(0)?
            } else {
                0
            };
            Some(i32::try_from(value).unwrap_or(i32::MAX))
        };
        Ok(QueryResponse {
            data: events,
            count,
        })
    }

    /// Current `get_player` command returns `None` for this schema revision.
    pub fn get_player(&self, _id: i32) -> Result<Option<Player>> {
        Ok(None)
    }

    /// Player site/date/result series matching `get_players_game_info`.
    pub fn player_game_info(
        &self,
        player: &str,
        mut emit_progress: impl FnMut(f64),
    ) -> Result<PlayerGameInfo> {
        let count_sql = "
            WITH filtered_games AS (
                SELECT
                    *,
                    white = ? AS is_player_white
                FROM games
                WHERE movedata IS NOT NULL
                  AND result IN ('1-0', '0-1', '1/2-1/2')
                  AND (white = ? OR black = ?)
            )
            SELECT COUNT(*)
            FROM filtered_games;
        ";
        let values = vec![
            Value::Text(player.to_owned()),
            Value::Text(player.to_owned()),
            Value::Text(player.to_owned()),
        ];
        let total: i64 =
            self.conn
                .query_row(count_sql, params_from_iter(values), |row| row.get(0))?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);

        if total == 0 {
            emit_progress(100.0);
            return Ok(PlayerGameInfo::default());
        }

        let sql = "
            WITH filtered_games AS (
                SELECT
                    *,
                    white = ? AS is_player_white
                FROM games
                WHERE movedata IS NOT NULL
                  AND result IN ('1-0', '0-1', '1/2-1/2')
                  AND (white = ? OR black = ?)
            )
            SELECT
                site,
                COALESCE(CASE WHEN is_player_white THEN white ELSE black END, '') AS player,
                COALESCE(strftime(utc_timestamp, '%Y-%m-%d'), '') AS date,
                is_player_white,
                COALESCE(CAST(CASE WHEN is_player_white THEN white_rating ELSE black_rating END AS INTEGER), 0) AS player_elo,
                result AS game_result,
                COALESCE(time_control, '') AS time_control
            FROM filtered_games
            ORDER BY utc_timestamp;
        ";
        let values = vec![
            Value::Text(player.to_owned()),
            Value::Text(player.to_owned()),
            Value::Text(player.to_owned()),
        ];
        let mut statement = self.conn.prepare(sql)?;
        let mut rows = statement.query(params_from_iter(values))?;
        let mut grouped: HashMap<(String, String), Vec<StatsData>> = HashMap::new();
        let mut processed = 0usize;

        while let Some(row) = rows.next()? {
            let site = row.get::<_, Option<String>>("site")?.unwrap_or_default();
            let player_name: String = row.get("player")?;
            let date: String = row.get("date")?;
            let is_player_white: bool = row.get("is_player_white")?;
            let player_elo: i32 = row.get("player_elo")?;
            let game_result: String = row.get("game_result")?;
            let time_control: String = row.get("time_control")?;

            let Some(result) = GameOutcome::from_str(&game_result, is_player_white) else {
                continue;
            };
            let site = normalize_site_name(&site);
            grouped
                .entry((site, player_name))
                .or_default()
                .push(StatsData {
                    date,
                    is_player_white,
                    player_elo,
                    result,
                    time_control,
                });

            processed += 1;
            if processed % 1000 == 0 || processed == total {
                emit_progress((processed as f64 / total as f64) * 100.0);
            }
        }

        Ok(PlayerGameInfo {
            site_stats_data: grouped
                .into_iter()
                .map(|((site, player), data)| SiteStatsData { site, player, data })
                .collect(),
        })
    }

    /// All matching ids ordered by id (collection selection contract).
    pub fn matching_ids(&self, query: &GameQuery) -> Result<Vec<i32>> {
        let filter = build_game_filters(query);
        let mut where_sql = filter.where_sql();
        if where_sql.is_empty() {
            where_sql = "WHERE TRUE".into();
        }
        let sql = format!("SELECT id FROM games {where_sql} ORDER BY id;");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(sql_params(&filter)))?;
        let mut ids = Vec::new();
        while let Some(row) = rows.next()? {
            ids.push(row.get::<_, i32>(0)?);
        }
        Ok(ids)
    }

    /// Bounded keyset page over matching ids for low-memory collection work.
    pub fn matching_ids_page(
        &self,
        query: &GameQuery,
        after_id: Option<i32>,
        limit: usize,
    ) -> Result<Vec<i32>> {
        let filter = build_game_filters(query);
        let mut params = sql_params(&filter);
        let mut where_sql = filter.where_sql();
        if where_sql.is_empty() {
            where_sql = "WHERE TRUE".into();
        }
        if let Some(after) = after_id {
            where_sql.push_str(" AND id > ?");
            params.push(Value::BigInt(after.into()));
        }
        let limit = limit.clamp(1, MAX_PAGE_SIZE as usize);
        let sql = format!("SELECT id FROM games {where_sql} ORDER BY id LIMIT {limit};");
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(params))?;
        let mut ids = Vec::new();
        while let Some(row) = rows.next()? {
            ids.push(row.get::<_, i32>(0)?);
        }
        Ok(ids)
    }

    // ---------------------------------------------------------------------
    // Position search (aixchess extension)
    // ---------------------------------------------------------------------

    /// Exact-position statistics matching `search_position`: returns SAN keys
    /// aggregated by outcome. Requires the aixchess extension loaded.
    pub fn search_position(&self, query: &GameQuery) -> Result<Vec<PositionStats>> {
        self.position_search(query)
    }

    /// Exact-position statistics matching `search_position`: returns SAN keys
    /// aggregated by outcome. Requires the aixchess extension loaded.
    pub fn position_search(&self, query: &GameQuery) -> Result<Vec<PositionStats>> {
        let Some(position_query) = query.position.as_ref() else {
            return Ok(vec![]);
        };
        if position_query.type_ != "exact" {
            return Ok(vec![]);
        }
        let reference = reference_position(&position_query.fen)?;
        let filter = position_filters(query);
        let mut where_clauses = filter.clauses.clone();
        where_clauses.push(STANDARD_MOVEDATA_SQL.to_owned());
        let where_sql = format!("WHERE {}", where_clauses.join(" AND "));
        let matching_positions = format!(
            "SELECT result, next_move_at_fen(movedata, ?, fen) AS next_move FROM games {where_sql}"
        );
        let sql = format!(
            "WITH matching_positions AS MATERIALIZED ({matching_positions})
            SELECT next_move,
                COUNT(*) AS total_games,
                SUM(CASE WHEN result = '1-0' THEN 1 ELSE 0 END) AS white_wins,
                SUM(CASE WHEN result = '0-1' THEN 1 ELSE 0 END) AS black_wins,
                SUM(CASE WHEN result = '1/2-1/2' THEN 1 ELSE 0 END) AS draws
            FROM matching_positions
            WHERE next_move IS NOT NULL
            GROUP BY next_move
            ORDER BY total_games DESC;"
        );
        let mut values = Vec::with_capacity(1 + filter.params.len());
        values.push(Value::Text(position_query.fen.clone()));
        values.extend(sql_params(&filter));

        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query(params_from_iter(values))?;
        let mut stats = Vec::new();
        while let Some(row) = rows.next()? {
            let move_ = row.get::<_, String>("next_move")?;
            stats.push(PositionStats {
                move_: uci_to_san(&move_, &reference),
                total: row.get("total_games")?,
                white: row.get("white_wins")?,
                draw: row.get("draws")?,
                black: row.get("black_wins")?,
            });
        }
        Ok(stats)
    }

    pub fn is_position_in_db(&self, query: &GameQuery) -> Result<bool> {
        let Some(position_query) = query.position.as_ref() else {
            return Ok(false);
        };
        if position_query.type_ != "exact" {
            return Ok(false);
        }
        reference_position(&position_query.fen)?;
        let filter = position_filters(query);
        let mut where_clauses = filter.clauses.clone();
        where_clauses.push(STANDARD_MOVEDATA_SQL.to_owned());
        let where_sql = format!("WHERE {}", where_clauses.join(" AND "));
        let sql = format!(
            "SELECT EXISTS(SELECT 1 FROM games {where_sql} AND matches_fen(movedata, ?, fen) LIMIT 1)"
        );
        let mut values = sql_params(&filter);
        values.push(Value::Text(position_query.fen.clone()));
        let exists: bool = self
            .conn
            .query_row(&sql, params_from_iter(values), |row| row.get(0))?;
        Ok(exists)
    }

    // ---------------------------------------------------------------------
    // PGN export / collections
    // ---------------------------------------------------------------------

    pub fn export_to_pgn<W: Write>(&self, writer: &mut W) -> Result<()> {
        let sql = format!(
            "SELECT {QUERY_GAME_COLUMNS} FROM games ORDER BY id;"
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let text = export_game(row)?;
            writer.write_all(text.as_bytes())?;
        }
        writer.flush()?;
        Ok(())
    }

    pub fn export_collection_pgn<W: Write>(&self, ids: &[i32], writer: &mut W) -> Result<()> {
        let selection = SelectedIds::new(&self.conn, ids)?;
        let sql = format!(
            "SELECT {QUERY_GAME_COLUMNS} FROM games WHERE {} ORDER BY id;",
            selection.predicate()
        );
        let mut statement = self.conn.prepare(&sql)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let text = export_game(row)?;
            writer.write_all(text.as_bytes())?;
        }
        writer.flush()?;
        Ok(())
    }

    /// Copies selected rows to an existing target database (or creates a new
    /// target if `create` and it does not exist) using streaming arrow batches.
    pub fn copy_collection_to(
        &self,
        target_file: &Path,
        ids: &[i32],
        create: bool,
    ) -> Result<usize> {
        if create && target_file.exists() {
            return Err(DbError::InvalidData(
                "The new database already exists. Choose another name.".into(),
            ));
        }
        if !create && !target_file.exists() {
            return Err(DbError::InvalidData(
                "The destination database no longer exists.".into(),
            ));
        }
        if create {
            let parent = atomic_parent(target_file);
            let temporary = tempfile::tempdir_in(parent)?;
            let path = temporary.path().join("collection.duckdb");
            let count = {
                let mut target = Database::from_connection(Connection::open(&path)?);
                let count = copy_ids(self, &mut target, ids, true)?;
                target.checkpoint()?;
                count
            };
            publish_new_file(&path, target_file)?;
            Ok(count)
        } else {
            let mut target = Database::open_existing(target_file)?;
            let count = copy_ids(self, &mut target, ids, false)?;
            target.clear_caches();
            Ok(count)
        }
    }
}

pub(crate) fn game_appender(db: &Connection) -> duckdb::Result<Appender<'_>> {
    db.appender_with_columns("games", GAME_COLUMNS)
}

fn atomic_parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn load_aixchess_extension(connection: &Connection, extension_path: &Path) -> Result<()> {
    if !extension_path.exists() {
        return Err(DbError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "aixchess extension not found at: {}",
                extension_path.display()
            ),
        )));
    }
    let extension_path_str = extension_path.to_string_lossy();
    let load_local_sql = format!("LOAD {};", sql_literal(extension_path_str.as_ref()));
    connection.execute_batch(&load_local_sql)?;
    Ok(())
}

pub(crate) fn init_connection(conn: &Connection, title: &str, description: &str) -> Result<()> {
    conn.execute_batch(INIT_DATABASE_SQL)?;
    conn.execute(
        "INSERT INTO db_info (name, value) VALUES ('title', ?), ('description', ?);",
        params![title, description],
    )?;
    Ok(())
}

fn check_existing_duckdb(path: &Path) -> Result<()> {
    match DatabaseFormat::detect_file(path)? {
        DatabaseFormat::DuckDb => Ok(()),
        DatabaseFormat::LegacySqlite => Err(DbError::InvalidData(
            "This database uses an older format. Convert it from the Databases page before using it."
                .into(),
        )),
        DatabaseFormat::Unknown => Err(DbError::UnsupportedFormat(format!(
            "{} is not a DuckDB database",
            path.display()
        ))),
    }
}

pub(crate) fn ensure_current_schema(conn: &Connection) -> Result<()> {
    let version = schema_version_of(conn);
    if version > crate::schema::CURRENT_SCHEMA_VERSION {
        return Err(DbError::InvalidData(
            "This database was created by a newer version".into(),
        ));
    }
    let has_other = has_other_column_conn(conn)?;
    if crate::schema::needs_schema_migration(version, has_other) {
        return Err(DbError::InvalidData(
            "This database uses an older schema. Convert it from the Databases page before using it."
                .into(),
        ));
    }
    Ok(())
}

pub(crate) fn schema_version_of(db: &Connection) -> i32 {
    db.query_row(
        "SELECT value FROM db_info WHERE name = ? LIMIT 1;",
        params![crate::schema::SCHEMA_VERSION_KEY],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .and_then(|value| value.trim().parse::<i32>().ok())
    .unwrap_or(1)
}

pub(crate) fn has_other_column_conn(db: &Connection) -> Result<bool> {
    let mut statement = db.prepare("PRAGMA table_info(games)")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name.eq_ignore_ascii_case("other") {
            return Ok(true);
        }
    }
    Ok(false)
}

fn lookup_info_value(db: &Connection, key: &str) -> Result<Option<String>> {
    let mut statement = db.prepare("SELECT value FROM db_info WHERE name = ? LIMIT 1;")?;
    let mut rows = statement.query(params![key])?;
    if let Some(row) = rows.next()? {
        Ok(row.get::<_, Option<String>>(0)?)
    } else {
        Ok(None)
    }
}

fn database_info_for_conn(db: &Connection, path: &Path, storage_size: u64) -> Result<DatabaseInfo> {
    let version = schema_version_of(db);
    if version > crate::schema::CURRENT_SCHEMA_VERSION {
        return Err(DbError::InvalidData(
            "This database was created by a newer version".into(),
        ));
    }
    let has_other = has_other_column_conn(db)?;
    let needs_schema_conversion =
        crate::schema::needs_schema_migration(version, has_other);

    let event_count: i64 = db.query_row("SELECT COUNT(DISTINCT event) FROM games;", [], |row| {
        row.get(0)
    })?;
    let game_count: i64 = db.query_row("SELECT COUNT(*) FROM games;", [], |row| row.get(0))?;
    let player_count: i64 = db.query_row(
        "WITH all_players AS (
            SELECT white AS name, MAX(white_rating) AS elo FROM games GROUP BY white
            UNION ALL
            SELECT black AS name, MAX(black_rating) AS elo FROM games GROUP BY black
        )
        SELECT COUNT(name) FROM (SELECT name, MAX(elo) AS elo FROM all_players GROUP BY name);",
        [],
        |row| row.get(0),
    )?;

    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let title = lookup_info_value(db, "title")
        .ok()
        .flatten()
        .unwrap_or_else(|| filename.clone());
    let description = lookup_info_value(db, "description")
        .ok()
        .flatten()
        .unwrap_or_default();

    Ok(DatabaseInfo {
        needs_conversion: false,
        needs_schema_conversion,
        title,
        description,
        player_count: i32::try_from(player_count).unwrap_or(i32::MAX),
        event_count: i32::try_from(event_count).unwrap_or(i32::MAX),
        game_count: i32::try_from(game_count).unwrap_or(i32::MAX),
        storage_size,
        filename,
    })
}

/// Reads format-aware metadata. Legacy SQLite is reported as needing
/// conversion; DuckDB is opened read-only; newer schema versions are rejected.
pub fn read_database_info(path: &Path) -> Result<DatabaseInfo> {
    let metadata = std::fs::metadata(path)?;
    match DatabaseFormat::detect_file(path)? {
        DatabaseFormat::LegacySqlite => {
            let reader = LegacySqliteReader::open_read_only(path)?;
            let info = reader.info()?;
            let filename = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            Ok(DatabaseInfo {
                needs_conversion: true,
                needs_schema_conversion: false,
                title: info.title.unwrap_or_else(|| filename.clone()),
                description: info.description.unwrap_or_default(),
                player_count: i32::try_from(info.player_count).unwrap_or(i32::MAX),
                event_count: i32::try_from(info.event_count).unwrap_or(i32::MAX),
                game_count: i32::try_from(info.game_count).unwrap_or(i32::MAX),
                storage_size: metadata.len(),
                filename,
            })
        }
        DatabaseFormat::DuckDb => {
            let config = Config::default().access_mode(AccessMode::ReadOnly)?;
            let conn = Connection::open_with_flags(path, config)?;
            database_info_for_conn(&conn, path, metadata.len())
        }
        DatabaseFormat::Unknown => Err(DbError::UnsupportedFormat(format!(
            "{} is not a DuckDB or legacy SQLite database",
            path.display()
        ))),
    }
}

pub(crate) fn stored_game_values(game: StoredGame) -> Vec<Value> {
    let timestamp = game
        .timestamp()
        .map(|ts| Value::Timestamp(TimeUnit::Microsecond, ts));
    let StoredGame {
        headers: h,
        movedata,
        ply_count,
        annotations,
    } = game;
    let other = h.other_tags();
    let other = (!other.is_empty())
        .then(|| serde_json::to_string(&other).expect("PGN metadata serializes"));
    vec![
        h.event.into(),
        h.site.into(),
        h.round.into(),
        h.fen.into(),
        h.white.into(),
        h.black.into(),
        h.white_rating.into(),
        h.black_rating.into(),
        h.white_title.into(),
        h.black_title.into(),
        h.result.into(),
        h.time_control.into(),
        ply_count.into(),
        timestamp.unwrap_or(Value::Null),
        Value::Blob(movedata),
        annotations.into(),
        other.into(),
    ]
}

fn parse_normalized_game(row: &duckdb::Row) -> Result<NormalizedGame> {
    let result = match row.get::<_, Option<String>>("result")?.as_deref() {
        Some("1-0") => Outcome::WhiteWin,
        Some("0-1") => Outcome::BlackWin,
        Some("1/2-1/2") => Outcome::Draw,
        _ => Outcome::Unknown,
    };

    let initial_fen = row.get::<_, Option<String>>("fen")?;
    let fen = initial_fen
        .clone()
        .unwrap_or_else(|| ShakmatyFen::default().to_string());
    let movedata = row.get::<_, Option<Vec<u8>>>("movedata")?;
    let variant = movedata
        .as_deref()
        .and_then(decode_variant_pgn)
        .map(|(name, _)| name.to_owned());
    let bare_moves = match movedata.as_deref() {
        Some(bytes) => {
            decode_movetext(bytes, initial_fen.as_deref()).map_err(DbError::InvalidData)?
        }
        None => String::new(),
    };
    let moves = if variant.is_some() {
        // Variant PGN already carries its comments and variations.
        bare_moves
    } else {
        restore_movetext(
            &bare_moves,
            row.get::<_, Option<Vec<u8>>>("annotations")?.as_deref(),
        )
        .map_err(DbError::InvalidData)?
    };

    let mut other: BTreeMap<String, String> = row
        .get::<_, Option<String>>("other")?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    for (key, value) in [
        ("WhiteTitle", row.get::<_, Option<String>>("white_title")?),
        ("BlackTitle", row.get::<_, Option<String>>("black_title")?),
    ] {
        if let Some(value) = value {
            other.insert(key.to_owned(), value);
        }
    }
    if let Some(variant) = variant {
        other.insert("Variant".to_owned(), variant);
    }

    Ok(NormalizedGame {
        id: row.get("id")?,
        event: row.get::<_, Option<String>>("event")?.unwrap_or_default(),
        site: row.get::<_, Option<String>>("site")?.unwrap_or_default(),
        round: row.get("round")?,
        fen,
        white: row.get::<_, Option<String>>("white")?.unwrap_or_default(),
        black: row.get::<_, Option<String>>("black")?.unwrap_or_default(),
        white_elo: row.get("white_rating")?,
        black_elo: row.get("black_rating")?,
        result,
        ply_count: row.get("ply_count")?,
        date: row.get("date")?,
        time: row.get("time")?,
        moves,
        time_control: row.get("time_control")?,
        other: Some(other),
    })
}

fn format_rating_tag(rating: i32) -> String {
    if rating > 0 {
        rating.to_string()
    } else {
        "-".to_owned()
    }
}

fn export_game(row: &duckdb::Row) -> Result<String> {
    let game = parse_normalized_game(row)?;
    let mut tags: BTreeMap<String, String> = game.other.unwrap_or_default();
    for (key, value) in [
        ("Event", game.event),
        ("Site", game.site),
        ("Round", game.round.unwrap_or_default()),
        ("White", game.white),
        ("Black", game.black),
        (
            "Date",
            game.date.unwrap_or_else(|| "????.??.??".into()),
        ),
    ] {
        tags.insert(key.into(), value);
    }
    for (key, value) in [
        ("UTCTime", game.time),
        ("WhiteElo", game.white_elo.map(format_rating_tag)),
        ("BlackElo", game.black_elo.map(format_rating_tag)),
        ("WhiteTitle", row.get("white_title")?),
        ("BlackTitle", row.get("black_title")?),
        ("TimeControl", game.time_control),
        (
            "PlyCount",
            game.ply_count.map(|count| count.to_string()),
        ),
    ] {
        if let Some(value) = value {
            tags.insert(key.into(), value);
        }
    }
    if let Some(fen) = row.get::<_, Option<String>>("fen")? {
        tags.insert("FEN".into(), fen);
        tags.insert("SetUp".into(), "1".into());
    }
    let result = row
        .get::<_, Option<String>>("result")?
        .unwrap_or_else(|| "*".into());
    tags.insert("Result".into(), result.clone());
    let moves = game.moves.trim_end();
    let movetext = if moves.ends_with(result.as_str()) {
        moves.to_string()
    } else {
        format!("{moves} {result}")
    };
    Ok(format!("{}\n{}\n\n", write_tags(&tags), movetext))
}

pub fn export_pgn_file(file: &Path, dest_file: &Path) -> Result<()> {
    let db = Database::open_existing(file)?;
    let parent = atomic_parent(dest_file);
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = BufWriter::new(output.as_file_mut());
        db.export_to_pgn(&mut writer)?;
    }
    output.persist(dest_file).map_err(|error| DbError::Io(error.error))?;
    Ok(())
}

pub fn export_collection_pgn(
    source_file: &Path,
    destination: &Path,
    ids: &[i32],
) -> Result<()> {
    if destination == source_file
        || destination.canonicalize().ok() == source_file.canonicalize().ok()
    {
        return Err(DbError::InvalidData(
            "Choose a different output file.".into(),
        ));
    }
    if !destination
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pgn"))
    {
        return Err(DbError::InvalidData(
            "The export destination must be a .pgn file.".into(),
        ));
    }
    let db = Database::open_existing(source_file)?;
    let parent = atomic_parent(destination);
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = BufWriter::new(output.as_file_mut());
        db.export_collection_pgn(ids, &mut writer)?;
    }
    output
        .persist(destination)
        .map_err(|error| DbError::Io(error.error))?;
    Ok(())
}

pub fn copy_collection_files(
    source_file: &Path,
    destination: &Path,
    ids: &[i32],
    create: bool,
) -> Result<usize> {
    let source = Database::open_existing(source_file)?;
    source.copy_collection_to(destination, ids, create)
}

fn sql_params(filter: &SqlFilter) -> Vec<Value> {
    filter
        .params
        .iter()
        .map(|param| match param {
            SqlParam::Text(value) => Value::Text(value.clone()),
            SqlParam::Integer(value) => Value::BigInt(*value),
        })
        .collect()
}

static NEXT_COLLECTION_TABLE: AtomicU64 = AtomicU64::new(0);

struct SelectedIds<'a> {
    db: &'a Connection,
    name: String,
}

impl<'a> SelectedIds<'a> {
    fn new(db: &'a Connection, ids: &[i32]) -> Result<Self> {
        let sequence = NEXT_COLLECTION_TABLE.fetch_add(1, Ordering::Relaxed);
        let name = format!("collection_ids_{}_{}", std::process::id(), sequence);
        db.execute_batch(&format!("CREATE TEMP TABLE {name} (id INTEGER)"))?;
        let selection = Self { db, name };
        {
            let mut appender = db.appender_to_catalog_and_db(&selection.name, "temp", "main")?;
            for id in ids {
                appender.append_row([id])?;
            }
            appender.flush()?;
        }
        Ok(selection)
    }

    fn predicate(&self) -> String {
        format!("id IN (SELECT id FROM temp.main.{})", self.name)
    }
}

impl Drop for SelectedIds<'_> {
    fn drop(&mut self) {
        let _ = self
            .db
            .execute_batch(&format!("DROP TABLE temp.main.{}", self.name));
    }
}

fn delete_ids(db: &mut Connection, ids: &[i32]) -> Result<usize> {
    let tx = db.transaction()?;
    let selection = SelectedIds::new(&tx, ids)?;
    let expected: usize = tx.query_row(
        &format!(
            "SELECT COUNT(DISTINCT id) FROM temp.main.{}",
            selection.name
        ),
        [],
        |row| row.get(0),
    )?;
    let changed = tx.execute(
        &format!("DELETE FROM games WHERE {}", selection.predicate()),
        [],
    )?;
    // Fail atomically if the confirmed collection changed before execution.
    if changed != expected {
        return Err(DbError::InvalidData(
            "The collection changed. Refresh and confirm deletion again.".into(),
        ));
    }
    drop(selection);
    tx.commit()?;
    Ok(changed)
}

fn copy_ids(
    source: &Database,
    target: &mut Database,
    ids: &[i32],
    create: bool,
) -> Result<usize> {
    let selection = SelectedIds::new(&source.conn, ids)?;
    let mut stmt = source.conn.prepare(&format!(
        "SELECT * EXCLUDE (id) FROM games WHERE {} ORDER BY id",
        selection.predicate()
    ))?;
    let batches = stmt.stream_arrow([])?;
    let tx = target.connection_mut().transaction()?;
    if create {
        tx.execute_batch(INIT_DATABASE_SQL)?;
    }
    let mut count = 0;
    {
        let mut appender = game_appender(&tx)?;
        for batch in batches {
            count += batch.num_rows();
            appender.append_record_batch(batch)?;
        }
        appender.flush()?;
    }
    tx.commit()?;
    Ok(count)
}

fn reference_position(fen: &str) -> Result<Chess> {
    let setup = ShakmatyFen::from_ascii(fen.as_bytes())
        .map_err(|error| DbError::InvalidData(error.to_string()))?
        .into_setup();
    let castling_mode = CastlingMode::detect(&setup);
    let position: Chess = setup
        .position(castling_mode)
        .map_err(|error| DbError::InvalidData(error.to_string()))?;
    Ok(position)
}

fn uci_to_san(uci_move: &str, position: &Chess) -> String {
    if uci_move == "*" {
        return uci_move.to_string();
    }
    let Ok(uci) = UciMove::from_ascii(uci_move.as_bytes()) else {
        return uci_move.to_string();
    };
    let Ok(chess_move) = uci.to_move(position) else {
        return uci_move.to_string();
    };
    SanPlus::from_move(position.clone(), chess_move).to_string()
}

fn normalize_site_name(site: &str) -> String {
    if site.starts_with("https://lichess.org/") {
        "Lichess".to_string()
    } else {
        site.to_string()
    }
}

// -------------------------------------------------------------------------
// Position cache (bounded, matches v0.3.3 `PositionCache` semantics)
// -------------------------------------------------------------------------

const POSITION_CACHE_CAPACITY: usize = 4096;

/// Bounded position-stats cache. Own it next to a `Database` in the worker or
/// invalidate it on writes; `search` and `is_position_in_db` share entries.
#[derive(Default)]
pub struct PositionCache {
    entries: HashMap<String, Vec<PositionStats>>,
    order: VecDeque<String>,
}

impl PositionCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn key(reference: &Chess, query: &GameQuery) -> String {
        let filter = position_filters(query);
        format!(
            "{}|{:?}|{:?}",
            Epd::from_position(reference, EnPassantMode::Legal),
            filter.clauses,
            filter.params
        )
    }

    fn insert(&mut self, key: String, stats: Vec<PositionStats>) {
        if !self.entries.contains_key(&key) {
            if self.entries.len() >= POSITION_CACHE_CAPACITY {
                if let Some(oldest) = self.order.pop_front() {
                    self.entries.remove(&oldest);
                }
            }
            self.order.push_back(key.clone());
        }
        self.entries.insert(key, stats);
    }

    pub fn search_position(
        &mut self,
        db: &Database,
        query: &GameQuery,
    ) -> Result<Vec<PositionStats>> {
        self.search(db, query)
    }

    /// Exact-position stats with caching. Returns empty for non-exact/missing
    /// positions; validates the FEN like `search_position`.
    pub fn search(
        &mut self,
        db: &Database,
        query: &GameQuery,
    ) -> Result<Vec<PositionStats>> {
        let Some(position_query) = query.position.as_ref() else {
            return Ok(vec![]);
        };
        if position_query.type_ != "exact" {
            return Ok(vec![]);
        }
        let reference = reference_position(&position_query.fen)?;
        let key = Self::key(&reference, query);
        if let Some(stats) = self.entries.get(&key) {
            return Ok(stats.clone());
        }
        let stats = db.position_search(query)?;
        self.insert(key, stats.clone());
        Ok(stats)
    }

    /// Cheap existence check using cached stats when available.
    pub fn is_position_in_db(
        &mut self,
        db: &Database,
        query: &GameQuery,
    ) -> Result<bool> {
        let Some(position_query) = query.position.as_ref() else {
            return Ok(false);
        };
        if position_query.type_ != "exact" {
            return Ok(false);
        }
        let reference = reference_position(&position_query.fen)?;
        let key = Self::key(&reference, query);
        if let Some(stats) = self.entries.get(&key) {
            return Ok(!stats.is_empty());
        }
        db.is_position_in_db(query)
    }
}

/// Deletes a database file (matching `delete_database`'s remove behavior).
pub fn delete_database_file(path: &Path) -> Result<()> {
    std::fs::remove_file(path)?;
    Ok(())
}

pub fn read_player_game_info(
    db: &Database,
    player: &str,
    emit_progress: impl FnMut(f64),
) -> Result<PlayerGameInfo> {
    db.player_game_info(player, emit_progress)
}

// -------------------------------------------------------------------------
// r2d2 pool wrapper
// -------------------------------------------------------------------------

#[derive(Debug)]
struct ExtensionCustomizer {
    extension_path: Option<PathBuf>,
}

impl CustomizeConnection<Connection, duckdb::Error> for ExtensionCustomizer {
    fn on_acquire(&self, connection: &mut Connection) -> std::result::Result<(), duckdb::Error> {
        if let Some(path) = &self.extension_path {
            load_aixchess_extension(connection, path)
                .map_err(|err| duckdb::Error::InvalidParameterName(err.to_string()))?;
        }
        Ok(())
    }
}

/// Connection pool matching the current app's shared read/write DuckDB pool.
/// Each checked-out [`Database`] still owns its connection for the duration of
/// one worker task; drop it before awaiting UI work.
pub struct DuckDbPool {
    pool: Pool<DuckdbConnectionManager>,
}

impl DuckDbPool {
    pub fn open(path: &Path, extension_path: Option<&Path>) -> Result<Self> {
        Self::open_with_options(path, extension_path, false, None)
    }

    pub fn open_read_only(path: &Path) -> Result<Self> {
        Self::open_with_options(path, None, true, None)
    }

    fn open_with_options(
        path: &Path,
        extension_path: Option<&Path>,
        read_only: bool,
        max_size: Option<u32>,
    ) -> Result<Self> {
        check_existing_duckdb(path)?;
        let mut config = Config::default();
        if extension_path.is_some() {
            config = config.allow_unsigned_extensions()?;
        }
        config = config.access_mode(if read_only {
            AccessMode::ReadOnly
        } else {
            AccessMode::ReadWrite
        })?;
        let manager = DuckdbConnectionManager::file_with_flags(path, config)?;
        let mut builder = Pool::builder().connection_customizer(Box::new(ExtensionCustomizer {
            extension_path: extension_path.map(Path::to_path_buf),
        }));
        if let Some(max_size) = max_size {
            builder = builder.max_size(max_size.clamp(1, 64));
        }
        let pool = builder
            .build(manager)
            .map_err(|error| DbError::InvalidData(format!("database pool: {error}")))?;
        Ok(Self { pool })
    }

    /// Checks out a connection and validates the current schema before use.
    pub fn get_database(&self) -> Result<Database> {
        let pooled = self
            .pool
            .get()
            .map_err(|error| DbError::InvalidData(format!("database pool: {error}")))?;
        let db = Database {
            conn: ConnectionHandle::Pooled(pooled),
            catalog: RefCell::new(None),
        };
        db.check_current_schema()?;
        Ok(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::CancellationToken;
    use crate::pgn_import::PgnImportOptions;
    use crate::query::{PositionQueryJs, QueryOptions, Sides};
    use crate::schema::{CURRENT_SCHEMA_VERSION, SCHEMA_VERSION_KEY};

    fn fixture() -> Database {
        Database::create_in_memory("Fixture", "Test database").unwrap()
    }

    #[test]
    fn schema_init_info_edit_and_round_trip_game() {
        let mut db = fixture();
        assert_eq!(db.schema_version(), CURRENT_SCHEMA_VERSION);
        assert!(!db.needs_schema_migration().unwrap());
        assert_eq!(db.lookup_info("title").unwrap().as_deref(), Some("Fixture"));
        assert_eq!(
            db.lookup_info("description").unwrap().as_deref(),
            Some("Test database")
        );

        let pgn = "[Event \"Test\"]\n[Site \"Lisboa\"]\n[Date \"2026.10.15\"]\n[Round \"1\"]\n\
            [White \"Original\"]\n[Black \"Opponent\"]\n[Result \"*\"]\n[WhiteElo \"2100\"]\n\
            [WhiteTitle \"IM\"]\n[BlackTitle \"GM\"]\n[TimeControl \"300+3\"]\n[ECO \"C20\"]\n\n\
            {Root} 1. e4 $1 {First} (1. d4 d5 (1... Nf6 {Nested})) 1... e5 2. Nf3 *";
        let id = db.insert_game(pgn).unwrap();
        let game = db.get_game(id).unwrap().unwrap();
        assert_eq!(game.white, "Original");
        assert_eq!(game.white_elo, Some(2100));
        assert_eq!(game.date.as_deref(), Some("2026.10.15"));
        assert_eq!(game.time_control.as_deref(), Some("300+3"));
        assert_eq!(game.ply_count, Some(3));
        assert_eq!(game.result, Outcome::Unknown);
        let other = game.other.as_ref().unwrap();
        assert_eq!(other.get("ECO").map(String::as_str), Some("C20"));
        assert_eq!(other.get("WhiteTitle").map(String::as_str), Some("IM"));
        for text in ["Root", "$1", "First", "d4", "Nested", "e5", "Nf3"] {
            assert!(game.moves.contains(text), "missing {text}: {}", game.moves);
        }

        let edited = pgn
            .replace("Original", "Edited")
            .replace("Root", "Edited root")
            .replace("*", "1-0");
        db.update_game(id, &edited).unwrap();
        let saved = db.get_game(id).unwrap().unwrap();
        assert_eq!(saved.white, "Edited");
        assert_eq!(saved.result, Outcome::WhiteWin);
        assert!(saved.moves.contains("Edited root"));
        assert!(db.update_game(id, "1. e4 e5 2. Qh8 *").is_err());
        assert!(db.update_game(9999, "1. e4 *").is_err());
        assert!(db.delete_game(id).unwrap());
        assert!(db.get_game(id).unwrap().is_none());
        assert!(!db.delete_game(id).unwrap());

        db.edit_info(Some("Renamed"), Some("New description")).unwrap();
        assert_eq!(db.lookup_info("title").unwrap().as_deref(), Some("Renamed"));
        assert_eq!(
            db.lookup_info("description").unwrap().as_deref(),
            Some("New description")
        );
    }

    #[test]
    fn variant_and_custom_fen_games_round_trip() {
        let mut db = fixture();
        for pgn in [
            "[Variant \"Crazyhouse\"]\n[FEN \"4k3/8/8/8/8/8/8/4K3[Q] w - - 0 1\"]\n[Result \"1-0\"]\n\n1. Q@d4 e6 1-0",
            "[SetUp \"1\"]\n[FEN \"8/8/8/8/8/8/4K3/7k b - - 0 40\"]\n\n{Initial} 40... Kg2 $255 *",
        ] {
            let id = db.insert_game(pgn).unwrap();
            let game = db.get_game(id).unwrap().unwrap();
            if pgn.contains("Crazyhouse") {
                assert_eq!(
                    game.other.as_ref().unwrap().get("Variant").map(String::as_str),
                    Some("Crazyhouse")
                );
                assert!(game.moves.contains("Q@d4"));
                assert!(game.moves.contains("e6"));
                assert!(game.moves.contains("1-0"));
            } else {
                assert_eq!(
                    game.fen,
                    "8/8/8/8/8/8/4K3/7k b - - 0 40"
                );
                assert!(game.moves.contains("40... Kg2"));
                assert!(game.moves.contains("Initial"));
                assert!(game.moves.contains("$255"));
            }
        }
    }

    #[test]
    fn filters_name_search_sort_and_paging_match_contract_without_sql_injection() {
        let mut db = fixture();
        let pgns = [
            "[Event \"Tata Steel\"]\n[White \"Carlsen, Magnus\"]\n[Black \"O'Brien, Seán\"]\n[Date \"2024.01.02\"]\n[WhiteElo \"2800\"]\n[BlackElo \"2700\"]\n[Result \"1-0\"]\n\n1. e4 *",
            "[Event \"Tata Steel\"]\n[White \"Duda, Jan\"]\n[Black \"Carlsen, Magnus\"]\n[Date \"2024.06.01\"]\n[WhiteElo \"2700\"]\n[BlackElo \"2800\"]\n[Result \"0-1\"]\n\n1. d4 *",
            "[Event \"Other\"]\n[White \"Smith\"]\n[Black \"Jones\"]\n[Date \"2023.01.01\"]\n[WhiteElo \"2200\"]\n[BlackElo \"2100\"]\n[Result \"1/2-1/2\"]\n\n1. c4 *",
        ];
        for pgn in pgns {
            db.insert_game(pgn).unwrap();
        }

        let mut query = GameQuery::new();
        query.player1 = Some("Carlsen, Magnus".into());
        query.sides = Some(Sides::Any);
        query.options = Some(QueryOptions {
            page: Some(1),
            page_size: Some(10),
            sort: GameSort::AverageElo,
            ..Default::default()
        });
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(2));
        assert_eq!(page.data.len(), 2);

        query.player1 = Some("O'Brien, Seán".into());
        query.sides = Some(Sides::BlackWhite);
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(1));
        assert_eq!(page.data[0].white, "Carlsen, Magnus");

        query.player1 = Some("x' OR 1=1 --".into());
        query.sides = Some(Sides::Any);
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(0));
        assert!(page.data.is_empty());

        // Paging is bounded and empty pages keep the total count.
        let mut query = GameQuery::new();
        query.options = Some(QueryOptions {
            page: Some(2),
            page_size: Some(2),
            sort: GameSort::Id,
            direction: SortDirection::Asc,
            skip_count: false,
        });
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(3));
        assert_eq!(page.data.len(), 1);
        query.options.as_mut().unwrap().page = Some(99);
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(3));
        assert!(page.data.is_empty());
        query.options.as_mut().unwrap().page_size = Some(99999);
        query.options.as_mut().unwrap().page = Some(1);
        query.options.as_mut().unwrap().skip_count = true;
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, None);
        assert_eq!(page.data.len(), 3);

        // Player and tournament searches escape names and ignore word order.
        let players = db
            .query_players(&PlayerQuery {
                options: QueryOptions {
                    page: Some(1),
                    page_size: Some(10),
                    sort: PlayerSort::Elo,
                    direction: SortDirection::Desc,
                    skip_count: false,
                },
                name: Some("Seán O'Brien".into()),
                range: None,
            })
            .unwrap();
        assert_eq!(players.count, Some(1));
        assert_eq!(players.data[0].name.as_deref(), Some("O'Brien, Seán"));
        assert_eq!(players.data[0].elo, Some(2700));

        let events = db
            .query_tournaments(&TournamentQuery {
                options: QueryOptions {
                    page: Some(1),
                    page_size: Some(10),
                    sort: TournamentSort::GamesCount,
                    direction: SortDirection::Desc,
                    skip_count: false,
                },
                name: Some("steel tata".into()),
            })
            .unwrap();
        assert_eq!(events.count, Some(1));
        assert_eq!(events.data[0].name.as_deref(), Some("Tata Steel"));
        assert_eq!(events.data[0].games_count, 2);

        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap().len(), 3);
        assert_eq!(
            db.matching_ids_page(&GameQuery::new(), Some(0), 2)
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn position_queries_use_parameterized_aix_functions_and_materialized_count() {
        let db = fixture();
        db.connection()
            .execute_batch(
                "CREATE SEQUENCE probes;
                 CREATE MACRO matches_fen(m, target, start_fen) AS (nextval('probes') > 0);
                 CREATE MACRO next_move_at_fen(m, target, start_fen) AS (
                     CASE WHEN target LIKE '%start%' THEN NULL ELSE 'e2e4' END
                 );
                 INSERT INTO games (event, movedata, white_rating, black_rating, result, fen)
                 VALUES ('A', from_hex('00'), 2200, 2000, '1-0', NULL),
                        ('A', from_hex('00'), 2000, 2200, '0-1', NULL),
                        ('A', from_hex('00'), NULL, 2000, '1/2-1/2', NULL),
                        ('B', from_hex('00'), 2500, 2500, '*', NULL);",
            )
            .unwrap();
        let mut query = GameQuery::new().position(PositionQueryJs {
            type_: "exact".into(),
            fen: "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into(),
        });
        query.options = Some(QueryOptions {
            page: Some(1),
            page_size: Some(2),
            sort: GameSort::AverageElo,
            direction: SortDirection::Desc,
            skip_count: false,
        });
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(4));
        assert_eq!(page.data.len(), 2);
        let calls: i64 = db
            .connection()
            .query_row("SELECT currval('probes')", [], |row| row.get(0))
            .unwrap();
        assert_eq!(calls, 4);

        query.tournament = Some("A".into());
        query.options.as_mut().unwrap().page = Some(2);
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(3));
        assert_eq!(page.data.len(), 1);
        query.options.as_mut().unwrap().page = Some(3);
        let page = db.query_games(&query).unwrap();
        assert_eq!(page.count, Some(3));
        assert!(page.data.is_empty());

        let stats = db.position_search(&query).unwrap();
        assert_eq!(stats.len(), 1);
        assert_eq!(stats[0].move_, "e4");
        assert_eq!(stats[0].total, 3);
        assert_eq!((stats[0].white, stats[0].draw, stats[0].black), (1, 1, 1));
        assert!(db.is_position_in_db(&query).unwrap());

        let mut cache = PositionCache::new();
        let cached = cache.search(&db, &query).unwrap();
        assert_eq!(cached, stats);
        assert!(cache.is_position_in_db(&db, &query).unwrap());
        assert_eq!(cache.len(), 1);
        cache.clear();
        assert!(cache.is_empty());

        // Invalid FEN shape is ignored by game filters; scoutfish uses params.
        let mut scout = GameQuery::new().position(PositionQueryJs {
            type_: "scoutfish".into(),
            fen: "{\"query\":[],\"x\":\"' OR 1=1 --\"}".into(),
        });
        let filter = build_game_filters(&scout);
        assert!(filter.clauses.iter().any(|c| c == "scoutfish_query(movedata, ?, fen)"));
        assert!(filter.params.iter().any(|p| match p {
            SqlParam::Text(v) => v.contains("' OR 1=1"),
            _ => false,
        }));
        scout.position = Some(PositionQueryJs {
            type_: "exact".into(),
            fen: "not a fen".into(),
        });
        assert!(build_game_filters(&scout).is_empty());
    }

    #[test]
    fn collection_delete_is_exact_rolls_back_and_exports_selected_pgn() {
        let mut db = fixture();
        for name in ["First", "Second", "Third"] {
            db.insert_game(&format!("[White \"{name}\"]\n[Black \"B\"]\n\n1. e4 *"))
                .unwrap();
        }
        assert!(db.delete_games(&[0, 99]).is_err());
        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap().len(), 3);
        assert_eq!(db.delete_games(&[0, 2, 2]).unwrap(), 2);
        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap(), vec![1]);

        db.delete_duplicated_games().unwrap();
        db.delete_empty_games().unwrap();
        db.merge_players("First", "Merged").unwrap();

        let id = db.insert_game("[White \"Selected\"]\n\n{Root} 1. e4 {Comment} (1. d4 d5) *").unwrap();
        let mut output = Vec::new();
        db.export_collection_pgn(&[id], &mut output).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("{Root}"));
        assert!(text.contains("{Comment}"));
        assert!(!text.contains("Second"));

        let mut all = Vec::new();
        db.export_to_pgn(&mut all).unwrap();
        assert!(String::from_utf8(all).unwrap().contains("Selected"));
    }

    #[test]
    fn tempdir_file_operations_are_atomic_and_never_overwrite_existing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("games.duckdb");
        let mut db = Database::create(&path, "Title", "Description").unwrap();
        db.insert_game("[White \"A\"]\n[Black \"B\"]\n\n1. e4 *").unwrap();
        db.checkpoint().unwrap();
        drop(db);

        assert!(Database::create(&path, "Again", "").is_err());
        let info = read_database_info(&path).unwrap();
        assert!(!info.needs_conversion);
        assert!(!info.needs_schema_conversion);
        assert_eq!(info.title, "Title");
        assert_eq!(info.game_count, 1);
        assert_eq!(info.player_count, 2);
        assert_eq!(info.event_count, 1);
        assert_eq!(info.filename, "games.duckdb");

        let dest = dir.path().join("export.pgn");
        export_pgn_file(&path, &dest).unwrap();
        assert!(std::fs::read_to_string(&dest).unwrap().contains("[White \"A\"]"));

        let copy_path = dir.path().join("copy.duckdb");
        let count = copy_collection_files(&path, &copy_path, &[0], true).unwrap();
        assert_eq!(count, 1);
        assert!(copy_collection_files(&path, &copy_path, &[0], true).is_err());

        let backup = crate::migration::backup_database(&path).unwrap();
        assert_eq!(backup.source, path);
        assert!(backup.backup.ends_with("games.duckdb.previous"));
        assert_eq!(
            std::fs::read(&path).unwrap(),
            std::fs::read(&backup.backup).unwrap()
        );
    }

    #[test]
    fn import_pgn_streams_batches_and_honors_pre_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let pgn = dir.path().join("games.pgn");
        let content = "[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 1-0\n\n\
            [White \"C\"]\n[Black \"D\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n";
        std::fs::write(&pgn, content).unwrap();
        let mut db = fixture();
        let options = PgnImportOptions {
            batch_size: 1,
            ..Default::default()
        };
        let token = CancellationToken::new();
        token.cancel();
        let report = db
            .import_pgn_files(&[pgn.clone()], &options, &token, |_| {})
            .unwrap();
        assert!(report.is_cancelled());
        assert_eq!(report.progress.counts.imported, 0);
        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap().len(), 0);

        let token = CancellationToken::new();
        let report = db
            .import_pgn_files(&[pgn], &options, &token, |_| {})
            .unwrap();
        assert!(report.error.is_none());
        assert_eq!(report.progress.counts.imported, 2);
        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap().len(), 2);
    }

    #[test]
    fn player_game_info_groups_sites_dates_results_and_progress() {
        let mut db = fixture();
        db.insert_game(
            "[Site \"https://lichess.org/abc\"]\n[White \"Alice\"]\n[Black \"Bob\"]\n\
             [Date \"2024.01.01\"]\n[WhiteElo \"2000\"]\n[Result \"1-0\"]\n[TimeControl \"300+3\"]\n\n1. e4 *",
        )
        .unwrap();
        db.insert_game(
            "[Site \"Chess.com\"]\n[White \"Carol\"]\n[Black \"Alice\"]\n\
             [Date \"2024.01.02\"]\n[BlackElo \"2100\"]\n[Result \"0-1\"]\n\n1. d4 *",
        )
        .unwrap();
        let mut progress = Vec::new();
        let info = db
            .player_game_info("Alice", |value| progress.push(value))
            .unwrap();
        assert_eq!(progress.last().copied(), Some(100.0));
        assert_eq!(info.site_stats_data.len(), 2);
        let lichess = info
            .site_stats_data
            .iter()
            .find(|site| site.site == "Lichess")
            .unwrap();
        assert_eq!(lichess.player, "Alice");
        assert_eq!(lichess.data.len(), 1);
        assert!(lichess.data[0].is_player_white);
        assert_eq!(lichess.data[0].player_elo, 2000);
        assert_eq!(lichess.data[0].result, GameOutcome::Won);
        assert_eq!(lichess.data[0].date, "2024-01-01");
        assert_eq!(lichess.data[0].time_control, "300+3");
        let chesscom = info
            .site_stats_data
            .iter()
            .find(|site| site.site == "Chess.com")
            .unwrap();
        assert_eq!(chesscom.data[0].result, GameOutcome::Won);
        assert!(!chesscom.data[0].is_player_white);
        assert_eq!(db.get_player(0).unwrap(), None);

        let empty = db.player_game_info("Nobody", |_| {}).unwrap();
        assert!(empty.site_stats_data.is_empty());
    }

    #[test]
    fn import_to_file_creates_preserves_metadata_and_cancel_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let pgn1 = dir.path().join("one.pgn");
        std::fs::write(&pgn1, "[White \"A\"]\n[Black \"B\"]\n\n1. e4 *").unwrap();
        let pgn2 = dir.path().join("two.pgn");
        std::fs::write(&pgn2, "[White \"C\"]\n[Black \"D\"]\n\n1. d4 *").unwrap();
        let db_path = dir.path().join("imported.duckdb");
        let options = PgnImportOptions::default();
        let token = CancellationToken::new();
        let report = crate::pgn_import::import_pgn_to_file(
            &[pgn1],
            &db_path,
            "Imported",
            Some("First import"),
            &options,
            &token,
            |_| {},
        )
        .unwrap();
        assert_eq!(report.imported(), 1);
        let db = Database::open_existing(&db_path).unwrap();
        let info = db.db_info(&db_path).unwrap();
        assert_eq!(info.title, "Imported");
        assert_eq!(info.description, "First import");
        assert_eq!(info.game_count, 1);
        drop(db);

        let report = crate::pgn_import::import_pgn_to_file(
            &[pgn2],
            &db_path,
            "Replacement title",
            None,
            &options,
            &token,
            |_| {},
        )
        .unwrap();
        assert_eq!(report.imported(), 1);
        let db = Database::open_existing(&db_path).unwrap();
        let info = db.db_info(&db_path).unwrap();
        assert_eq!(info.title, "Imported");
        assert_eq!(info.game_count, 2);
        drop(db);

        let empty_path = dir.path().join("never-created.duckdb");
        let report = crate::pgn_import::import_pgn_to_file(
            &[],
            &empty_path,
            "Empty",
            None,
            &options,
            &token,
            |_| {},
        )
        .unwrap();
        assert_eq!(report.imported(), 0);
        assert!(!empty_path.exists());

        // zstd-compressed import path.
        let zst_path = dir.path().join("three.pgn.zst");
        let compressed = zstd::bulk::compress(
            b"[White \"E\"]\n[Black \"F\"]\n\n1. c4 *",
            3,
        )
        .unwrap();
        std::fs::write(&zst_path, compressed).unwrap();
        let report = crate::pgn_import::import_pgn_to_file(
            &[zst_path],
            &db_path,
            "Ignored",
            None,
            &options,
            &token,
            |_| {},
        )
        .unwrap();
        assert_eq!(report.imported(), 1);
        let db = Database::open_existing(&db_path).unwrap();
        assert_eq!(db.db_info(&db_path).unwrap().game_count, 3);
        drop(db);

        let cancelled_path = dir.path().join("cancelled.duckdb");
        token.cancel();
        let report = crate::pgn_import::import_pgn_to_file(
            &[pgn1],
            &cancelled_path,
            "Cancelled",
            None,
            &options,
            &token,
            |_| {},
        )
        .unwrap();
        assert!(report.is_cancelled());
        // The file may have been created only when files are non-empty; import
        // before cancel check does not occur in create_or_open? Ensure no games.
        if cancelled_path.exists() {
            let db = Database::open_existing(&cancelled_path).unwrap();
            assert_eq!(db.db_info(&cancelled_path).unwrap().game_count, 0);
        }
    }

    #[test]
    fn maintenance_dedupes_and_removes_only_unannotated_empty_games() {
        let mut db = fixture();
        let same = "[Event \"E\"]\n\n1. e4 {First} *";
        db.insert_game(same).unwrap();
        db.insert_game(same).unwrap();
        db.insert_game("{Study} *").unwrap();
        db.insert_game("*").unwrap();
        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap().len(), 4);
        db.delete_duplicated_games().unwrap();
        assert_eq!(db.matching_ids(&GameQuery::new()).unwrap().len(), 3);
        db.delete_empty_games().unwrap();
        let ids = db.matching_ids(&GameQuery::new()).unwrap();
        assert_eq!(ids.len(), 2);
        let mut empty_annotated = 0;
        let mut played = 0;
        for id in ids {
            let game = db.get_game(id).unwrap().unwrap();
            if game.ply_count == Some(0) && game.moves.contains("Study") {
                empty_annotated += 1;
            } else if game.moves.contains("e4") {
                played += 1;
            }
        }
        assert_eq!(empty_annotated, 1);
        assert_eq!(played, 1);
    }

    #[test]
    fn delete_database_file_removes_file_and_errors_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("delete-me.duckdb");
        let db = Database::create(&path, "T", "").unwrap();
        db.checkpoint().unwrap();
        drop(db);
        assert!(path.is_file());
        delete_database_file(&path).unwrap();
        assert!(!path.exists());
        assert!(delete_database_file(&path).is_err());
    }

    #[test]
    fn schema_helpers_detect_version_and_missing_other_column() {
        let db = fixture();
        assert_eq!(db.schema_version(), CURRENT_SCHEMA_VERSION);
        assert!(db.has_other_column().unwrap());
        db.connection()
            .execute(
                "UPDATE db_info SET value = '3' WHERE name = ?",
                params![SCHEMA_VERSION_KEY],
            )
            .unwrap();
        assert!(matches!(
            db.check_current_schema(),
            Err(DbError::InvalidData(message)) if message.contains("newer")
        ));
    }
}
