use tauri::State;

use crate::error::AppResult;
use crate::models::{ClearLocalDataResult, QueryHistoryEntry, WorkspaceDraftSnapshot};
use crate::state::AppState;

#[tauri::command]
pub async fn list_query_history(
    state: State<'_, AppState>,
    connection_id: Option<String>,
    limit: Option<usize>,
) -> AppResult<Vec<QueryHistoryEntry>> {
    state
        .sqlite
        .list_query_history(connection_id.as_deref(), limit.unwrap_or(100))
}

#[tauri::command]
pub async fn clear_query_history(
    state: State<'_, AppState>,
    connection_id: Option<String>,
) -> AppResult<()> {
    state.sqlite.clear_query_history(connection_id.as_deref())
}

#[tauri::command]
pub async fn load_workspace_drafts(
    state: State<'_, AppState>,
) -> AppResult<WorkspaceDraftSnapshot> {
    state.sqlite.load_workspace_drafts()
}

#[tauri::command]
pub async fn save_workspace_drafts(
    state: State<'_, AppState>,
    snapshot: WorkspaceDraftSnapshot,
) -> AppResult<()> {
    state.sqlite.save_workspace_drafts(&snapshot)
}

#[tauri::command]
pub async fn clear_local_history_and_drafts(
    state: State<'_, AppState>,
) -> AppResult<ClearLocalDataResult> {
    state.sqlite.clear_local_history_and_drafts()
}

#[tauri::command]
pub async fn get_process_memory_mb(state: State<'_, AppState>) -> AppResult<f64> {
    Ok(state.current_memory_mb())
}
