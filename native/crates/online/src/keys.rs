//! Translation-key catalogue used by the online/accounts/update services.
//!
//! Every user-visible message is identified by a key; no English text is
//! embedded in this crate. Keys that already exist in the v0.3.3 locale files
//! match those files verbatim. A small number of v0.3.3 API calls contained
//! hardcoded English notification strings (see `legacy_error_*` below); those
//! are exposed as typed errors with stable `online.error.*` keys and need a
//! locale entry when the native UI renders them.

pub mod keys {
    // Existing v0.3.3 translation keys (shapes/paths preserved).
    pub const HOME_ACCOUNTS_ADD: &str = "Home.Accounts.Add";
    pub const HOME_ACCOUNTS_AUTHENTICATED: &str = "Home.Accounts.Authenticated";
    pub const HOME_ACCOUNTS_CASUAL: &str = "Home.Accounts.Casual";
    pub const HOME_ACCOUNTS_DOWNLOAD_GAMES: &str = "Home.Accounts.DownloadGames";
    pub const HOME_ACCOUNTS_EMPTY_DESCRIPTION: &str = "Home.Accounts.Empty.Description";
    pub const HOME_ACCOUNTS_EMPTY_TITLE: &str = "Home.Accounts.Empty.Title";
    pub const HOME_ACCOUNTS_ENTER_USERNAME: &str = "Home.Accounts.EnterUsername";
    pub const HOME_ACCOUNTS_LAST_UPDATE: &str = "Home.Accounts.LastUpdate";
    pub const HOME_ACCOUNTS_LOGIN_WITH_BROWSER: &str = "Home.Accounts.LoginWithBrowser";
    pub const HOME_ACCOUNTS_LOGIN_WITH_BROWSER_DESC: &str = "Home.Accounts.LoginWithBrowser.Desc";
    pub const HOME_ACCOUNTS_PLAYER_NAME: &str = "Home.Accounts.PlayerName";
    pub const HOME_ACCOUNTS_PLAYER_NAME_DESC: &str = "Home.Accounts.PlayerName.Desc";
    pub const HOME_ACCOUNTS_RATED: &str = "Home.Accounts.Rated";
    pub const HOME_ACCOUNTS_REMOVE_ACCOUNT: &str = "Home.Accounts.RemoveAccount";
    pub const HOME_ACCOUNTS_SELECT_PLAYER: &str = "Home.Accounts.SelectPlayer";
    pub const HOME_ACCOUNTS_TIME_CONTROL_HINT: &str = "Home.Accounts.TimeControlHint";
    pub const HOME_ACCOUNTS_UPDATE_STATS: &str = "Home.Accounts.UpdateStats";
    pub const HOME_ACCOUNTS_USERNAME: &str = "Home.Accounts.Username";
    pub const HOME_ACCOUNTS_WEBSITE: &str = "Home.Accounts.Website";

    pub const BOARD_DATABASE_EXPLORER_AUTH_REQUIRED_1: &str =
        "Board.Database.ExplorerAuthRequired1";
    pub const BOARD_DATABASE_EXPLORER_AUTH_REQUIRED_2: &str =
        "Board.Database.ExplorerAuthRequired2";
    pub const BOARD_DATABASE_FILTER_OPENING: &str = "Board.Database.FilterOpening";
    pub const BOARD_DATABASE_TIME_CONTROL: &str = "Board.Database.TimeControl";
    pub const BOARD_VARIANT: &str = "Board.Variant";

    pub const OPENINGS_SQLITE_BOOK: &str = "Openings.SqliteBook";
    pub const OPENINGS_POLYGLOT_BOOK: &str = "Openings.PolyglotBook";
    pub const OPENINGS_BOOK_MOVES: &str = "Openings.BookMoves";
    pub const OPENINGS_BOOK_LOAD_ERROR: &str = "Openings.BookLoadError";
    pub const OPENINGS_BOOK_LOADING: &str = "Openings.BookLoading";
    pub const OPENINGS_NO_BOOK_MOVE: &str = "Openings.NoBookMove";
    pub const OPENINGS_NEXT_IN_LINE: &str = "Openings.NextInLine";
    pub const OPENINGS_MATCHING_LINES: &str = "Openings.MatchingLines";
    pub const OPENINGS_NO_BOOK_LINES: &str = "Openings.NoBookLines";

