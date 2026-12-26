//! Opening books, Polyglot encoding/decoding, Zobrist hashing, opening name
//! lookup, opening-training data, SQLite books and endgame library/catalog.

pub mod endgame;
pub mod polyglot;
pub mod polyglot_book;
pub mod repertoire;
pub mod rust_opening;
pub mod sqlite_book;
pub mod training;
pub mod training_formats;
pub mod zobrist;

pub use endgame::{
    ENDGAME_SOURCE_FILES, EndgameCategory, EndgameEntry, EndgameLibraryCache, EndgameSection,
    EndgameSource, EndgameSourceId, endgame_catalog, endgame_library_from_texts,
    group_endgame_sections, is_playable_fen, load_endgame_library_from_public,
    search_endgame_entries,
};
pub use polyglot::{
    BookBuilder, BookPgn, BuildBookOptions, BuiltBook, DecodedPolyglotMove, PolyglotEntry, book_to_pgn,
    build_book, decode_polyglot_move, decode_polyglot_move_to_chess, dedupe_entries,
    build_book_from_pgn_files, encode_polyglot_move, merge_books, parse_standard_chess,
    polyglot_key, read_polyglot_book, read_polyglot_book_file, write_polyglot_book,
    write_polyglot_book_file, write_polyglot_pgn_file,
};
pub use polyglot_book::{
    BookCache, BookMove, BundledBook, DEFAULT_BUNDLED_BOOK_ID, LKOP_BOOK_ID,
    POLYGLOT_BOOK_ROOT, book_moves_for_position, bundled_book_by_id, bundled_books,
    load_bundled_book_from_public, parse_lkop, read_lkop_file,
};
pub use rust_opening::{
    OPENING_TRAINING_BOOK_FILE, Opening, OpeningBookAction, OpeningBookConfig,
    OpeningBookSelection, OutOpening, PolyglotBook, apply_opening_book, apply_opening_book_to_game, get_opening_from_fen,
    get_opening_from_fens, get_opening_from_name, get_opening_from_position_key,
    get_opening_from_setup, install_default_opening_book, normalize_polyglot_uci,
    opening_book_ext, search_opening_name, try_polyglot_book_move, choose_weighted_index,
    warm_openings,
};
pub use sqlite_book::{
    EcoOpeningRow, OpeningBookPanel, NextMove, read_eco_openings, read_fritz12_training,
    read_opening_book_metadata, search_eco_openings, sqlite_opening_book_panel,
    write_sqlite_opening_book,
};
pub use training::{
    DEFAULT_OPENING_TRAINING_OPTIONS, OpeningBookEntry, OpeningTrainingCatalog, OpeningTrainingEntry, OpeningTrainingOptions,
    OpeningTrainingSession, OpeningTrainingStart, OpponentMode, Side, ThemeBlitzConfig,
    ThemeBlitzOption, book_candidates, choose_book_move, compute_position,
    default_opening_book_entries, default_opening_training_entries, filter_opening_entries,
    is_strict_move_acceptable, opening_training_book_pgn, parse_opening_training_book,
    parse_opening_training_entries, position_after_sans, theme_blitz_options, tokenize_pgn,
    top_book_move, write_opening_training_book_pgn,
};
pub use training_formats::{FnsEntry, IniEndingEntry, normalize_fen, parse_endings_ini, parse_fns};
pub use repertoire::{
    DeckColor, PracticePosition, SyncDeckResult, build_from_tree, complete_opening_fen,
    create_tournament_initial_fen, is_answer_correct, sync_deck,
};
