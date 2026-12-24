#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
// The big json! outputs in the insights aggregations expand deeply.
#![recursion_limit = "256"]

mod analysis_projects;
mod chess;
mod coach;
mod db;
mod engine;
mod error;
mod game;
mod gaviota;
mod insights;
mod insights_dataset;
mod simulation;
mod vision;

mod fs;
#[cfg(target_os = "linux")]
mod linux_app;
mod lexer;
mod lucas_formulas;
mod oauth;
mod opening;
mod pgn;
mod progress;
mod puzzle;
mod sound;
mod updater;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chess::{
    deep_analyze, set_deep_steering, BestMovesPayload, DeepAnalysisNodeEvent, EngineProcess,
};
use dashmap::DashMap;
use db::{
    convert_legacy_database, convert_pgn, import_lucas_databases, migrate_database_schema,
    DatabaseProgress,
};
use derivative::Derivative;
use game::GameManager;
use progress::{clear_progress, get_progress, ProgressEvent, ProgressStore};

use log::LevelFilter;
use oauth::AuthState;
#[cfg(debug_assertions)]
use specta_typescript::{BigIntExportBehavior, Typescript};
use sysinfo::SystemExt;
use tauri::{Emitter, Manager, Window};
use tauri_plugin_log::{Target, TargetKind};

use crate::chess::{
    analyze_game, cancel_analysis, get_engine_config, get_engine_logs, kill_all_engine_processes,
    kill_engine, kill_engines, stop_engine,
};
use crate::db::{
    compact_database, delete_database, delete_db_game, delete_empty_games, export_to_pgn,
    get_player, get_players_game_info, get_tournaments, search_position,
};
use crate::game::{
    abort_game, get_game_engine_logs, get_game_state, make_game_move, resign_game, start_game,
    take_back_game_move, offer_draw, pause_game, ClockUpdateEvent, GameMoveEvent, GameOverEvent,
};

use crate::analysis_projects::{
    append_evaluations, create_project, delete_project, list_projects, query_position,
};
use crate::fs::set_file_as_executable;
use crate::lexer::lex_pgn;
use crate::oauth::authenticate;
use crate::pgn::{count_pgn_games, delete_game, read_games, write_game};
use crate::puzzle::{
    delete_puzzle_database, get_puzzle, get_puzzle_db_info, get_puzzle_themes,
    get_themes_for_puzzle,
};
use crate::simulation::{cancel_simulation, run_simulation, SimulationUpdateEvent};
use crate::sound::get_sound_server_port;
use crate::{
    chess::{get_best_moves, probe_engine_variant},
    coach::analyze_all_moves,
    db::{
        delete_duplicated_games, edit_db_info, get_db_info, get_games, get_players, merge_players,
        write_db_game,
    },
    fs::{download_file, file_exists, get_file_metadata},
    opening::{
        get_opening_from_fen, get_opening_from_fens, get_opening_from_name, search_opening_name,
    },
};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Derivative)]
#[derivative(Default)]
pub struct AppState {
    duckdb_connection_pool:
        DashMap<String, Option<Arc<r2d2::Pool<duckdb::DuckdbConnectionManager>>>>,
    player_catalogs: DashMap<String, Arc<Mutex<Option<duckdb::Connection>>>>,
    aixchess_extension_path: Mutex<Option<PathBuf>>,
    position_caches: DashMap<String, Arc<Mutex<db::PositionCache>>>,
    pgn_offsets: DashMap<String, Vec<u64>>,

    engine_processes:
        Arc<DashMap<(String, String), Arc<tokio::sync::Mutex<EngineProcess>>>>,
    analysis_cancel_flags: DashMap<String, Arc<AtomicBool>>,
    /// Mid-run steering for Deep Analysis, keyed by run id.
    deep_ignored: DashMap<String, Vec<String>>,
    deep_forced: DashMap<String, Vec<String>>,
    auth: AuthState,
    game_manager: GameManager,
    progress_state: ProgressStore,
    simulations: DashMap<String, Arc<simulation::SimulationHandle>>,
}

#[tauri::command]
#[specta::specta]
async fn close_splashscreen(window: Window) -> Result<(), String> {
    window
        .get_webview_window("main")
        .expect("no window labeled 'main' found")
        .show()
        .unwrap();
    Ok(())
}

#[derive(serde::Serialize, specta::Type)]
pub struct GpuCapability {
    has_gpu: bool,
    nvidia: bool,
    metal: bool,
}

