use std::fs;
use std::path::Path;

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{
    StorageCleanupResult, StorageInstanceUsage, StorageModSize, StorageUsage,
};
use crate::store::Store;
use crate::util::now_ms;

const CONFLICT_CACHE_FILE: &str = "conflicts-cache.json";

/// Total size of every regular file below `path`. Missing folders count as 0.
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

fn entry_size(entry: &fs::DirEntry) -> u64 {
    let Ok(ty) = entry.file_type() else {
        return 0;
    };
    if ty.is_dir() {
        dir_size(&entry.path())
    } else if ty.is_file() {
        entry.metadata().map(|m| m.len()).unwrap_or(0)
    } else {
        0
    }
}

fn instance_usage(store: &Store, id: &str) -> Option<StorageInstanceUsage> {
    let Ok(meta) = store.load_meta(id) else {
        return None;
    };
    let Ok(dir) = store.instance_dir(id) else {
        return None;
    };

    // Sizes of each installed Mod's directory, so the UI can rank the biggest
    // ones without walking the Mods folder a second time.
    let mut mod_bytes: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
    let mut mods_bytes = 0u64;
    if let Ok(entries) = fs::read_dir(dir.join("mods")) {
        for entry in entries.flatten() {
            let size = entry_size(&entry);
            mods_bytes = mods_bytes.saturating_add(size);
            if entry.file_type().map(|ty| ty.is_dir()).unwrap_or(false) {
                mod_bytes.insert(entry.file_name().to_string_lossy().to_string(), size);
            }
        }
    }
    let mut mod_sizes: Vec<StorageModSize> = meta
        .mods
        .iter()
        .map(|entry| StorageModSize {
            id: entry.id.clone(),
            name: entry.name.clone(),
            enabled: entry.enabled,
            bytes: mod_bytes.get(&entry.id).copied().unwrap_or(0),
        })
        .collect();
    mod_sizes.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));

    let mut saves_bytes = 0u64;
    let mut backups_bytes = 0u64;
    let mut logs_bytes = 0u64;
    let mut overwrite_bytes = 0u64;
    let mut config_bytes = 0u64;
    let mut conflict_cache_bytes = 0u64;
    let mut other_bytes = 0u64;
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let size = entry_size(&entry);
            match name.as_str() {
                "mods" => {}
                "saves" => saves_bytes = saves_bytes.saturating_add(size),
                "backups" => backups_bytes = backups_bytes.saturating_add(size),
                "logs" => logs_bytes = logs_bytes.saturating_add(size),
                "overwrite" => overwrite_bytes = overwrite_bytes.saturating_add(size),
                "config" => config_bytes = config_bytes.saturating_add(size),
                CONFLICT_CACHE_FILE => conflict_cache_bytes = conflict_cache_bytes.saturating_add(size),
                _ => other_bytes = other_bytes.saturating_add(size),
            }
        }
    }
    let total_bytes = mods_bytes
        .saturating_add(saves_bytes)
        .saturating_add(backups_bytes)
        .saturating_add(logs_bytes)
        .saturating_add(overwrite_bytes)
        .saturating_add(config_bytes)
        .saturating_add(conflict_cache_bytes)
        .saturating_add(other_bytes);

    let backups = crate::saves::list_backups(&dir);
    let backup_count = backups.len();
    let auto_backup_count = backups.iter().filter(|entry| entry.kind == "auto").count();
    Some(StorageInstanceUsage {
        id: meta.id.clone(),
        name: meta.name.clone(),
        accent: meta.accent.clone(),
        total_bytes,
        mods_bytes,
        saves_bytes,
        backups_bytes,
        logs_bytes,
        overwrite_bytes,
        config_bytes,
        other_bytes,
        conflict_cache_bytes,
        mod_sizes,
        mod_count: meta.mods.len(),
        save_count: crate::saves::count_saves(&dir),
        backup_count,
        auto_backup_count,
        running: crate::runtime::is_instance_running(id),
    })
}

