use std::ffi::OsString;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use futures_util::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::state::AppState;

const ALLOWED_RELEASE_PREFIX: &str = "https://github.com/LumiACGN/MithrilSQL/releases/";
const PORTABLE_PLATFORM_KEY: &str = "windows-x86_64-portable";
const MAX_PORTABLE_ZIP_BYTES: usize = 128 * 1024 * 1024;
const MAX_PORTABLE_EXE_BYTES: u64 = 128 * 1024 * 1024;
const PROGRESS_EVENT_NAME: &str = "portable-update:progress";
const PROGRESS_THROTTLE_MS: u128 = 150;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PortableUpdateProgress {
    phase: &'static str,
    downloaded_bytes: u64,
    total_bytes: u64,
}

fn backup_exe_path(exe_path: &Path) -> PathBuf {
    let mut name: OsString = exe_path
        .file_name()
        .map(OsString::from)
        .unwrap_or_else(|| OsString::from("mithrilsql.exe"));
    name.push(".old");
    exe_path.with_file_name(name)
}

/// Removes a leftover `<exe_name>.old` created by a previous portable self-update.
pub fn cleanup_stale_portable_backup() {
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    let old_path = backup_exe_path(&current_exe);
    if old_path.is_file() {
        let _ = std::fs::remove_file(old_path);
    }
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".mithrilsql_write_probe_{}", Uuid::new_v4()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn validate_portable_download_url(url: &str) -> AppResult<&str> {
    let trimmed = url.trim();
    if !trimmed.starts_with(ALLOWED_RELEASE_PREFIX) {
        return Err(AppError::new(
            ErrorCode::FsError,
            "已拦截非官方 GitHub Releases 的更新包地址",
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
            "更新包下载地址包含非法字符",
        ));
    }
    Ok(trimmed)
}

fn base64_to_string(b64: &str) -> AppResult<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("签名数据 Base64 解码失败: {e}")))?;
    String::from_utf8(bytes)
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("签名数据非有效 UTF-8: {e}")))
}

fn extract_trusted_comment_version(comment: &str) -> Option<&str> {
    comment
        .split_whitespace()
        .find_map(|tok| tok.strip_prefix("version:"))
}

fn verify_minisign_signature(
    data: &[u8],
    pubkey_b64: &str,
    sig_b64: &str,
    expected_version: &str,
) -> AppResult<()> {
    let pubkey_str = base64_to_string(pubkey_b64)?;
    let sig_str = base64_to_string(sig_b64)?;

    let public_key = minisign_verify::PublicKey::decode(&pubkey_str)
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("更新公钥解析失败: {e}")))?;
    let signature = minisign_verify::Signature::decode(&sig_str)
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("更新包签名解析失败: {e}")))?;

    public_key
        .verify(data, &signature, true)
        .map_err(|_| AppError::new(ErrorCode::Internal, "绿色版更新包 minisign 签名校验未通过，已中止升级"))?;

    if let Some(signed_ver) = extract_trusted_comment_version(signature.trusted_comment()) {
        let want = expected_version.trim().trim_start_matches(['v', 'V']);
        let got = signed_ver.trim().trim_start_matches(['v', 'V']);
        if !want.is_empty() && got != want {
            return Err(AppError::new(
                ErrorCode::Internal,
                format!("更新包签名版本不匹配（期望 {want}，实际 {got}）"),
            ));
        }
    }

    Ok(())
}

fn extract_portable_exe_from_zip(zip_bytes: &[u8]) -> AppResult<Vec<u8>> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("解压绿色版更新包失败: {e}")))?;

    let mut found: Option<Vec<u8>> = None;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| AppError::new(ErrorCode::Internal, format!("读取压缩包条目失败: {e}")))?;
        if !entry.is_file() {
            continue;
        }
        // Reject zip-slip / traversal entries automatically via enclosed_name().
        let Some(safe_path) = entry.enclosed_name() else {
            continue;
        };
        if safe_path.components().count() != 1 {
            continue;
        }
        let is_target_exe = safe_path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("mithrilsql.exe"))
            .unwrap_or(false);
        if !is_target_exe {
            continue;
        }
        if found.is_some() {
            return Err(AppError::new(
                ErrorCode::Internal,
                "更新包中存在多个 mithrilsql.exe，已拒绝安装",
            ));
        }
        if entry.size() > MAX_PORTABLE_EXE_BYTES {
            return Err(AppError::new(
                ErrorCode::Internal,
                "解压后的可执行文件超出安全大小上限",
            ));
        }

        let mut buf = Vec::with_capacity(entry.size().min(32 * 1024 * 1024) as usize);
        entry
            .take(MAX_PORTABLE_EXE_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| AppError::new(ErrorCode::Internal, format!("提取 mithrilsql.exe 失败: {e}")))?;
        if (buf.len() as u64) > MAX_PORTABLE_EXE_BYTES {
            return Err(AppError::new(
                ErrorCode::Internal,
                "解压后的可执行文件超出安全大小上限",
            ));
        }
        found = Some(buf);
    }

    found.ok_or_else(|| {
        AppError::new(
            ErrorCode::Internal,
            "绿色版更新包中未找到 mithrilsql.exe",
        )
    })
}

