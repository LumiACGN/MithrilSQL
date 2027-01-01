use std::path::Path;
use std::process::Command;

use tauri::State;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{ClearLocalDataResult, QueryHistoryEntry, WorkspaceDraftSnapshot};
use crate::state::AppState;

const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/LumiACGN/MithrilSQL/releases";
const IGNORED_UPDATE_KEY: &str = "ignored_update_version";

fn detect_distribution_mode_from_path(exe_path: &Path) -> &'static str {
    #[cfg(target_os = "windows")]
    {
        if exe_path
            .parent()
            .map(|dir| dir.join("uninstall.exe").is_file())
            .unwrap_or(false)
        {
            "installer"
        } else {
            "portable"
        }
    }
    #[cfg(target_os = "macos")]
    {
        let p = exe_path.to_string_lossy();
        if p.contains(".app/Contents/MacOS/") && !p.starts_with("/Volumes/") {
            "installer"
        } else {
            "portable"
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = exe_path;
        if std::env::var_os("APPIMAGE").is_some() {
            "installer"
        } else {
            "portable"
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = exe_path;
        "portable"
    }
}

fn validate_release_url(url: &str) -> AppResult<&str> {
    let trimmed = url.trim();
    if !trimmed.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Blocked URL outside official MithrilSQL GitHub Releases",
        ));
    }
    let has_unsafe = trimmed.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            || matches!(
                c,
                '"' | '\'' | ';' | '&' | '|' | '<' | '>' | '$' | '%' | '`'
            )
    });
    if has_unsafe {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Release URL contains unsafe characters",
        ));
    }
    Ok(trimmed)
}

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

#[tauri::command]
pub async fn get_distribution_mode() -> AppResult<String> {
    let exe_path = std::env::current_exe().map_err(|e| {
        AppError::new(ErrorCode::Internal, "Failed to resolve executable path")
            .with_detail(e.to_string())
    })?;
    Ok(detect_distribution_mode_from_path(&exe_path).to_string())
}

#[tauri::command]
pub async fn open_release_url(url: String) -> AppResult<()> {
    let clean = validate_release_url(&url)?;

    #[cfg(target_os = "windows")]
    let spawn_res = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", clean])
        .spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = Command::new("open").arg(clean).spawn();

    #[cfg(target_os = "linux")]
    let spawn_res = Command::new("xdg-open").arg(clean).spawn();

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let spawn_res: std::io::Result<std::process::Child> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Unsupported platform",
    ));

    spawn_res.map(|_| ()).map_err(|e| {
        AppError::new(ErrorCode::Internal, "Failed to open browser for release URL")
            .with_detail(e.to_string())
    })
}

#[tauri::command]
pub async fn get_ignored_update_version(state: State<'_, AppState>) -> AppResult<Option<String>> {
    state.sqlite.get_preference(IGNORED_UPDATE_KEY)
}

#[tauri::command]
pub async fn set_ignored_update_version(
    state: State<'_, AppState>,
    version: Option<String>,
) -> AppResult<()> {
    state
        .sqlite
        .set_preference(IGNORED_UPDATE_KEY, version.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_release_urls_strictly() {
        assert!(
            validate_release_url("https://github.com/LumiACGN/MithrilSQL/releases").is_ok()
        );
        assert!(validate_release_url(
            "https://github.com/LumiACGN/MithrilSQL/releases/tag/v0.6.0"
        )
        .is_ok());
        assert!(validate_release_url("https://evil.example.com/releases").is_err());
        assert!(validate_release_url("file:///C:/Windows/System32/cmd.exe").is_err());
        assert!(validate_release_url(
            "https://github.com/LumiACGN/MithrilSQL/releases/tag/v0.6.0&calc"
        )
        .is_err());
        assert!(validate_release_url(
            "https://github.com/LumiACGN/MithrilSQL/releases/tag/v0.6.0;rm"
        )
        .is_err());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn detects_windows_installer_vs_portable_from_uninstall_exe() {
        let dir = std::env::temp_dir().join(format!(
            "mithrilsql_dist_test_{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("mithrilsql.exe");
        std::fs::write(&exe, b"stub").unwrap();
        assert_eq!(detect_distribution_mode_from_path(&exe), "portable");

        std::fs::write(dir.join("uninstall.exe"), b"uninstaller").unwrap();
        assert_eq!(detect_distribution_mode_from_path(&exe), "installer");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
