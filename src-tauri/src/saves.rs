use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{BackupEntry, SaveEntry};
use crate::util::{file_modified_ms, now_ms};

const AUTO_BACKUP_KEEP: usize = 12;

pub fn saves_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("saves")
}

pub fn backups_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("backups").join("saves")
}

pub fn list_saves(instance_dir: &Path) -> Vec<SaveEntry> {
    let dir = saves_dir(instance_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut saves = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_ess = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("ess"))
            .unwrap_or(false);
        if !is_ess {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let co_save = path.with_extension("skse");
        saves.push(SaveEntry {
            file_name: entry.file_name().to_string_lossy().to_string(),
            modified_at: file_modified_ms(&metadata),
            size_bytes: metadata.len(),
            has_co_save: co_save.is_file(),
        });
    }
    saves.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then_with(|| a.file_name.cmp(&b.file_name)));
    saves
}

fn count_save_files(instance_dir: &Path) -> usize {
    list_saves(instance_dir).len()
}

fn unique_backup_id(dir: &Path, stamp: &str, kind: &str) -> String {
    let base = format!("{stamp}-{kind}");
    if !dir.join(&base).exists() {
        return base;
    }
    for suffix in 2..1000 {
        let candidate = format!("{base}-{suffix}");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{base}-{}", now_ms())
}

fn backup_entry_from_dir(dir: &Path, name: &str) -> BackupEntry {
    let path = dir.join(name);
    let metadata = fs::metadata(&path).ok();
    let kind = if name.ends_with("-auto") {
        "auto"
    } else {
        "manual"
    };
    let mut file_count = 0usize;
    let mut size_bytes = 0u64;
    if let Ok(entries) = fs::read_dir(&path) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    file_count += 1;
                    size_bytes = size_bytes.saturating_add(meta.len());
                }
            }
        }
    }
    BackupEntry {
        id: name.to_string(),
        created_at: metadata.as_ref().map(file_modified_ms).unwrap_or(0),
        kind: kind.to_string(),
        file_count,
        size_bytes,
    }
}

pub fn list_backups(instance_dir: &Path) -> Vec<BackupEntry> {
    let dir = backups_dir(instance_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut backups = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        backups.push(backup_entry_from_dir(&dir, &name));
    }
    backups.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    backups
}

fn prune_auto_backups(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut auto: Vec<(String, i64)> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.ends_with("-auto") {
                return None;
            }
            let modified = entry.metadata().ok().map(|m| file_modified_ms(&m)).unwrap_or(0);
            Some((name, modified))
        })
        .collect();
    auto.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    for (name, _) in auto.into_iter().skip(AUTO_BACKUP_KEEP) {
        let _ = fs::remove_dir_all(dir.join(name));
    }
}

pub fn backup_saves(instance_dir: &Path, kind: &str) -> AppResult<Option<BackupEntry>> {
    let kind = if kind == "auto" { "auto" } else { "manual" };
    let source = saves_dir(instance_dir);
    if !source.is_dir() {
        return Ok(None);
    }
    let files: Vec<_> = fs::read_dir(&source)
        .with_context(|| format!("无法读取存档目录 {}", source.display()))?
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect();
    if files.is_empty() {
        return Ok(None);
    }

    let backups = backups_dir(instance_dir);
    fs::create_dir_all(&backups).with_context(|| "无法创建备份目录".to_string())?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let id = unique_backup_id(&backups, &stamp, kind);
    let target = backups.join(&id);
    fs::create_dir_all(&target)?;
    for file in &files {
        let name = file
            .file_name()
            .ok_or_else(|| AppError::msg("存档文件名无效"))?;
        fs::copy(file, target.join(name))
            .with_context(|| format!("无法备份存档 {}", file.display()))?;
    }
    if kind == "auto" {
        prune_auto_backups(&backups);
    }
    Ok(Some(backup_entry_from_dir(&backups, &id)))
}

pub fn count_saves(instance_dir: &Path) -> usize {
    count_save_files(instance_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_backs_up_saves_with_cosave() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Save1.ess"), b"ess").unwrap();
        fs::write(saves.join("Save1.skse"), b"skse").unwrap();
        let listed = list_saves(dir.path());
        assert_eq!(listed.len(), 1);
        assert!(listed[0].has_co_save);

        let backup = backup_saves(dir.path(), "auto").unwrap().unwrap();
        assert_eq!(backup.kind, "auto");
        assert_eq!(backup.file_count, 2);
        assert!(backups_dir(dir.path()).join(&backup.id).join("Save1.skse").is_file());
        let listed_backups = list_backups(dir.path());
        assert_eq!(listed_backups.len(), 1);
    }

    #[test]
    fn backup_without_saves_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(saves_dir(dir.path())).unwrap();
        assert!(backup_saves(dir.path(), "manual").unwrap().is_none());
    }
}
