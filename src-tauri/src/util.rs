use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{AppError, AppResult, ResultExt};
use crate::i18n::tr;

pub const ACCENTS: [&str; 6] = ["gold", "frost", "ember", "moss", "violet", "rose"];

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn new_id(prefix: &str) -> String {
    let raw = uuid::Uuid::new_v4().simple().to_string();
    format!("{prefix}_{}", &raw[..12])
}

fn safe_id_chars(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn validate_instance_id(id: &str) -> AppResult<()> {
    if id.starts_with("i_") && safe_id_chars(id) {
        Ok(())
    } else {
        Err(AppError::msg(tr("无效的实例标识", "Invalid instance id")))
    }
}

pub fn validate_mod_id(id: &str) -> AppResult<()> {
    if id.starts_with("m_") && safe_id_chars(id) {
        Ok(())
    } else {
        Err(AppError::msg(tr("无效的 Mod 标识", "Invalid mod id")))
    }
}

pub fn sanitize_accent(accent: &str) -> AppResult<String> {
    let value = accent.trim().to_ascii_lowercase();
    if ACCENTS.contains(&value.as_str()) {
        Ok(value)
    } else {
        Err(AppError::msg(tr("不支持的主题色", "Unsupported accent color")))
    }
}

pub fn sanitize_name(name: &str) -> AppResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg(tr("名称不能为空", "Name cannot be empty")));
    }
    if trimmed.chars().count() > 48 {
        return Err(AppError::msg(tr(
            "名称不能超过 48 个字符",
            "Name cannot exceed 48 characters",
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::msg(tr(
            "名称中包含不可见的控制字符",
            "Name contains invisible control characters",
        )));
    }
    Ok(trimmed.to_string())
}

pub fn write_bytes(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| {
                tr(
                    format!("无法创建目录 {}", parent.display()),
                    format!("Failed to create directory {}", parent.display()),
                )
            })?;
    }
    fs::write(path, bytes).with_context(|| {
        tr(
            format!("无法写入 {}", path.display()),
            format!("Failed to write {}", path.display()),
        )
    })
}

pub fn write_text(path: &Path, text: &str) -> AppResult<()> {
    write_bytes(path, text.as_bytes())
}

pub fn read_text(path: &Path) -> AppResult<String> {
    let bytes = fs::read(path).with_context(|| {
        tr(
            format!("无法读取 {}", path.display()),
            format!("Failed to read {}", path.display()),
        )
    })?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| {
                tr(
                    format!("无法创建目录 {}", parent.display()),
                    format!("Failed to create directory {}", parent.display()),
                )
            })?;
    }
    let temp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temp, bytes).with_context(|| {
        tr(
            format!("无法写入 {}", temp.display()),
            format!("Failed to write {}", temp.display()),
        )
    })?;
    fs::rename(&temp, path).with_context(|| {
        tr(
            format!("无法保存 {}", path.display()),
            format!("Failed to save {}", path.display()),
        )
    })?;
    Ok(())
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> AppResult<T> {
    let bytes = fs::read(path).with_context(|| {
        tr(
            format!("无法读取 {}", path.display()),
            format!("Failed to read {}", path.display()),
        )
    })?;
    serde_json::from_slice(&bytes).with_context(|| {
        tr(
            format!("无法解析 {}", path.display()),
            format!("Failed to parse {}", path.display()),
        )
    })
}

pub fn copy_dir_all(src: &Path, dst: &Path) -> AppResult<()> {
    fs::create_dir_all(dst).with_context(|| {
        tr(
            format!("无法创建目录 {}", dst.display()),
            format!("Failed to create directory {}", dst.display()),
        )
    })?;
    for entry in fs::read_dir(src).with_context(|| {
        tr(
            format!("无法读取目录 {}", src.display()),
            format!("Failed to read directory {}", src.display()),
        )
    })? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&from, &to)?;
        } else if ty.is_file() {
            fs::copy(&from, &to).with_context(|| {
                tr(
                    format!("无法复制 {} 到 {}", from.display(), to.display()),
                    format!("Failed to copy {} to {}", from.display(), to.display()),
                )
            })?;
        }
    }
    Ok(())
}

#[allow(dead_code)]
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let Ok(ty) = entry.file_type() else {
            continue;
        };
        if ty.is_dir() {
            total = total.saturating_add(dir_size(&entry.path()));
        } else if ty.is_file() {
            total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
        }
    }
    total
}

pub fn open_in_explorer(path: &Path) -> AppResult<()> {
    if !path.exists() {
        return Err(AppError::msg(tr(
            format!("目录不存在：{}", path.display()),
            format!("Directory does not exist: {}", path.display()),
        )));
    }
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .with_context(|| {
            tr(
                format!("无法打开资源管理器：{}", path.display()),
                format!("Failed to open Explorer: {}", path.display()),
            )
        })?;
    Ok(())
}

pub fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path
    }
}

pub fn normalize_input_path(input: &str) -> PathBuf {
    let trimmed = input.trim().trim_matches('"');
    PathBuf::from(trimmed)
}

pub fn file_modified_ms(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