fn swap_executable_atomically(current_exe: &Path, staged_new_exe: &Path) -> AppResult<()> {
    let backup = backup_exe_path(current_exe);
    if backup.exists() {
        std::fs::remove_file(&backup).map_err(|e| {
            AppError::new(
                ErrorCode::FsError,
                format!("无法清理旧版本备份文件 {}: {e}", backup.display()),
            )
        })?;
    }

    std::fs::rename(current_exe, &backup).map_err(|e| {
        AppError::new(
            ErrorCode::FsError,
            format!("无法备份当前可执行文件: {e}"),
        )
    })?;

    if let Err(err) = std::fs::rename(staged_new_exe, current_exe) {
        // Best-effort rollback so the user is never left without an executable.
        let _ = std::fs::rename(&backup, current_exe);
        return Err(AppError::new(
            ErrorCode::FsError,
            format!("替换新版可执行文件失败，已回滚原版本: {err}"),
        ));
    }

    Ok(())
}

fn read_updater_config(app: &AppHandle) -> AppResult<(String, String)> {
    let updater_cfg = app
        .config()
        .plugins
        .0
        .get("updater")
        .ok_or_else(|| AppError::new(ErrorCode::Internal, "未找到 updater 插件配置"))?;

    let pubkey = updater_cfg
        .get("pubkey")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::new(ErrorCode::Internal, "未配置更新签名公钥"))?
        .to_string();

    let endpoint = updater_cfg
        .get("endpoints")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::new(ErrorCode::Internal, "未配置更新清单 endpoint"))?
        .to_string();

    Ok((pubkey, endpoint))
}

#[tauri::command]
pub async fn can_portable_self_update() -> AppResult<bool> {
    #[cfg(not(target_os = "windows"))]
    {
        return Ok(false);
    }
    #[cfg(target_os = "windows")]
    {
        let Ok(current_exe) = std::env::current_exe() else {
            return Ok(false);
        };
        let Some(exe_dir) = current_exe.parent() else {
            return Ok(false);
        };
        if exe_dir.join("uninstall.exe").is_file() {
            return Ok(false);
        }
        Ok(is_dir_writable(exe_dir))
    }
}

