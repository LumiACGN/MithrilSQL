use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{ScriptBinding, ScriptNode, ScriptNodeKind, ScriptRoot};

const MAX_SCAN_DEPTH: usize = 12;
const MAX_SCRIPT_FILE_BYTES: u64 = 10 * 1024 * 1024;
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".idea", ".vscode"];

/// Normalizes a filesystem path to a consistent forward-slash string for
/// cross-platform binding lookups (strips Windows `\\?\` verbatim prefix).
pub fn normalize_path_str(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = raw.strip_prefix("//?/UNC/") {
        format!("//{stripped}")
    } else if let Some(stripped) = raw.strip_prefix("//?/") {
        stripped.to_string()
    } else {
        raw.trim_end_matches('/').to_string()
    }
}

fn validate_entry_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(AppError::new(
            ErrorCode::FsError,
            format!("Invalid file or folder name: '{name}'"),
        ));
    }
    Ok(trimmed.to_string())
}

fn canonical_roots(roots: &[ScriptRoot]) -> Vec<PathBuf> {
    roots
        .iter()
        .filter_map(|r| fs::canonicalize(&r.path).ok())
        .collect()
}

/// Ensures an existing path resolves strictly inside at least one registered root.
pub fn ensure_within_roots(path: &Path, roots: &[ScriptRoot]) -> AppResult<PathBuf> {
    let canon = fs::canonicalize(path).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Path does not exist or cannot be accessed")
            .with_detail(e.to_string())
    })?;
    let allowed = canonical_roots(roots);
    if allowed.iter().any(|root| canon.starts_with(root)) {
        Ok(canon)
    } else {
        Err(AppError::new(
            ErrorCode::FsError,
            "Access denied: path is outside registered script directories",
        ))
    }
}

pub fn scan_script_tree(
    roots: &[ScriptRoot],
    bindings: &HashMap<String, ScriptBinding>,
) -> Vec<ScriptNode> {
    roots
        .iter()
        .map(|root| {
            let root_path = Path::new(&root.path);
            let children = if root_path.is_dir() {
                scan_dir(root_path, bindings, 0)
            } else {
                Vec::new()
            };
            ScriptNode {
                name: root.name.clone(),
                path: normalize_path_str(root_path),
                kind: ScriptNodeKind::Directory,
                binding: None,
                children,
            }
        })
        .collect()
}

fn scan_dir(
    dir: &Path,
    bindings: &HashMap<String, ScriptBinding>,
    depth: usize,
) -> Vec<ScriptNode> {
    if depth >= MAX_SCAN_DEPTH {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();

        if path.is_dir() {
            if SKIP_DIRS.iter().any(|skip| skip.eq_ignore_ascii_case(&file_name)) {
                continue;
            }
            let children = scan_dir(&path, bindings, depth + 1);
            nodes.push(ScriptNode {
                name: file_name,
                path: normalize_path_str(&path),
                kind: ScriptNodeKind::Directory,
                binding: None,
                children,
            });
        } else if path.is_file() {
            let is_sql = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("sql"))
                .unwrap_or(false);
            if !is_sql {
                continue;
            }
            let norm = normalize_path_str(&path);
            nodes.push(ScriptNode {
                name: file_name,
                path: norm.clone(),
                kind: ScriptNodeKind::File,
                binding: bindings.get(&norm).cloned(),
                children: Vec::new(),
            });
        }
    }

    nodes.sort_by(|a, b| {
        let dir_ord = match (a.kind, b.kind) {
            (ScriptNodeKind::Directory, ScriptNodeKind::File) => std::cmp::Ordering::Less,
            (ScriptNodeKind::File, ScriptNodeKind::Directory) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        };
        dir_ord.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    nodes
}

/// Ensures a canonicalized path is a regular `.sql` file (prevents reading/writing
/// `.env`, `.git/config`, keys, or other non-SQL files inside a mounted folder).
pub fn ensure_sql_file(path: &Path) -> AppResult<()> {
    if !path.is_file() {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Access denied: target path is not a regular file",
        ));
    }
    let is_sql = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("sql"))
        .unwrap_or(false);
    if !is_sql {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Access denied: only .sql files are allowed in the script workspace",
        ));
    }
    Ok(())
}

