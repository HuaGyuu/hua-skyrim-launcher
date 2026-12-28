use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult, ResultExt};
use crate::i18n::tr;
use crate::model::{DataDirChangeResult, DataDirInfo};
use crate::store::Store;
use crate::util::{copy_dir_all, dir_size, write_text};

/// Built-in default location, used when no custom directory has been chosen.
pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("hua-skyrim-launcher")
}

/// Pointer file that remembers a custom data directory. It lives outside the
/// data directory itself so that switching locations never loses the pointer.
fn pointer_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("HuaSkyrimLauncher").join("data-root.txt"))
}

pub fn read_pointer() -> Option<PathBuf> {
    let path = pointer_path()?;
    let text = fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn write_pointer(path: &Path) -> AppResult<()> {
    let pointer = pointer_path().ok_or_else(|| {
        AppError::msg(tr(
            "无法定位配置目录，不能保存数据目录设置",
            "Failed to locate the configuration directory; the data directory setting cannot be saved",
        ))
    })?;
    write_text(&pointer, &format!("{}\n", path.to_string_lossy()))
}

/// Root directory used at startup: `HSL_DATA_DIR` wins (useful for tests),
/// then the remembered custom directory, then the built-in default.
pub fn configured_root() -> PathBuf {
    if let Ok(value) = std::env::var("HSL_DATA_DIR") {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(custom) = read_pointer() {
        if custom.is_dir() {
            return custom;
        }
    }
    default_data_dir()
}

pub fn info(root: &Path) -> DataDirInfo {
    let default_root = default_data_dir();
    let is_custom = fs::canonicalize(root)
        .ok()
        .zip(fs::canonicalize(&default_root).ok())
        .map(|(current, default)| current != default)
        .unwrap_or_else(|| root != default_root);
    DataDirInfo {
        root: root.to_string_lossy().to_string(),
        default_root: default_root.to_string_lossy().to_string(),
        is_custom,
    }
}

/// Switches the launcher data directory. Existing data is copied to the new
/// location (never moved or deleted) and a pointer is written so the choice
/// survives restarts.
pub fn change(root: &Path, target: &str) -> AppResult<DataDirChangeResult> {
    if crate::runtime::has_active_sessions() {
        return Err(AppError::msg(tr(
            "有游戏正在运行，请先停止游戏后再更改数据目录",
            "A game session is still running; stop it before changing the data directory",
        )));
    }
    let target = target.trim();
    if target.is_empty() {
        return Err(AppError::msg(tr("请选择新的数据目录", "Choose a new data directory")));
    }
    let target_path = PathBuf::from(target);
    if target_path.is_file() {
        return Err(AppError::msg(tr(
            "所选路径是一个文件，请选择文件夹",
            "The selected path is a file; choose a folder instead",
        )));
    }
    fs::create_dir_all(&target_path).with_context(|| {
        tr(
            format!("无法创建目录 {}", target_path.display()),
            format!("Failed to create directory {}", target_path.display()),
        )
    })?;
    let current = fs::canonicalize(root).with_context(|| {
        tr(
            "无法定位当前数据目录",
            "Failed to locate the current data directory",
        )
    })?;
    let new_root = fs::canonicalize(&target_path).with_context(|| {
        tr(
            format!("无法访问目录 {}", target_path.display()),
            format!("Failed to access directory {}", target_path.display()),
        )
    })?;
    if new_root == current {
        return Err(AppError::msg(tr(
            "新目录与当前数据目录相同",
            "The new directory is the current data directory",
        )));
    }
    if new_root.starts_with(&current) || current.starts_with(&new_root) {
        return Err(AppError::msg(tr(
            "不能选择当前数据目录的子目录或父目录，请选择其它位置",
            "A subdirectory or parent directory of the current data directory cannot be used; choose another location",
        )));
    }

    // An existing launcher data directory can be adopted directly.
    if new_root.join("config.json").is_file() {
        write_pointer(&new_root)?;
        Store::new(new_root.clone()).ensure_root()?;
        let dashboard = Store::new(new_root).dashboard()?;
        return Ok(DataDirChangeResult {
            dashboard,
            previous_root: root.to_string_lossy().to_string(),
            copied_bytes: 0,
            copied: false,
        });
    }

    let mut entries = fs::read_dir(&new_root)
        .with_context(|| {
            tr(
                format!("无法读取目录 {}", new_root.display()),
                format!("Failed to read directory {}", new_root.display()),
            )
        })?;
    if entries.next().is_some() {
        return Err(AppError::msg(tr(
            "目标目录不是空目录，也不是已有的启动器数据目录，请换一个空目录",
            "The target directory is neither empty nor an existing launcher data directory; choose an empty folder",
        )));
    }

    let mut copied_bytes = 0u64;
    let copy_result = (|| -> AppResult<()> {
        for entry in fs::read_dir(&current).with_context(|| {
            tr(
                "无法读取当前数据目录",
                "Failed to read the current data directory",
            )
        })? {
            let entry = entry?;
            let name = entry.file_name();
            // The runtime folder is re-created on demand by the launcher.
            if name == "runtime" {
                continue;
            }
            let from = entry.path();
            let to = new_root.join(&name);
            let ty = entry.file_type()?;
            if ty.is_dir() {
                copied_bytes = copied_bytes.saturating_add(dir_size(&from));
                copy_dir_all(&from, &to)?;
            } else if ty.is_file() {
                copied_bytes = copied_bytes.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
                fs::copy(&from, &to).with_context(|| {
                    tr(
                        format!("无法复制 {} 到 {}", from.display(), to.display()),
                        format!("Failed to copy {} to {}", from.display(), to.display()),
                    )
                })?;
            }
        }
        Ok(())
    })();
    if let Err(error) = copy_result {
        let _ = fs::remove_dir_all(&new_root);
        return Err(error);
    }
    if let Err(error) = write_pointer(&new_root) {
        let _ = fs::remove_dir_all(&new_root);
        return Err(error);
    }
    Store::new(new_root.clone()).ensure_root()?;
    let dashboard = Store::new(new_root).dashboard()?;
    Ok(DataDirChangeResult {
        dashboard,
        previous_root: root.to_string_lossy().to_string(),
        copied_bytes,
        copied: true,
    })
}