    pub const POLYGLOT_ADD_PGN: &str = "PolyglotFactory.AddPgn";
    pub const POLYGLOT_BUILD_FIRST: &str = "PolyglotFactory.BuildFirst";
    pub const POLYGLOT_CANCELLED: &str = "PolyglotFactory.Cancelled";
    pub const POLYGLOT_CHOOSE_BOOK: &str = "PolyglotFactory.ChooseBook";
    pub const POLYGLOT_CREATE: &str = "PolyglotFactory.Create";
    pub const POLYGLOT_CREATED: &str = "PolyglotFactory.Created";
    pub const POLYGLOT_DONE: &str = "PolyglotFactory.Done";
    pub const POLYGLOT_ENTRY_COUNT: &str = "PolyglotFactory.EntryCount";
    pub const POLYGLOT_EXPORT_PGN: &str = "PolyglotFactory.ExportPgn";
    pub const POLYGLOT_EXPORTED: &str = "PolyglotFactory.Exported";
    pub const POLYGLOT_FAILED: &str = "PolyglotFactory.Failed";
    pub const POLYGLOT_GAME_COUNT: &str = "PolyglotFactory.GameCount";
    pub const POLYGLOT_MERGE: &str = "PolyglotFactory.Merge";
    pub const POLYGLOT_MERGED: &str = "PolyglotFactory.Merged";
    pub const POLYGLOT_MIN_GAMES: &str = "PolyglotFactory.MinGames";
    pub const POLYGLOT_MIN_SCORE: &str = "PolyglotFactory.MinScore";
    pub const POLYGLOT_NO_BOOK: &str = "PolyglotFactory.NoBook";
    pub const POLYGLOT_NO_BOOK_SELECTED: &str = "PolyglotFactory.NoBookSelected";
    pub const POLYGLOT_NO_SOURCES: &str = "PolyglotFactory.NoSources";
    pub const POLYGLOT_NOTHING_TO_EXPORT: &str = "PolyglotFactory.NothingToExport";
    pub const POLYGLOT_OPEN: &str = "PolyglotFactory.Open";
    pub const POLYGLOT_POSITION_COUNT: &str = "PolyglotFactory.PositionCount";
    pub const POLYGLOT_REMOVE: &str = "PolyglotFactory.Remove";
    pub const POLYGLOT_SOURCE_COUNT: &str = "PolyglotFactory.SourceCount";
    pub const POLYGLOT_TITLE: &str = "PolyglotFactory.Title";
    pub const POLYGLOT_UNIFORM: &str = "PolyglotFactory.Uniform";
    pub const POLYGLOT_WEIGHTED: &str = "PolyglotFactory.Weighted";
    pub const POLYGLOT_WEIGHTING: &str = "PolyglotFactory.Weighting";

    pub const TIME_CONTROL_BLITZ: &str = "TimeControl.Blitz";
    pub const TIME_CONTROL_BULLET: &str = "TimeControl.Bullet";
    pub const TIME_CONTROL_CLASSICAL: &str = "TimeControl.Classical";
    pub const TIME_CONTROL_CORRESPONDENCE: &str = "TimeControl.Correspondence";
    pub const TIME_CONTROL_RAPID: &str = "TimeControl.Rapid";
    pub const TIME_CONTROL_ULTRA_BULLET: &str = "TimeControl.UltraBullet";

    pub const DATABASES_ADD_ERROR_FETCH: &str = "Databases.Add.ErrorFetch";
    pub const DATABASES_FIDE_PLAYER_NOT_FOUND: &str = "Databases.FIDE.PlayerNotFound";
    pub const DATABASES_FIDE_SEARCH_ERROR: &str = "Databases.FIDE.SearchError";
    pub const DATABASES_FIDE_NOT_RATED: &str = "Databases.FIDE.NotRated";
    pub const DATABASES_FIDE_TITLE: &str = "Databases.FIDE.Title";
    pub const DATABASES_FIDE_INFO: &str = "Databases.FIDE.Info";
    pub const DATABASES_FIDE_BORN: &str = "Databases.FIDE.Born";
    pub const DATABASES_FIDE_CLOSEST_MATCH: &str = "Databases.FIDE.ClosestMatchTo";
    pub const DATABASES_FIDE_STANDARD: &str = "Databases.FIDE.Standard";
    pub const DATABASES_FIDE_RAPID: &str = "Databases.FIDE.Rapid";
    pub const DATABASES_FIDE_BLITZ: &str = "Databases.FIDE.Blitz";