fn is_protected_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|name| SKIP_DIRS.iter().any(|skip| skip.eq_ignore_ascii_case(name)))
        .unwrap_or(false)
}

pub fn read_file(path: &str, roots: &[ScriptRoot]) -> AppResult<String> {
    let valid = ensure_within_roots(Path::new(path), roots)?;
    ensure_sql_file(&valid)?;
    let meta = fs::metadata(&valid).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to inspect SQL script file")
            .with_detail(e.to_string())
    })?;
    if meta.len() > MAX_SCRIPT_FILE_BYTES {
        return Err(AppError::new(
            ErrorCode::FsError,
            format!(
                "SQL script exceeds maximum allowed size ({} MiB)",
                MAX_SCRIPT_FILE_BYTES / (1024 * 1024)
            ),
        ));
    }
    fs::read_to_string(&valid).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to read SQL script file")
            .with_detail(e.to_string())
    })
}

pub fn write_file(path: &str, content: &str, roots: &[ScriptRoot]) -> AppResult<()> {
    if content.len() as u64 > MAX_SCRIPT_FILE_BYTES {
        return Err(AppError::new(
            ErrorCode::FsError,
            format!(
                "SQL script content exceeds maximum allowed size ({} MiB)",
                MAX_SCRIPT_FILE_BYTES / (1024 * 1024)
            ),
        ));
    }
    let valid = ensure_within_roots(Path::new(path), roots)?;
    ensure_sql_file(&valid)?;
    fs::write(&valid, content).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to write SQL script file")
            .with_detail(e.to_string())
    })
}

pub fn create_entry(
    parent_dir: &str,
    name: &str,
    is_dir: bool,
    roots: &[ScriptRoot],
) -> AppResult<ScriptNode> {
    let parent = ensure_within_roots(Path::new(parent_dir), roots)?;
    if !parent.is_dir() {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Target parent path is not a directory",
        ));
    }

    let mut clean_name = validate_entry_name(name)?;
    if !is_dir && !clean_name.to_lowercase().ends_with(".sql") {
        clean_name.push_str(".sql");
    }

    let target = parent.join(&clean_name);
    if target.exists() {
        return Err(AppError::new(
            ErrorCode::FsError,
            format!("'{clean_name}' already exists"),
        ));
    }

    if is_dir {
        fs::create_dir(&target).map_err(|e| {
            AppError::new(ErrorCode::FsError, "Failed to create directory")
                .with_detail(e.to_string())
        })?;
    } else {
        fs::write(&target, "").map_err(|e| {
            AppError::new(ErrorCode::FsError, "Failed to create SQL file")
                .with_detail(e.to_string())
        })?;
    }

    Ok(ScriptNode {
        name: clean_name,
        path: normalize_path_str(&target),
        kind: if is_dir {
            ScriptNodeKind::Directory
        } else {
            ScriptNodeKind::File
        },
        binding: None,
        children: Vec::new(),
    })
}

pub fn rename_entry(old_path: &str, new_name: &str, roots: &[ScriptRoot]) -> AppResult<String> {
    let valid_old = ensure_within_roots(Path::new(old_path), roots)?;
    let is_dir = valid_old.is_dir();
    if is_dir {
        if is_protected_dir(&valid_old) {
            return Err(AppError::new(
                ErrorCode::FsError,
                "Access denied: cannot rename a protected directory",
            ));
        }
    } else {
        ensure_sql_file(&valid_old)?;
    }
    let mut clean_name = validate_entry_name(new_name)?;
    if !is_dir && !clean_name.to_lowercase().ends_with(".sql") {
        clean_name.push_str(".sql");
    }

    let Some(parent) = valid_old.parent() else {
        return Err(AppError::new(ErrorCode::FsError, "Cannot rename root path"));
    };
    let target = parent.join(&clean_name);
    if target.exists() && target != valid_old {
        return Err(AppError::new(
            ErrorCode::FsError,
            format!("'{clean_name}' already exists"),
        ));
    }

    fs::rename(&valid_old, &target).map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to rename entry").with_detail(e.to_string())
    })?;
    Ok(normalize_path_str(&target))
}

