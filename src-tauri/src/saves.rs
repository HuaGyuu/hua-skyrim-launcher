use std::fs;
use std::path::{Path, PathBuf};
use std::path::Component;

use chrono::Local;

use crate::error::{AppError, AppResult, ResultExt};
use crate::i18n::tr;
use crate::model::{BackupEntry, SaveEntry};
use crate::util::{file_modified_ms, now_ms};

const AUTO_BACKUP_KEEP: usize = 12;

pub fn saves_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("saves")
}

fn save_path_for_delete(instance_dir: &Path, file_name: &str) -> AppResult<PathBuf> {
    let path = Path::new(file_name);
    let mut components = path.components();
    let single_normal = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none();
    let is_ess = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("ess"))
        .unwrap_or(false);
    if !single_normal
        || !is_ess
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name == "."
        || file_name == ".."
    {
        return Err(AppError::msg(crate::i18n::tr(
            "无效的存档文件名",
            "Invalid save file name",
        )));
    }
    let target = saves_dir(instance_dir).join(file_name);
    if !target.is_file() {
        return Err(AppError::msg(crate::i18n::tr(
            "存档不存在，可能已经被删除或移动",
            "The save does not exist; it may already have been deleted or moved",
        )));
    }
    Ok(target)
}

/// Checks that the named save exists and can safely be deleted. Only a bare
/// `.ess` file name inside this instance's saves folder is accepted.
pub fn validate_save_for_delete(instance_dir: &Path, file_name: &str) -> AppResult<()> {
    save_path_for_delete(instance_dir, file_name).map(|_| ())
}

/// Deletes one `.ess` save together with its optional `.skse` co-save.
pub fn delete_save(instance_dir: &Path, file_name: &str) -> AppResult<()> {
    let target = save_path_for_delete(instance_dir, file_name)?;
    fs::remove_file(&target).with_context(|| {
        crate::i18n::tr(
            format!("无法删除存档 {}", target.display()),
            format!("Failed to delete save {}", target.display()),
        )
    })?;
    let co_save = target.with_extension("skse");
    if co_save.is_file() {
        fs::remove_file(&co_save).with_context(|| {
            crate::i18n::tr(
                format!("无法删除存档共存档 {}", co_save.display()),
                format!("Failed to delete save co-file {}", co_save.display()),
            )
        })?;
    }
    Ok(())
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
        .with_context(|| {
            tr(
                format!("无法读取存档目录 {}", source.display()),
                format!("Failed to read the saves directory {}", source.display()),
            )
        })?
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect();
    if files.is_empty() {
        return Ok(None);
    }

    let backups = backups_dir(instance_dir);
    fs::create_dir_all(&backups).with_context(|| tr("无法创建备份目录", "Failed to create the backup directory"))?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let id = unique_backup_id(&backups, &stamp, kind);
    let target = backups.join(&id);
    fs::create_dir_all(&target)?;
    for file in &files {
        let name = file
            .file_name()
            .ok_or_else(|| AppError::msg(tr("存档文件名无效", "Invalid save file name")))?;
        fs::copy(file, target.join(name)).with_context(|| {
            tr(
                format!("无法备份存档 {}", file.display()),
                format!("Failed to back up save {}", file.display()),
            )
        })?;
    }
    if kind == "auto" {
        prune_auto_backups(&backups);
    }
    Ok(Some(backup_entry_from_dir(&backups, &id)))
}

pub fn count_saves(instance_dir: &Path) -> usize {
    count_save_files(instance_dir)
}

pub fn steam_cloud_saves_dir() -> Option<PathBuf> {
    crate::base::documents_my_games_dir().map(|dir| dir.join("Saves"))
}