#[tauri::command]
#[specta::specta]
fn detect_gpu_capability() -> GpuCapability {
    #[cfg(target_os = "macos")]
    {
        return GpuCapability {
            has_gpu: true,
            nvidia: false,
            metal: true,
        };
    }
    #[cfg(target_os = "windows")]
    {
        let nvidia = std::process::Command::new("nvidia-smi")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        // Most Windows targets have a DirectX-capable GPU; ONNX-DML works broadly.
        return GpuCapability {
            has_gpu: true,
            nvidia,
            metal: false,
        };
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let nvidia = std::path::Path::new("/dev/nvidiactl").exists()
            || std::process::Command::new("nvidia-smi")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        let has_render = std::path::Path::new("/dev/dri").exists();
        GpuCapability {
            has_gpu: nvidia || has_render,
            nvidia,
            metal: false,
        }
    }
}

pub fn file_from_args(args: &[String], cwd: &str) -> Option<String> {
    let mut args = args.iter().skip(1);
    let first = args.next()?;
    let file = if first == "--" {
        args.next()?
    } else if first.starts_with('-') {
        return None;
    } else {
        first
    };
    if args.next().is_some() || file.to_ascii_lowercase().starts_with("chess:") {
        return None;
    }
    Some(
        std::path::Path::new(cwd)
            .join(file)
            .to_string_lossy()
            .into_owned(),
    )
}

fn main() {
    #[cfg(target_os = "linux")]
    linux_app::configure();

    let specta_builder = tauri_specta::Builder::new()
        .commands(tauri_specta::collect_commands!(
            close_splashscreen,
            vision::recognize_chess_image,
            get_best_moves,
            probe_engine_variant,
            analyze_game,
            deep_analyze,
            cancel_analysis,
            set_deep_steering,
            list_projects,
            create_project,
            delete_project,
            query_position,
            append_evaluations,
            stop_engine,
            kill_engine,
            kill_engines,
            kill_all_engine_processes,
            get_engine_logs,
            analyze_all_moves,
            memory_size,
            detect_gpu_capability,
            get_puzzle,
            search_opening_name,
            get_opening_from_fen,
            get_opening_from_fens,
            get_opening_from_name,
            get_players_game_info,
            get_engine_config,
            file_exists,
            get_file_metadata,
            merge_players,
            convert_pgn,
            convert_legacy_database,
            migrate_database_schema,
            import_lucas_databases,
            get_player,
            count_pgn_games,
            read_games,
            lex_pgn,
            is_bmi2_compatible,
            delete_game,
            delete_duplicated_games,
            delete_empty_games,
            compact_database,
            set_file_as_executable,
            edit_db_info,
            delete_db_game,
            write_db_game,
            delete_database,
            export_to_pgn,
            db::collection::collection_ids,
            db::collection::export_collection,
            db::collection::copy_collection,
            db::collection::delete_collection,
            authenticate,
            write_game,
            download_file,
            get_tournaments,
            get_db_info,
            get_games,
            search_position,
            get_players,
            get_puzzle_db_info,
            get_puzzle_themes,
            get_themes_for_puzzle,
            delete_puzzle_database,
            start_game,
            get_game_state,
            make_game_move,
            take_back_game_move,
            offer_draw,
            resign_game,
            abort_game,
            pause_game,
            get_game_engine_logs,
            get_progress,
            clear_progress,
            get_sound_server_port,
            run_simulation,
            insights::parse_insight_games,
            insights_dataset::compute_insights,
            lucas_formulas::compute_lucas_metrics,
            cancel_simulation,
            gaviota::probe_gaviota,
            updater::update_channel
        ))
        .events(tauri_specta::collect_events!(
            BestMovesPayload,
            DatabaseProgress,
            ProgressEvent,
            DeepAnalysisNodeEvent,
            GameMoveEvent,
            ClockUpdateEvent,
            GameOverEvent,
            SimulationUpdateEvent
        ));

    #[cfg(debug_assertions)]
    specta_builder
        .export(
            Typescript::default().bigint(BigIntExportBehavior::BigInt),
            "../src/bindings/generated.ts",
        )
        .expect("Failed to export types");

    #[cfg(debug_assertions)]
    let log_targets = [TargetKind::Stdout, TargetKind::Webview];

    #[cfg(not(debug_assertions))]
    let log_targets = [
        TargetKind::Stdout,
        TargetKind::LogDir {
            file_name: Some(String::from("chess.log")),
        },
    ];

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(file) = file_from_args(&args, &cwd) {
                if let Err(err) = app.emit_to("main", "open-cli-file", file) {
                    log::error!("Failed to forward command-line file: {err}");
                }
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        // Don't restore visibility, decorations, or fullscreen: the window stays
        // hidden until the frontend renders (close_splashscreen), decorations
        // are driven by tauri.conf.json + the user's titlebar setting (avoids
        // stale native titlebars on KDE/Wayland), and fullscreen starts fresh.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        & !tauri_plugin_window_state::StateFlags::VISIBLE
                        & !tauri_plugin_window_state::StateFlags::DECORATIONS
                        & !tauri_plugin_window_state::StateFlags::FULLSCREEN,
                )
                .build(),
        )
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_log::Builder::default()
                .targets(log_targets.map(Target::new))
                .level(LevelFilter::Info)
                .build(),
        )
        .invoke_handler(specta_builder.invoke_handler())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_os::init())
        .manage(AppState::default())
        .setup(move |app| {
            log::info!("Setting up application");

            // Parse the opening table while the window is still loading.
            let _ = std::thread::spawn(opening::warm_openings);

            let resource_dir = app
                .path()
                .resource_dir()
                .expect("failed to resolve application resource directory");
            let aixchess_extension_path = resource_dir.join("aixchess.duckdb_extension");
            // linuxdeploy rewrites ELF files under usr/lib, disturbing DuckDB's footer.
            #[cfg(target_os = "linux")]
            let aixchess_extension_path = if aixchess_extension_path.is_file() {
                aixchess_extension_path
            } else {
                resource_dir.join("../../libexec/chess/aixchess.duckdb_extension")
            };
            let state = app.state::<AppState>();
            *state
                .aixchess_extension_path
                .lock()
                .expect("aixchess extension path mutex poisoned") = Some(aixchess_extension_path);

            // Keep the bundled opening book in the app data dir, like engines and databases.
            if let Ok(data_dir) = app.path().app_data_dir() {
                let openings_dir = data_dir.join("openings");
                let book_path = openings_dir.join("opening-training-book.pgn");
                // shortcut: an existing copy is kept, so a newer bundled book only lands on fresh installs.
                if !book_path.is_file() {
                    if let Err(err) = std::fs::create_dir_all(&openings_dir).and_then(|_| {
                        std::fs::copy(
                            resource_dir.join("openings/opening-training-book.pgn"),
                            &book_path,
                        )
                    }) {
                        log::warn!("Failed to install default opening book: {err}");
                    }
                }

                install_bundled_engines(&data_dir, &resource_dir);
            }

            #[cfg(any(target_os = "linux", windows))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;

                if let Err(err) = app.deep_link().register_all() {
                    log::warn!("Failed to register deep-link protocols: {err}");
                }
            }

            // #[cfg(any(windows, target_os = "macos"))]
            // set_shadow(&app.get_webview_window("main").unwrap(), true).unwrap();

            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_decorations(true);
            }

            specta_builder.mount_events(app);

            #[cfg(target_os = "linux")]
            {
                let sound_dir = app
                    .path()
                    .resolve("sound", tauri::path::BaseDirectory::Resource)
                    .expect("failed to resolve sound resource directory");
                let port = sound::start_sound_server(sound_dir);
                app.manage(sound::SoundServerPort(port));
            }
            #[cfg(not(target_os = "linux"))]
            app.manage(sound::SoundServerPort(0));

            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_cli::init())?;

            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;

            log::info!("Finished rust initialization");

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) {
                // Stop analyses first, then kill every engine by pid: an engine
                // busy in a search holds its process lock, so locking it here
                // would let it outlive the app.
                let state = app.state::<AppState>();
                for flag in state.analysis_cancel_flags.iter() {
                    flag.value().store(true, Ordering::SeqCst);
                }
                engine::kill_all_engines();
            }
        });
}