    pub const NOTIFICATIONS_NO_UPDATES_AVAILABLE: &str = "Notifications.NoUpdatesAvailable";
    pub const NOTIFICATIONS_UPDATE_AVAILABLE_TITLE: &str = "Notifications.UpdateAvailableTitle";
    pub const NOTIFICATIONS_UPDATE_INSTALL_PROMPT: &str = "Notifications.UpdateInstallPrompt";
    pub const NOTIFICATIONS_NO_URL_PARAMETER: &str = "Notifications.NoUrlParameter";
    pub const NOTIFICATIONS_NO_PGN_DATA: &str = "Notifications.NoPgnData";
    pub const NOTIFICATIONS_IMPORTING_GAME: &str = "Notifications.ImportingGame";
    pub const NOTIFICATIONS_LOADING_GAME_FROM: &str = "Notifications.LoadingGameFrom";
    pub const NOTIFICATIONS_IMPORT_SUCCESS: &str = "Notifications.ImportSuccess";
    pub const NOTIFICATIONS_GAME_IMPORTED: &str = "Notifications.GameImported";
    pub const NOTIFICATIONS_IMPORT_FAILED: &str = "Notifications.ImportFailed";
    pub const NOTIFICATIONS_IMPORT_ERROR: &str = "Notifications.ImportError";
    pub const NOTIFICATIONS_FAILED_OPEN_FILE: &str = "Notifications.FailedOpenFile";

    pub const COMMON_ERROR: &str = "Common.Error";
    pub const COMMON_DOWNLOAD: &str = "Common.Download";
    pub const COMMON_DOWNLOADING: &str = "Common.Downloading";
    pub const COMMON_CANCEL: &str = "Common.Cancel";
    pub const COMMON_FROM: &str = "Common.From";
    pub const COMMON_TO: &str = "Common.To";
    pub const COMMON_GAMES: &str = "Common.Games";
    pub const COMMON_ADD: &str = "Common.Add";
    pub const COMMON_INSTALL: &str = "Common.Install";
    pub const COMMON_INSTALLED: &str = "Common.Installed";
    pub const COMMON_EXTRACTING: &str = "Common.Extracting";
    pub const COMMON_LOADING: &str = "Common.Loading";
    pub const COMMON_UNKNOWN: &str = "Common.Unknown";