fn save_files_for(dir: &Path) -> AppResult<Vec<PathBuf>> {
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(dir)
        .with_context(|| {
            tr(
                format!("无法读取存档目录 {}", dir.display()),
                format!("Failed to read the saves directory {}", dir.display()),
            )
        })?
    {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let is_ess = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("ess"))
            .unwrap_or(false);
        if is_ess {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Copies one .ess save and its optional .skse co-save into the target folder.
/// Returns false when the save already exists and overwrite is disabled.
fn copy_ess_with_cosave(ess: &Path, target: &Path, overwrite: bool) -> AppResult<bool> {
    let name = ess
        .file_name()
        .ok_or_else(|| AppError::msg(tr("存档文件名无效", "Invalid save file name")))?;
    let destination = target.join(name);
    if destination.exists() && !overwrite {
        return Ok(false);
    }
    fs::copy(ess, &destination).with_context(|| {
        tr(
            format!("无法复制存档 {}", ess.display()),
            format!("Failed to copy save {}", ess.display()),
        )
    })?;
    let co_save = ess.with_extension("skse");
    if co_save.is_file() {
        if let Some(co_name) = co_save.file_name() {
            let co_destination = target.join(co_name);
            if overwrite || !co_destination.exists() {
                fs::copy(&co_save, &co_destination)
                    .with_context(|| {
                        tr(
                            format!("无法复制存档 {}", co_save.display()),
                            format!("Failed to copy save {}", co_save.display()),
                        )
                    })?;
            }
        }
    }
    Ok(true)
}

/// Copies the saves that Steam Cloud keeps in Documents\My Games into a new
/// instance. The original saves are only read, never modified.
pub fn import_steam_cloud_saves_from(source: &Path, instance_dir: &Path) -> AppResult<usize> {
    if !source.is_dir() {
        return Err(AppError::msg(tr(
            format!(
                "未找到 Steam 云同步存档目录：{}。请先在 Steam 中启动一次游戏完成云同步，或选择“新存档”。",
                source.display()
            ),
            format!(
                "Steam Cloud save directory not found: {}. Launch the game once through Steam to finish cloud sync, or choose \"New saves\".",
                source.display()
            ),
        )));
    }
    let files = save_files_for(source)?;
    if files.is_empty() {
        return Err(AppError::msg(tr(
            format!(
                "Steam 云同步存档目录里没有找到 .ess 存档：{}。请选择“新存档”，或先运行游戏完成云同步。",
                source.display()
            ),
            format!(
                "No .ess saves found in the Steam Cloud save directory: {}. Choose \"New saves\", or run the game first to finish cloud sync.",
                source.display()
            ),
        )));
    }
    let target = saves_dir(instance_dir);
    fs::create_dir_all(&target).with_context(|| {
        tr(
            format!("无法创建存档目录 {}", target.display()),
            format!("Failed to create the saves directory {}", target.display()),
        )
    })?;
    let mut imported = 0usize;
    for file in files {
        if copy_ess_with_cosave(&file, &target, false)? {
            imported += 1;
        }
    }
    Ok(imported)
}

pub fn import_steam_cloud_saves(instance_dir: &Path) -> AppResult<usize> {
    let source = steam_cloud_saves_dir()
        .ok_or_else(|| {
            AppError::msg(tr(
                "无法定位系统的“文档”目录",
                "Failed to locate the system Documents folder",
            ))
        })?;
    import_steam_cloud_saves_from(&source, instance_dir)
}

/// Merges the saves of one instance into another. Same-named .ess files are
/// skipped instead of overwritten; returns (imported, skipped).
pub fn import_saves_between(source_instance_dir: &Path, target_instance_dir: &Path) -> AppResult<(usize, usize)> {
    let source = saves_dir(source_instance_dir);
    if !source.is_dir() {
        return Err(AppError::msg(tr(
            "来源实例没有存档目录，或它还没有任何存档",
            "The source instance has no saves directory, or no saves yet",
        )));
    }
    let target = saves_dir(target_instance_dir);
    fs::create_dir_all(&target).with_context(|| {
        tr(
            format!("无法创建存档目录 {}", target.display()),
            format!("Failed to create the saves directory {}", target.display()),
        )
    })?;
    let files = save_files_for(&source)?;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for file in files {
        if copy_ess_with_cosave(&file, &target, false)? {
            imported += 1;
        } else {
            skipped += 1;
        }
    }
    Ok((imported, skipped))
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

    #[test]
    fn imports_saves_between_instances_and_skips_duplicates() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let source_saves = saves_dir(source.path());
        let target_saves = saves_dir(target.path());
        fs::create_dir_all(&source_saves).unwrap();
        fs::create_dir_all(&target_saves).unwrap();
        fs::write(source_saves.join("Save1.ess"), b"source one").unwrap();
        fs::write(source_saves.join("Save1.skse"), b"source co-save").unwrap();
        fs::write(source_saves.join("Save2.ess"), b"source two").unwrap();
        fs::write(target_saves.join("Save1.ess"), b"keep target one").unwrap();

        let (imported, skipped) = import_saves_between(source.path(), target.path()).unwrap();
        assert_eq!(imported, 1);
        assert_eq!(skipped, 1);
        assert_eq!(fs::read(target_saves.join("Save1.ess")).unwrap(), b"keep target one");
        assert_eq!(fs::read(target_saves.join("Save2.ess")).unwrap(), b"source two");
    }

    #[test]
    fn imports_steam_cloud_saves_from_a_directory() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        fs::write(source.path().join("AutoSave1.ess"), b"ess").unwrap();
        fs::write(source.path().join("AutoSave1.skse"), b"skse").unwrap();
        fs::write(source.path().join("ignored.txt"), b"junk").unwrap();
        let count = import_steam_cloud_saves_from(source.path(), target.path()).unwrap();
        assert_eq!(count, 1);
        assert!(saves_dir(target.path()).join("AutoSave1.ess").is_file());
        assert!(saves_dir(target.path()).join("AutoSave1.skse").is_file());
        assert!(!saves_dir(target.path()).join("ignored.txt").exists());
    }

    #[test]
    fn deletes_a_save_and_its_cosave_but_keeps_others() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Save1.ess"), b"ess").unwrap();
        fs::write(saves.join("Save1.skse"), b"skse").unwrap();
        fs::write(saves.join("Save2.ess"), b"other").unwrap();
        delete_save(dir.path(), "Save1.ess").unwrap();
        assert!(!saves.join("Save1.ess").exists());
        assert!(!saves.join("Save1.skse").exists());
        assert!(saves.join("Save2.ess").is_file());
    }

    #[test]
    fn rejects_unsafe_or_missing_save_names() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Keep.ess"), b"keep").unwrap();
        for bad in [
            "",
            ".",
            "..",
            "../Keep.ess",
            "sub/Keep.ess",
            "sub\\Keep.ess",
            "Keep.txt",
            "Keep",
            "Missing.ess",
        ] {
            assert!(delete_save(dir.path(), bad).is_err(), "{bad} should be rejected");
        }
        assert!(saves.join("Keep.ess").is_file());
    }
}