#[tauri::command]
#[specta::specta]
fn is_bmi2_compatible() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if is_x86_feature_detected!("bmi2") {
        return true;
    }
    false
}

#[tauri::command]
#[specta::specta]
fn memory_size() -> u32 {
    let total_bytes = sysinfo::System::new_all().total_memory();
    (total_bytes / 1024 / 1024) as u32
}

fn copy_file_if_changed(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> std::io::Result<()> {
    if let (Ok(src), Ok(dst)) = (std::fs::metadata(source), std::fs::metadata(destination)) {
        if src.len() == dst.len()
            && matches!(
                (src.modified().ok(), dst.modified().ok()),
                (Some(src_time), Some(dst_time)) if dst_time >= src_time
            )
        {
            return Ok(());
        }
    }
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(source, destination)?;
    Ok(())
}

/// Copies the engines shipped as app resources into the user's engines directory
/// and seeds the engine list, so a fresh install can analyse and play right away.
/// Existing engine dirs are merged so newly bundled weights/libraries reach upgrades.
fn copy_engine_dir(
    source: &std::path::Path,
    target: &std::path::Path,
) -> std::io::Result<()> {
    std::fs::create_dir_all(target)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let destination = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_engine_dir(&entry.path(), &destination)?;
        } else {
            copy_file_if_changed(&entry.path(), &destination)?;
        }
    }
    Ok(())
}