    // Stable keys for v0.3.3 hardcoded API/notification strings. These need
    // locale entries when rendered by the native UI (no hardcoded text here).
    pub const ERR_LICHESS_ACCOUNT_FETCH: &str = "online.error.lichess_account_fetch";
    pub const ERR_CHESSCOM_ACCOUNT_FETCH: &str = "online.error.chesscom_account_fetch";
    pub const ERR_CHESSCOM_ACCOUNT_INVALID: &str = "online.error.chesscom_account_invalid";
    pub const ERR_CHESSCOM_GAMES_FETCH: &str = "online.error.chesscom_games_fetch";
    pub const ERR_CHESSCOM_EVENT_URL: &str = "online.error.chesscom_event_url";
    pub const ERR_CHESSCOM_EVENT_UNSUPPORTED: &str = "online.error.chesscom_event_unsupported";
    pub const ERR_CHESSCOM_URL_UNSUPPORTED: &str = "online.error.chesscom_url_unsupported";
    pub const ERR_CHESSCOM_URL_FORMAT: &str = "online.error.chesscom_url_format";
    pub const ERR_CHESSCOM_GAME_FETCH: &str = "online.error.chesscom_game_fetch";
    pub const ERR_CHESSCOM_GAME_INVALID: &str = "online.error.chesscom_game_invalid";
    pub const ERR_LICHESS_GAMES_FETCH: &str = "online.error.lichess_games_fetch";
    pub const ERR_LICHESS_MASTERS_FETCH: &str = "online.error.lichess_masters_fetch";
    pub const ERR_LICHESS_PLAYER_GAMES_FETCH: &str = "online.error.lichess_player_games_fetch";
    pub const ERR_LICHESS_GAME_LOAD: &str = "online.error.lichess_game_load";
    pub const ERR_LICHESS_GAME_URL_INVALID: &str = "online.error.lichess_game_url_invalid";
    pub const ERR_TABLEBASE_LOAD: &str = "online.error.tablebase_load";
    pub const ERR_FIDE_PLAYER_NOT_FOUND: &str = "online.error.fide_player_not_found";
    pub const ERR_IMPORT_URL_UNSUPPORTED: &str = "online.error.import_url_unsupported";
    pub const ERR_DOWNLOAD_OPTIONS_INVALID: &str = "online.error.download_options_invalid";
    pub const ERR_POLYGLOT_INVALID: &str = "online.error.polyglot_invalid";
    pub const ERR_POLYGLOT_DROPS: &str = "online.error.polyglot_drops";
    pub const ERR_POLYGLOT_UNKNOWN_BOOK: &str = "online.error.polyglot_unknown_book";
    pub const ERR_ASSET_LOAD: &str = "online.error.asset_load";
    pub const ERR_DOWNLOAD_TOO_LARGE: &str = "online.error.download_too_large";
    pub const ERR_DOWNLOAD_CANCELLED: &str = "online.error.download_cancelled";
    pub const ERR_CHECKSUM_MISMATCH: &str = "online.error.checksum_mismatch";
    pub const ERR_ARCHIVE: &str = "online.error.archive";
    pub const ERR_IO: &str = "online.error.io";
    pub const ERR_NETWORK: &str = "online.error.network";
    pub const ERR_DECODE: &str = "online.error.decode";
    pub const ERR_INVALID_URL: &str = "online.error.invalid_url";
    pub const ERR_INVALID_RESPONSE: &str = "online.error.invalid_response";
    pub const ERR_OAUTH_TOKEN_EXCHANGE: &str = "online.error.oauth_token_exchange";
    pub const ERR_OAUTH_SERVER: &str = "online.error.oauth_server";
    pub const ERR_OAUTH_CALLBACK: &str = "online.error.oauth_callback";
    pub const ERR_OAUTH_STATE_MISMATCH: &str = "online.error.oauth_state_mismatch";
    pub const ERR_DATABASE_CATALOG_FETCH: &str = "online.error.database_catalog_fetch";
    pub const ERR_PUZZLE_CATALOG_FETCH: &str = "online.error.puzzle_catalog_fetch";
    pub const ERR_ENGINE_CATALOG_FETCH: &str = "online.error.engine_catalog_fetch";
    pub const ERR_TRAINING_RESOURCE_FETCH: &str = "online.error.training_resource_fetch";
    pub const ERR_ENGINE_NOT_FOUND: &str = "online.error.engine_not_found";
    pub const ERR_UPDATE_FETCH: &str = "online.error.update_fetch";
    pub const ERR_UPDATE_PARSE: &str = "online.error.update_parse";
    pub const ERR_UPDATE_PLATFORM: &str = "online.error.update_platform";
    pub const ERR_UPDATE_MANAGED_STORE: &str = "online.error.update_managed_store";
    pub const ERR_UPDATE_MANAGED_PACKAGE_MANAGER: &str =
        "online.error.update_managed_package_manager";
    pub const ERR_SQLITE: &str = "online.error.sqlite";
    pub const ERR_TRAINING_FORMAT: &str = "online.error.training_format";

    // Managed-update user messages from v0.3.3 `src/routes/__root.tsx` were
    // hardcoded there; expose them as keys for the native UI.
    pub const UPDATE_MANAGED_STORE: &str = "online.update.managed_store";
    pub const UPDATE_MANAGED_PACKAGE_MANAGER: &str = "online.update.managed_package_manager";
}