/// Computes the disk usage of the whole Data Directory.
pub fn usage(store: &Store) -> StorageUsage {
    let root = store.root().to_path_buf();
    let mut instances_bytes = 0u64;
    let mut runtime_bytes = 0u64;
    let mut cache_bytes = 0u64;
    let mut temp_bytes = 0u64;
    let mut other_bytes = 0u64;

    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let size = entry_size(&entry);
            match name.as_str() {
                // Summed from the per-instance breakdown below, so the
                // (potentially huge) Mods tree is only walked once.
                "instances" => {}
                "runtime" => runtime_bytes = runtime_bytes.saturating_add(size),
                "cache" => cache_bytes = cache_bytes.saturating_add(size),
                "downloads-tmp" => temp_bytes = temp_bytes.saturating_add(size),
                _ => other_bytes = other_bytes.saturating_add(size),
            }
        }
    }

    let mut instances: Vec<StorageInstanceUsage> = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join("instances")) {
        for entry in entries.flatten() {
            if !entry.file_type().map(|ty| ty.is_dir()).unwrap_or(false) {
                continue;
            }
            let id = entry.file_name().to_string_lossy().to_string();
            if let Some(item) = instance_usage(store, &id) {
                instances.push(item);
            }
        }
    }
    instances.sort_by(|a, b| {
        b.total_bytes
            .cmp(&a.total_bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    for item in &instances {
        instances_bytes = instances_bytes.saturating_add(item.total_bytes);
    }
    let running_count = instances.iter().filter(|item| item.running).count();
    let total_bytes = instances_bytes
        .saturating_add(runtime_bytes)
        .saturating_add(cache_bytes)
        .saturating_add(temp_bytes)
        .saturating_add(other_bytes);

    StorageUsage {
        root: root.to_string_lossy().to_string(),
        computed_at: now_ms(),
        total_bytes,
        instances_bytes,
        runtime_bytes,
        cache_bytes,
        temp_bytes,
        other_bytes,
        instances,
        running_count,
    }
}

/// Removes every file and sub-folder inside `dir`, returning the removed bytes
/// and file count. The folder itself stays in place.
fn clear_dir_contents(dir: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ty) = entry.file_type() else {
            continue;
        };
        if ty.is_dir() {
            let (removed_bytes, removed_files) = count_tree(&path);
            if fs::remove_dir_all(&path).is_ok() {
                bytes = bytes.saturating_add(removed_bytes);
                files = files.saturating_add(removed_files);
            }
        } else if ty.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(&path).is_ok() {
                bytes = bytes.saturating_add(size);
                files = files.saturating_add(1);
            }
        }
    }
    (bytes, files)
}

fn count_tree(path: &Path) -> (u64, u64) {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let Ok(ty) = entry.file_type() else {
            continue;
        };
        if ty.is_dir() {
            let (child_bytes, child_files) = count_tree(&entry.path());
            bytes = bytes.saturating_add(child_bytes);
            files = files.saturating_add(child_files);
        } else if ty.is_file() {
            bytes = bytes.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            files += 1;
        }
    }
    (bytes, files)
}

fn cleanup_result(store: &Store, freed_bytes: u64, removed_files: u64) -> StorageCleanupResult {
    StorageCleanupResult {
        freed_bytes,
        removed_files,
        usage: usage(store),
    }
}

fn ensure_not_running(id: &str) -> AppResult<()> {
    if crate::runtime::is_instance_running(id) {
        return Err(AppError::msg(crate::tr!(
            "游戏正在运行中，实例已锁定。请先退出游戏或停止游戏后再试。"
        )));
    }
    Ok(())
}

/// Empties the leftover temporary download folder under the Data Directory.
pub fn clear_temp(store: &Store) -> AppResult<StorageCleanupResult> {
    let dir = store.root().join("downloads-tmp");
    let (freed, files) = clear_dir_contents(&dir);
    Ok(cleanup_result(store, freed, files))
}

/// Clears the translation cache and reports how much disk space it freed.
/// The cache file keeps its usage counters, so only the entries shrink it.
pub fn clear_translation_cache(store: &Store) -> AppResult<StorageCleanupResult> {
    let path = store.root().join("cache").join("translations.json");
    let before = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    crate::translate::clear_cache(store.root())?;
    let after = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    Ok(cleanup_result(store, before.saturating_sub(after), 0))
}

