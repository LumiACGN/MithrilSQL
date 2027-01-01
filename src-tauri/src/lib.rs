pub mod codecs;
pub mod commands;
pub mod engines;
pub mod error;
pub mod export;
pub mod fs_scripts;
pub mod models;
pub mod state;
pub mod storage;
pub mod tunnel;

use std::time::Duration;

use tauri::{Manager, RunEvent};

use state::AppState;
use storage::{SchemaCacheStore, SqliteStore};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            #[cfg(desktop)]
            {
                commands::portable_update::cleanup_stale_portable_backup();
                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
            }

            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to resolve app data directory: {e}"))?;
            let app_local_data_dir = app
                .path()
                .app_local_data_dir()
                .map_err(|e| format!("Failed to resolve app local data directory: {e}"))?;

            // Durable user metadata & history -> AppData\Roaming\io.mithrilsql.desktop\mithrilsql.db
            let db_path = app_data_dir.join("mithrilsql.db");
            let sqlite = SqliteStore::open(&db_path)
                .map_err(|e| format!("Failed to initialize SQLite database: {e}"))?;

            // Rebuildable autocomplete schema cache -> AppData\Local\io.mithrilsql.desktop\schema_cache.db
            let cache_path = app_local_data_dir.join("schema_cache.db");
            let schema_cache = SchemaCacheStore::open(&cache_path)
                .map_err(|e| format!("Failed to initialize local schema cache: {e}"))?;

            // One-time migration: drain any legacy `schema_cache` rows out of Roaming DB
            if let Ok(legacy) = sqlite.drain_legacy_schema_cache() {
                for snap in legacy {
                    let _ = schema_cache.upsert_schema_cache_snapshot(&snap);
                }
            }

            let duckdb_temp_dir = app_local_data_dir.join("duckdb_tmp");
            app.manage(AppState::new(sqlite, schema_cache, duckdb_temp_dir));

            // Lightweight background idle connection & SSH tunnel reaper
            // (File DuckDB: 3 min TTL to release Windows locks; :memory: DuckDB: exempt; network: 15 min)
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(60));
                loop {
                    interval.tick().await;
                    let state = handle.state::<AppState>();
                    let _ = state.reap_idle_engines().await;
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Connections & Pools
            commands::connections::list_connections,
            commands::connections::save_connection,
            commands::connections::delete_connection,
            commands::connections::test_connection,
            commands::connections::disconnect_connection,
            commands::connections::disconnect_all_connections,
            commands::connections::reset_ssh_host_key,
            // Metadata & Schema Cache
            commands::metadata::list_databases,
            commands::metadata::list_tables,
            commands::metadata::get_table_schema,
            commands::metadata::get_table_stats,
            commands::metadata::get_schema_cache_snapshot,
            commands::metadata::refresh_schema_cache,
            // SQL Execution & Cancellation
            commands::query::execute_query,
            commands::query::browse_table_data,
            commands::query::estimate_table_rows,
            commands::query::explain_query,
            commands::query::cancel_query,
            // Local .sql Scripts
            commands::scripts::list_script_roots,
            commands::scripts::add_script_root,
            commands::scripts::remove_script_root,
            commands::scripts::list_script_tree,
            commands::scripts::read_script_file,
            commands::scripts::write_script_file,
            commands::scripts::create_script_entry,
            commands::scripts::rename_script_entry,
            commands::scripts::delete_script_entry,
            commands::scripts::bind_script_connection,
            // History & System
            commands::system::list_query_history,
            commands::system::clear_query_history,
            commands::system::load_workspace_drafts,
            commands::system::save_workspace_drafts,
            commands::system::clear_local_history_and_drafts,
            commands::system::get_process_memory_mb,
            commands::system::get_distribution_mode,
            commands::system::open_release_url,
            commands::system::get_ignored_update_version,
            commands::system::set_ignored_update_version,
            // Portable One-Click Self-Updater
            commands::portable_update::can_portable_self_update,
            commands::portable_update::install_portable_update,
            // Mithril Transmuter Codec Engine
            commands::codec::codec_transform,
            // Streaming Export
            commands::export::export_query_to_file,
            commands::export::write_text_export_file,
        ])
        .build(tauri::generate_context!())
        .expect("error while building MithrilSQL");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            tauri::async_runtime::block_on(state.shutdown_all());
        }
    });
}
