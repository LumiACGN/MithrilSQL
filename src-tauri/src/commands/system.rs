use tauri::State;

use crate::error::AppResult;
use crate::models::QueryHistoryEntry;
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
pub async fn get_process_memory_mb(state: State<'_, AppState>) -> AppResult<f64> {
    Ok(state.current_memory_mb())
}