pub fn delete_entry(path: &str, roots: &[ScriptRoot]) -> AppResult<()> {
    let valid = ensure_within_roots(Path::new(path), roots)?;
    let allowed = canonical_roots(roots);
    if allowed.iter().any(|r| r == &valid) {
        return Err(AppError::new(
            ErrorCode::FsError,
            "Cannot delete a mounted root directory; unmount it instead",
        ));
    }
    if valid.is_dir() {
        if is_protected_dir(&valid) {
            return Err(AppError::new(
                ErrorCode::FsError,
                "Access denied: cannot delete a protected directory",
            ));
        }
    } else {
        ensure_sql_file(&valid)?;
    }

    let res = if valid.is_dir() {
        fs::remove_dir_all(&valid)
    } else {
        fs::remove_file(&valid)
    };
    res.map_err(|e| {
        AppError::new(ErrorCode::FsError, "Failed to delete entry").with_detail(e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn make_temp_root() -> (PathBuf, ScriptRoot) {
        let dir = std::env::temp_dir().join(format!("mithrilsql-fs-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let root = ScriptRoot {
            id: "test-root".to_string(),
            name: "scripts".to_string(),
            path: normalize_path_str(&dir),
        };
        (dir, root)
    }

    #[test]
    fn scan_skips_git_and_non_sql_files() {
        let (dir, root) = make_temp_root();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/config.sql"), "ignored").unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();
        fs::write(dir.join("query.sql"), "SELECT 1;").unwrap();
        fs::create_dir_all(dir.join("bi")).unwrap();
        fs::write(dir.join("bi/report.SQL"), "SELECT 2;").unwrap();

        let tree = scan_script_tree(&[root], &HashMap::new());
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].children.len(), 2); // bi/ first, then query.sql
        assert_eq!(tree[0].children[0].name, "bi");
        assert_eq!(tree[0].children[0].children[0].name, "report.SQL");
        assert_eq!(tree[0].children[1].name, "query.sql");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn crud_and_boundary_security() {
        let (dir, root) = make_temp_root();
        let roots = vec![root.clone()];

        let file = create_entry(&root.path, "demo", false, &roots).unwrap();
        assert_eq!(file.name, "demo.sql");
        write_file(&file.path, "SELECT 42;", &roots).unwrap();
        assert_eq!(read_file(&file.path, &roots).unwrap(), "SELECT 42;");

        let renamed = rename_entry(&file.path, "renamed", &roots).unwrap();
        assert!(renamed.ends_with("renamed.sql"));
        assert_eq!(read_file(&renamed, &roots).unwrap(), "SELECT 42;");

        // Reject path traversal outside registered root
        let outside = std::env::temp_dir();
        assert!(ensure_within_roots(&outside, &roots).is_err());
        assert!(create_entry(&root.path, "../evil.sql", false, &roots).is_err());

        delete_entry(&renamed, &roots).unwrap();
        assert!(!Path::new(&renamed).exists());

        // Reject reading, writing, renaming, or deleting non-.sql files inside root
        let env_path = dir.join(".env");
        fs::write(&env_path, "SECRET=do_not_expose").unwrap();
        let env_str = normalize_path_str(&env_path);
        assert!(read_file(&env_str, &roots).is_err());
        assert!(write_file(&env_str, "overwrite", &roots).is_err());
        assert!(rename_entry(&env_str, "evil.sql", &roots).is_err());
        assert!(delete_entry(&env_str, &roots).is_err());
        assert!(env_path.exists());

        // Reject modifying protected .git directory
        let git_dir = dir.join(".git");
        fs::create_dir_all(&git_dir).unwrap();
        let git_str = normalize_path_str(&git_dir);
        assert!(rename_entry(&git_str, "git_bak", &roots).is_err());
        assert!(delete_entry(&git_str, &roots).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
