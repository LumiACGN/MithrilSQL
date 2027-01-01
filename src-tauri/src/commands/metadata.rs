use tauri::{AppHandle, Emitter, State};

use crate::error::AppResult;
use crate::models::{DatabaseInfo, SchemaCacheSnapshot, TableInfo, TableSchema, TableStats};
use crate::state::AppState;

#[tauri::command]
pub async fn list_databases(
    state: State<'_, AppState>,
    connection_id: String,
    _force_refresh: Option<bool>,
) -> AppResult<Vec<DatabaseInfo>> {
    let engine = state.get_or_create_engine(&connection_id).await?;
    engine.list_databases().await
}

#[tauri::command]
pub async fn list_tables(
    state: State<'_, AppState>,
    connection_id: String,
    database: String,
    _force_refresh: Option<bool>,
) -> AppResult<Vec<TableInfo>> {
    let engine = state.get_or_create_engine(&connection_id).await?;
    engine.list_tables(&database).await
}

#[tauri::command]
pub async fn get_table_schema(
    state: State<'_, AppState>,
    connection_id: String,
    database: String,
    table: String,
) -> AppResult<TableSchema> {
    let engine = state.get_or_create_engine(&connection_id).await?;
    engine.get_table_schema(&database, &table).await
}

#[tauri::command]
pub async fn get_table_stats(
    state: State<'_, AppState>,
    connection_id: String,
    database: String,
    table: String,
) -> AppResult<TableStats> {
    let engine = state.get_or_create_engine(&connection_id).await?;
    engine.get_table_stats(&database, &table).await
}

#[tauri::command]
pub async fn get_schema_cache_snapshot(
    state: State<'_, AppState>,
    connection_id: String,
) -> AppResult<Option<SchemaCacheSnapshot>> {
    // 0ms local SQLite read from AppData\Local cache — never hits the network.
    state.schema_cache.get_schema_cache_snapshot(&connection_id)
}

#[tauri::command]
pub async fn refresh_schema_cache(
    app: AppHandle,
    state: State<'_, AppState>,
    connection_id: String,
    database: Option<String>,
) -> AppResult<()> {
    let engine = state.get_or_create_engine(&connection_id).await?;
    let target_db = database
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let fetched = engine
        .fetch_schema_snapshot(&connection_id, target_db)
        .await?;

    let saved = if let Some(db_name) = target_db {
        if let Some(db_snap) = fetched.databases.into_iter().find(|d| d.name == db_name) {
            state
                .schema_cache
                .merge_database_schema_cache(&connection_id, db_snap)?
        } else {
            state
                .schema_cache
                .merge_database_schema_cache(
                    &connection_id,
                    crate::models::CachedDatabaseSnapshot {
                        name: db_name.to_string(),
                        tables: Vec::new(),
                    },
                )?
        }
    } else {
        state.schema_cache.upsert_schema_cache_snapshot(&fetched)?;
        fetched
    };

    let _ = app.emit("schema:updated", &saved);
    Ok(())
}