/// Deletes the cached conflict scan of one instance; it is rebuilt on demand.
pub fn clear_conflict_cache(store: &Store, id: &str) -> AppResult<StorageCleanupResult> {
    store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    let path = dir.join(CONFLICT_CACHE_FILE);
    let mut freed = 0u64;
    let mut files = 0u64;
    if path.is_file() {
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        fs::remove_file(&path)
            .with_context(|| crate::tr!("无法删除 {}", path.display()))?;
        freed = size;
        files = 1;
    }
    Ok(cleanup_result(store, freed, files))
}

/// Deletes every log file and SKSE / tool log snapshot of one instance.
pub fn clear_logs(store: &Store, id: &str) -> AppResult<StorageCleanupResult> {
    store.load_meta(id)?;
    ensure_not_running(id)?;
    let dir = store.instance_dir(id)?;
    let (freed, files) = clear_dir_contents(&dir.join("logs"));
    Ok(cleanup_result(store, freed, files))
}

/// Deletes every automatic save backup of one instance. Manual backups stay.
pub fn clear_auto_backups(store: &Store, id: &str) -> AppResult<StorageCleanupResult> {
    store.load_meta(id)?;
    ensure_not_running(id)?;
    let dir = store.instance_dir(id)?;
    let backups = crate::saves::list_backups(&dir);
    let base = dir.join("backups").join("saves");
    let mut freed = 0u64;
    let mut files = 0u64;
    for entry in backups {
        if entry.kind != "auto" {
            continue;
        }
        let safe = !entry.id.is_empty()
            && !entry.id.contains('/')
            && !entry.id.contains('\\')
            && !entry.id.contains("..");
        if !safe {
            continue;
        }
        let path = base.join(&entry.id);
        let (removed_bytes, removed_files) = count_tree(&path);
        if fs::remove_dir_all(&path).is_ok() {
            freed = freed.saturating_add(removed_bytes);
            files = files.saturating_add(removed_files);
        }
    }
    Ok(cleanup_result(store, freed, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceMeta, ModEntry, SaveBackupSettings};
    use crate::util::write_text;
    use std::path::PathBuf;

    fn mod_entry(id: &str, name: &str, enabled: bool) -> ModEntry {
        ModEntry {
            id: id.to_string(),
            name: name.to_string(),
            enabled,
            plugins: vec![],
            file_count: 0,
            size_bytes: 0,
            root_file_count: 0,
            source_archive: String::new(),
            installed_at: 0,
            plugin_headers: vec![],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        }
    }

    fn setup_instance(store: &Store, id: &str, name: &str) -> PathBuf {
        let dir = store.instance_dir(id).unwrap();
        for sub in ["mods", "saves", "config", "logs", "overwrite/data", "backups/saves"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let meta = InstanceMeta {
            id: id.to_string(),
            name: name.to_string(),
            accent: "frost".to_string(),
            created_at: 0,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".to_string(),
            mods: vec![mod_entry("m_big", "大 Mod", true), mod_entry("m_small", "小 Mod", false)],
            plugin_order: vec![],
            disabled_plugins: vec![],
            play_time_ms: 0,
            save_backup: SaveBackupSettings::default(),
            auto_snapshot_keep: None,
        };
        store.save_meta(&meta).unwrap();
        dir
    }

    #[test]
    fn usage_splits_instances_into_folders_and_ranks_mods() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();
        let dir = setup_instance(&store, "i_space", "空间测试");

        for sub in ["mods/m_big", "mods/m_small", "backups/saves/old-auto", "backups/saves/old-manual"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }

        fs::write(dir.join("mods/m_big/big.bin"), vec![0u8; 1000]).unwrap();
        fs::write(dir.join("mods/m_small/small.bin"), vec![0u8; 10]).unwrap();
        fs::write(dir.join("saves/a.ess"), vec![0u8; 200]).unwrap();
        fs::write(dir.join("logs/launch.log"), vec![0u8; 300]).unwrap();
        fs::write(dir.join("overwrite/data/new.esp"), vec![0u8; 40]).unwrap();
        fs::write(dir.join("config/Skyrim.ini"), vec![0u8; 50]).unwrap();
        fs::write(dir.join("conflicts-cache.json"), vec![0u8; 60]).unwrap();
        fs::write(dir.join("order-snapshots.json"), vec![0u8; 70]).unwrap();
        fs::write(dir.join("backups/saves/old-auto/backup.json"), b"{\"kind\":\"auto\"}").unwrap();
        fs::write(dir.join("backups/saves/old-auto/x.ess"), vec![0u8; 500]).unwrap();
        fs::write(dir.join("backups/saves/old-manual/backup.json"), b"{\"kind\":\"manual\"}").unwrap();
        fs::write(dir.join("backups/saves/old-manual/y.ess"), vec![0u8; 400]).unwrap();

        // Root-level folders and files.
        write_text(&store.root().join("runtime/helper.exe"), "abc").unwrap();
        write_text(&store.root().join("cache/translations.json"), "abcd").unwrap();
        write_text(&store.root().join("downloads-tmp/leftover.part"), "abcde").unwrap();
        write_text(&store.root().join("config.json"), "abcdef").unwrap();

        let report = usage(&store);
        assert_eq!(report.instances.len(), 1);
        assert_eq!(report.runtime_bytes, 3);
        assert_eq!(report.cache_bytes, 4);
        assert_eq!(report.temp_bytes, 5);
        assert_eq!(report.other_bytes, 6);
        let item = &report.instances[0];
        assert_eq!(item.mods_bytes, 1010);
        assert_eq!(item.saves_bytes, 200);
        assert_eq!(item.logs_bytes, 300);
        assert_eq!(item.overwrite_bytes, 40);
        assert_eq!(item.config_bytes, 50);
        assert_eq!(item.conflict_cache_bytes, 60);
        // Remaining top-level entries: order-snapshots.json plus instance.json.
        assert!(item.other_bytes >= 70);
        assert_eq!(item.backup_count, 2);
        assert_eq!(item.save_count, 1);
        assert_eq!(item.mod_sizes[0].id, "m_big");
        assert_eq!(item.mod_sizes[0].bytes, 1000);
        assert_eq!(item.mod_sizes[1].bytes, 10);
        let sum = item.mods_bytes + item.saves_bytes + item.logs_bytes + item.overwrite_bytes
            + item.config_bytes + item.conflict_cache_bytes + item.other_bytes + item.backups_bytes;
        assert_eq!(item.total_bytes, sum);
        assert_eq!(report.instances_bytes, item.total_bytes);
        assert_eq!(report.total_bytes, report.instances_bytes + 3 + 4 + 5 + 6);

        // Logs and conflict cache can be cleared independently.
        let cleared = clear_logs(&store, "i_space").unwrap();
        assert_eq!(cleared.freed_bytes, 300);
        assert_eq!(cleared.removed_files, 1);
        assert!(cleared.usage.instances[0].logs_bytes == 0);
        let cleared = clear_conflict_cache(&store, "i_space").unwrap();
        assert_eq!(cleared.freed_bytes, 60);
        assert!(cleared.usage.instances[0].conflict_cache_bytes == 0);

        // Only automatic backups are removed; manual backups stay.
        let cleared = clear_auto_backups(&store, "i_space").unwrap();
        assert!(cleared.freed_bytes >= 500);
        assert!(!dir.join("backups/saves/old-auto").exists());
        assert!(dir.join("backups/saves/old-manual/y.ess").is_file());
        assert_eq!(cleared.usage.instances[0].backup_count, 1);

        // Temp folder is emptied but kept.
        let cleared = clear_temp(&store).unwrap();
        assert_eq!(cleared.freed_bytes, 5);
        assert_eq!(cleared.removed_files, 1);
        assert!(store.root().join("downloads-tmp").is_dir());
        assert_eq!(cleared.usage.temp_bytes, 0);
    }
}