fn install_bundled_engines(data_dir: &std::path::Path, resource_dir: &std::path::Path) {
    let os = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    let engines_dir = data_dir.join("engines");
    let bundled_dir = resource_dir.join("engines");
    let manifest: serde_json::Value = match std::fs::read_to_string(bundled_dir.join("catalog.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
    {
        Some(manifest) => manifest,
        None => {
            log::warn!("Bundled engine catalog is missing or unreadable");
            return;
        }
    };

    let mut installed = Vec::new();
    for engine in manifest["engines"].as_array().into_iter().flatten() {
        let platform = &engine["platforms"][os];
        let (Some(dir), Some(binary)) = (platform["dir"].as_str(), platform["binary"].as_str())
        else {
            continue;
        };
        let target_dir = engines_dir.join(dir);
        let target = target_dir.join(binary);
        let source_dir = bundled_dir.join(dir);
        if source_dir.is_dir() {
            if let Err(err) = copy_engine_dir(&source_dir, &target_dir) {
                log::warn!("Failed to install bundled engine {dir}: {err}");
                continue;
            }
        } else if !target.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Err(err) =
                std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))
            {
                log::warn!("Failed to make bundled engine {dir} executable: {err}");
            }
        }
        let id = engine["id"].as_str().unwrap_or(dir);
        let name = engine["name"].as_str().unwrap_or(dir);
        let elo = engine["rating"].as_u64().unwrap_or(0);
        installed.push((id, name, elo, target));
    }

    // shortcut: an existing engine list is kept, so the user's removals stay removed;
    // only a missing or empty list is seeded.
    let engines_json = engines_dir.join("engines.json");
    if installed.is_empty() {
        return;
    }
    if let Ok(existing) = std::fs::read_to_string(&engines_json) {
        if existing.trim() != "[]" {
            return;
        }
    }

    let mut entries = Vec::new();
    for &(id, name, elo, ref path) in &installed {
        let mut settings = vec![serde_json::json!({ "name": "Threads", "value": 1 })];
        // lc0 (including Maia) has no Hash option; sending it logs an unknown-option error.
        if id != "lc0-cpu" && id != "lc0-gpu" && id != "maia" {
            settings.push(serde_json::json!({ "name": "Hash", "value": 16 }));
        }
        settings.push(serde_json::json!({ "name": "MultiPV", "value": 1 }));
        if id == "fairy-stockfish" {
            settings.push(serde_json::json!({ "name": "UCI_Variant", "value": "chess" }));
        }
        if id == "maia" {
            settings.push(serde_json::json!({ "name": "WeightsFile", "value": "maia-1800.pb.gz" }));
        }
        entries.push(serde_json::json!({
            "type": "local",
            "id": format!("bundled-{id}"),
            "name": name,
            "version": "",
            "path": path.to_string_lossy(),
            "elo": elo,
            "loaded": true,
            "go": { "t": "Infinite" },
            "settings": settings,
        }));
    }

    match serde_json::to_vec_pretty(&entries) {
        Ok(json) => {
            if let Err(err) = std::fs::write(&engines_json, json) {
                log::warn!("Failed to seed the default engine list: {err}");
            }
        }
        Err(err) => log::warn!("Failed to serialize the default engine list: {err}"),
    }
}

#[cfg(test)]
mod engine_copy_tests {
    use super::copy_engine_dir;

    #[test]
    fn copy_engine_dir_merges_missing_and_changed_files() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(source.path().join("lc0")).unwrap();
        std::fs::write(source.path().join("lc0/lc0"), b"v1").unwrap();
        std::fs::write(source.path().join("lc0/net.pb.gz"), b"weights").unwrap();

        copy_engine_dir(&source.path().join("lc0"), &target.path().join("lc0")).unwrap();
        assert_eq!(
            std::fs::read(target.path().join("lc0/net.pb.gz")).unwrap(),
            b"weights"
        );

        // Existing installs pick up new weights and changed binaries without losing files.
        std::fs::write(source.path().join("lc0/lc0"), b"binary-v2").unwrap();
        std::fs::remove_file(target.path().join("lc0/net.pb.gz")).unwrap();
        copy_engine_dir(&source.path().join("lc0"), &target.path().join("lc0")).unwrap();
        assert_eq!(
            std::fs::read(target.path().join("lc0/lc0")).unwrap(),
            b"binary-v2"
        );
        assert_eq!(
            std::fs::read(target.path().join("lc0/net.pb.gz")).unwrap(),
            b"weights"
        );
    }
}
