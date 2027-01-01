use std::path::Path;

use tauri::State;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::fs_scripts;
use crate::models::{ScriptBinding, ScriptNode, ScriptRoot};
use crate::state::AppState;

#[tauri::command]
pub async fn list_script_roots(state: State<'_, AppState>) -> AppResult<Vec<ScriptRoot>> {
    state.sqlite.list_script_roots()
}

#[tauri::command]
pub async fn add_script_root(
    state: State<'_, AppState>,
    path: String,
    name: Option<String>,
) -> AppResult<ScriptRoot> {
    let p = Path::new(path.trim());
    if !p.is_dir() {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Selected path is not an existing directory",
        ));
    }
    let canon = std::fs::canonicalize(p).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to resolve directory path")
            .with_detail(e.to_string())
    })?;
    let norm = fs_scripts::normalize_path_str(&canon);
    let display_name = name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            canon
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| norm.clone());

    let root = ScriptRoot {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        path: norm,
    };
    state.sqlite.add_script_root(&root)?;
    Ok(root)
}

#[tauri::command]
pub async fn remove_script_root(state: State<'_, AppState>, root_id: String) -> AppResult<()> {
    state.sqlite.remove_script_root(&root_id)
}

#[tauri::command]
pub async fn list_script_tree(state: State<'_, AppState>) -> AppResult<Vec<ScriptNode>> {
    let roots = state.sqlite.list_script_roots()?;
    let bindings = state.sqlite.list_script_bindings()?;
    Ok(fs_scripts::scan_script_tree(&roots, &bindings))
}

#[tauri::command]
pub async fn read_script_file(state: State<'_, AppState>, path: String) -> AppResult<String> {
    let roots = state.sqlite.list_script_roots()?;
    fs_scripts::read_file(&path, &roots)
}

#[tauri::command]
pub async fn write_script_file(
    state: State<'_, AppState>,
    path: String,
    content: String,
) -> AppResult<()> {
    let roots = state.sqlite.list_script_roots()?;
    fs_scripts::write_file(&path, &content, &roots)
}

#[tauri::command]
pub async fn create_script_entry(
    state: State<'_, AppState>,
    parent_dir: String,
    name: String,
    is_dir: bool,
) -> AppResult<ScriptNode> {
    let roots = state.sqlite.list_script_roots()?;
    fs_scripts::create_entry(&parent_dir, &name, is_dir, &roots)
}

#[tauri::command]
pub async fn rename_script_entry(
    state: State<'_, AppState>,
    old_path: String,
    new_name: String,
) -> AppResult<String> {
    let roots = state.sqlite.list_script_roots()?;
    let old_norm = fs_scripts::normalize_path_str(Path::new(&old_path));
    let new_norm = fs_scripts::rename_entry(&old_path, &new_name, &roots)?;
    let _ = state.sqlite.rename_script_bindings(&old_norm, &new_norm);
    Ok(new_norm)
}

#[tauri::command]
pub async fn delete_script_entry(state: State<'_, AppState>, path: String) -> AppResult<()> {
    let roots = state.sqlite.list_script_roots()?;
    let norm = fs_scripts::normalize_path_str(Path::new(&path));
    fs_scripts::delete_entry(&path, &roots)?;
    let _ = state.sqlite.delete_script_bindings(&norm);
    Ok(())
}

#[tauri::command]
pub async fn bind_script_connection(
    state: State<'_, AppState>,
    path: String,
    connection_id: String,
    database: Option<String>,
) -> AppResult<ScriptBinding> {
    let roots = state.sqlite.list_script_roots()?;
    let canon = fs_scripts::ensure_within_roots(Path::new(&path), &roots)?;
    fs_scripts::ensure_sql_file(&canon)?;
    let norm = fs_scripts::normalize_path_str(&canon);
    let binding = ScriptBinding {
        path: norm,
        connection_id,
        database: database.filter(|s| !s.trim().is_empty()),
    };
    state.sqlite.upsert_script_binding(&binding)?;
    Ok(binding)
}