#[tauri::command]
pub async fn install_portable_update(
    app: AppHandle,
    state: State<'_, AppState>,
    target_version: String,
) -> AppResult<()> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, state, target_version);
        return Err(AppError::new(
            ErrorCode::NotImplemented,
            "原地更新仅支持 Windows 绿色版",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        let current_exe = std::env::current_exe().map_err(|e| {
            AppError::new(ErrorCode::FsError, "无法定位当前可执行文件路径")
                .with_detail(e.to_string())
        })?;
        let exe_dir = current_exe.parent().ok_or_else(|| {
            AppError::new(ErrorCode::FsError, "无法解析程序所在目录")
        })?;
        if exe_dir.join("uninstall.exe").is_file() {
            return Err(AppError::new(
                ErrorCode::FsError,
                "当前为安装版，请使用常规安装更新流程",
            ));
        }
        if !is_dir_writable(exe_dir) {
            return Err(AppError::new(
                ErrorCode::FsError,
                "程序所在目录不可写，请移动至普通目录或手动下载新版绿色包",
            ));
        }

        let (pubkey, endpoint) = read_updater_config(&app)?;
        let clean_endpoint = validate_portable_download_url(&endpoint)?.to_string();

        let manifest_client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(20))
            .user_agent(format!("MithrilSQL/{}", app.package_info().version))
            .build()
            .map_err(|e| AppError::new(ErrorCode::Internal, format!("创建 HTTP 客户端失败: {e}")))?;

        let manifest_bytes = manifest_client
            .get(&clean_endpoint)
            .send()
            .await
            .map_err(|e| {
                AppError::new(ErrorCode::ConnectionRefused, "无法获取 GitHub 更新清单")
                    .with_detail(e.to_string())
            })?
            .error_for_status()
            .map_err(|e| {
                AppError::new(ErrorCode::ConnectionRefused, "获取更新清单返回异常状态")
                    .with_detail(e.to_string())
            })?
            .bytes()
            .await
            .map_err(|e| {
                AppError::new(ErrorCode::ConnectionRefused, "读取更新清单失败")
                    .with_detail(e.to_string())
            })?;

        let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes).map_err(|e| {
            AppError::new(ErrorCode::Internal, format!("解析 latest.json 失败: {e}"))
        })?;

        let platform = manifest
            .get("platforms")
            .and_then(|p| p.get(PORTABLE_PLATFORM_KEY))
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    "当前版本未包含绿色版自动更新签名，请点击手动下载新版绿色包",
                )
            })?;

        let download_url = platform
            .get("url")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    "当前版本未包含绿色版自动更新签名，请点击手动下载新版绿色包",
                )
            })?;
        let signature = platform
            .get("signature")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::NotFound,
                    "当前版本未包含绿色版自动更新签名，请点击手动下载新版绿色包",
                )
            })?
            .to_string();

        let clean_download_url = validate_portable_download_url(download_url)?.to_string();

        let dl_client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(180))
            .user_agent(format!("MithrilSQL/{}", app.package_info().version))
            .build()
            .map_err(|e| AppError::new(ErrorCode::Internal, format!("创建下载客户端失败: {e}")))?;

        let resp = dl_client
            .get(&clean_download_url)
            .send()
            .await
            .map_err(|e| {
                AppError::new(ErrorCode::ConnectionRefused, "下载绿色版更新包失败")
                    .with_detail(e.to_string())
            })?
            .error_for_status()
            .map_err(|e| {
                AppError::new(ErrorCode::ConnectionRefused, "绿色版更新包下载返回异常状态")
                    .with_detail(e.to_string())
            })?;

        let total_bytes = resp.content_length().unwrap_or(0);
        if total_bytes > (MAX_PORTABLE_ZIP_BYTES as u64) {
            return Err(AppError::new(
                ErrorCode::Internal,
                "更新包体积超出安全上限，已中止下载",
            ));
        }

        let _ = app.emit(
            PROGRESS_EVENT_NAME,
            PortableUpdateProgress {
                phase: "downloading",
                downloaded_bytes: 0,
                total_bytes,
            },
        );

        let mut zip_bytes: Vec<u8> = Vec::with_capacity(
            (total_bytes as usize).min(32 * 1024 * 1024),
        );
        let mut stream = resp.bytes_stream();
        let mut last_emit = Instant::now();

        while let Some(chunk_res) = stream.next().await {
            let chunk = chunk_res.map_err(|e| {
                AppError::new(ErrorCode::ConnectionRefused, "下载绿色版更新包中断")
                    .with_detail(e.to_string())
            })?;
            if zip_bytes.len().saturating_add(chunk.len()) > MAX_PORTABLE_ZIP_BYTES {
                return Err(AppError::new(
                    ErrorCode::Internal,
                    "更新包体积超出安全上限，已中止下载",
                ));
            }
            zip_bytes.extend_from_slice(&chunk);

            if last_emit.elapsed().as_millis() >= PROGRESS_THROTTLE_MS {
                let _ = app.emit(
                    PROGRESS_EVENT_NAME,
                    PortableUpdateProgress {
                        phase: "downloading",
                        downloaded_bytes: zip_bytes.len() as u64,
                        total_bytes,
                    },
                );
                last_emit = Instant::now();
            }
        }

        let final_len = zip_bytes.len() as u64;
        let _ = app.emit(
            PROGRESS_EVENT_NAME,
            PortableUpdateProgress {
                phase: "verifying",
                downloaded_bytes: final_len,
                total_bytes: if total_bytes > 0 { total_bytes } else { final_len },
            },
        );

        let zip_bytes = tokio::task::spawn_blocking(move || -> AppResult<Vec<u8>> {
            verify_minisign_signature(&zip_bytes, &pubkey, &signature, &target_version)?;
            Ok(zip_bytes)
        })
        .await
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("验签任务异常: {e}")))??;

        let _ = app.emit(
            PROGRESS_EVENT_NAME,
            PortableUpdateProgress {
                phase: "installing",
                downloaded_bytes: final_len,
                total_bytes: if total_bytes > 0 { total_bytes } else { final_len },
            },
        );

        let staged_new_exe = exe_dir.join(format!("mithrilsql.exe.new.{}", Uuid::new_v4()));
        let staged_clone = staged_new_exe.clone();
        tokio::task::spawn_blocking(move || -> AppResult<()> {
            let exe_bytes = extract_portable_exe_from_zip(&zip_bytes)?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&staged_clone)
                .map_err(|e| {
                    AppError::new(ErrorCode::FsError, format!("创建临时更新文件失败: {e}"))
                })?;
            if let Err(e) = file.write_all(&exe_bytes).and_then(|_| file.sync_all()) {
                drop(file);
                let _ = std::fs::remove_file(&staged_clone);
                return Err(AppError::new(
                    ErrorCode::FsError,
                    format!("写入新版可执行文件失败: {e}"),
                ));
            }
            Ok(())
        })
        .await
        .map_err(|e| AppError::new(ErrorCode::Internal, format!("解压任务异常: {e}")))??;

        // Release DB pools and DuckDB file locks before swapping executables.
        state.shutdown_all().await;

        if let Err(err) = swap_executable_atomically(&current_exe, &staged_new_exe) {
            let _ = std::fs::remove_file(&staged_new_exe);
            return Err(err);
        }

        let spawn_res = std::process::Command::new(&current_exe).spawn();
        if let Err(e) = spawn_res {
            return Err(AppError::new(
                ErrorCode::Internal,
                format!("新版已替换成功，但自动重启失败，请手动启动 MithrilSQL: {e}"),
            ));
        }

        app.exit(0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            for (name, bytes) in entries {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(bytes).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn extracts_only_mithrilsql_exe_and_ignores_zip_slip() {
        let zip_bytes = build_zip(&[
            ("../evil.exe", b"bad"),
            ("nested/mithrilsql.exe", b"nested"),
            ("README.txt", b"hello"),
            ("MithrilSQL.exe", b"MZ_REAL_BINARY"),
        ]);
        let extracted = extract_portable_exe_from_zip(&zip_bytes).unwrap();
        assert_eq!(extracted, b"MZ_REAL_BINARY");

        let empty_zip = build_zip(&[("../evil.exe", b"bad"), ("nested/mithrilsql.exe", b"nested")]);
        assert!(extract_portable_exe_from_zip(&empty_zip).is_err());
    }

    #[test]
    fn atomic_swap_replaces_exe_and_leaves_clean_old_backup() {
        let dir = std::env::temp_dir().join(format!("mithrilsql_swap_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();

        let current = dir.join("mithrilsql.exe");
        let staged = dir.join("mithrilsql.exe.new.test");
        std::fs::write(&current, b"OLD_VERSION").unwrap();
        std::fs::write(&staged, b"NEW_VERSION").unwrap();

        swap_executable_atomically(&current, &staged).unwrap();

        assert_eq!(std::fs::read(&current).unwrap(), b"NEW_VERSION");
        assert_eq!(std::fs::read(backup_exe_path(&current)).unwrap(), b"OLD_VERSION");
        assert!(!staged.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_invalid_signature_and_bad_url() {
        assert!(validate_portable_download_url(
            "https://github.com/LumiACGN/MithrilSQL/releases/download/v0.6.3/MithrilSQL_0.6.3_windows_x64_portable.zip"
        )
        .is_ok());
        assert!(validate_portable_download_url("https://evil.example.com/mithrilsql.zip").is_err());
        assert!(validate_portable_download_url(
            "https://github.com/LumiACGN/MithrilSQL/releases/download/v0.6.3/a.zip;calc"
        )
        .is_err());

        let pubkey = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDkxQzkxOUIzMzg0OTUwRDkKUldUWlVFazRzeG5Ka1Q1SFpUc2lUR04zajZ0T0JwOTI4eEZrcnNVVzJadGd2ZDdOQzJQQS9xRXYK";
        let bad_sig = base64::engine::general_purpose::STANDARD.encode("not-a-valid-signature");
        assert!(verify_minisign_signature(b"payload", pubkey, &bad_sig, "0.6.3").is_err());
    }
}
