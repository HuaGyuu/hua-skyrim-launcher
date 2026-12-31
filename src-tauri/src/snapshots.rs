use std::path::PathBuf;

use crate::error::{AppError, AppResult};
use crate::model::{InstanceDetail, OrderSnapshot, SnapshotMod};
use crate::store::Store;
use crate::util::{new_id, now_ms, read_json, write_json};

const FILE_NAME: &str = "order-snapshots.json";
pub const DEFAULT_AUTO_SNAPSHOT_KEEP: u32 = 30;
pub const MAX_AUTO_SNAPSHOT_KEEP: u32 = 500;

/// The global default auto snapshot limit from config.json.
pub fn default_auto_snapshot_keep(store: &Store) -> u32 {
    store
        .load_config()
        .ok()
        .and_then(|config| config.auto_snapshot_keep)
        .unwrap_or(DEFAULT_AUTO_SNAPSHOT_KEEP)
        .clamp(1, MAX_AUTO_SNAPSHOT_KEEP)
}

/// The effective auto snapshot limit: the instance's own value wins over the
/// global default in config.json.
pub fn auto_snapshot_limit(store: &Store, id: &str) -> u32 {
    store
        .load_meta(id)
        .ok()
        .and_then(|meta| meta.auto_snapshot_keep)
        .unwrap_or_else(|| default_auto_snapshot_keep(store))
        .clamp(1, MAX_AUTO_SNAPSHOT_KEEP)
}

fn snapshots_path(store: &Store, id: &str) -> AppResult<PathBuf> {
    Ok(store.instance_dir(id)?.join(FILE_NAME))
}

pub fn list(store: &Store, id: &str) -> AppResult<Vec<OrderSnapshot>> {
    let path = snapshots_path(store, id)?;
    if !path.is_file() {
        return Ok(Vec::new());
    }
    Ok(read_json(&path).unwrap_or_default())
}

pub(crate) fn current_snapshot(store: &Store, id: &str) -> AppResult<OrderSnapshot> {
    let meta = store.load_meta(id)?;
    let detail = store.instance_detail(id)?;
    Ok(OrderSnapshot {
        id: new_id("s"),
        label: String::new(),
        created_at: now_ms(),
        kind: String::new(),
        mods: meta
            .mods
            .iter()
            .map(|entry| SnapshotMod {
                id: entry.id.clone(),
                enabled: entry.enabled,
            })
            .collect(),
        plugin_order: detail.active_plugins,
        disabled_plugins: meta.disabled_plugins.clone(),
    })
}

fn same_state(a: &OrderSnapshot, b: &OrderSnapshot) -> bool {
    a.mods == b.mods && a.plugin_order == b.plugin_order && a.disabled_plugins == b.disabled_plugins
}

/// Stores the current ordering state after a change. Consecutive identical
/// states are skipped and only the newest `MAX_AUTO_SNAPSHOTS` automatic
/// snapshots are kept (manual snapshots are never pruned).
pub fn record_auto(store: &Store, id: &str) -> AppResult<Option<OrderSnapshot>> {
    let mut list = list(store, id)?;
    let mut snapshot = current_snapshot(store, id)?;
    if let Some(last) = list.first() {
        if same_state(last, &snapshot) {
            return Ok(None);
        }
    }
    snapshot.kind = "auto".to_string();
    list.insert(0, snapshot.clone());
    let limit = auto_snapshot_limit(store, id) as usize;
    while list
        .iter()
        .filter(|entry| entry.kind == "auto")
        .count()
        > limit
    {
        let Some(position) = list.iter().rposition(|entry| entry.kind == "auto") else {
            break;
        };
        list.remove(position);
    }
    write_json(&snapshots_path(store, id)?, &list)?;
    Ok(Some(snapshot))
}

pub fn create_manual(store: &Store, id: &str, label: &str) -> AppResult<OrderSnapshot> {
    store.ensure_mutable(id)?;
    let mut list = list(store, id)?;
    let trimmed = label.trim();
    let label = if trimmed.is_empty() {
        let number = list
            .iter()
            .filter(|entry| entry.kind == "manual")
            .count()
            + 1;
        crate::tr!("手动快照 {}", number)
    } else {
        trimmed.chars().take(80).collect::<String>()
    };
    let mut snapshot = current_snapshot(store, id)?;
    snapshot.kind = "manual".to_string();
    snapshot.label = label;
    list.insert(0, snapshot.clone());
    write_json(&snapshots_path(store, id)?, &list)?;
    Ok(snapshot)
}

/// Applies a stored state (Mod order + enabled flags, manual plugin order and
/// disabled plugins). Mods the state does not mention stay at the end.
pub(crate) fn apply_state(
    store: &Store,
    id: &str,
    mods: &[SnapshotMod],
    plugin_order: &[String],
    disabled_plugins: &[String],
) -> AppResult<InstanceDetail> {
    let mut meta = store.load_meta(id)?;
    let mut remaining = meta.mods.clone();
    let mut next = Vec::with_capacity(meta.mods.len());
    for saved in mods {
        if let Some(position) = remaining.iter().position(|entry| entry.id == saved.id) {
            let mut entry = remaining.remove(position);
            entry.enabled = saved.enabled;
            next.push(entry);
        }
    }
    // Mods added after the state was saved stay at the end (lowest priority).
    next.extend(remaining);
    meta.mods = next;
    meta.plugin_order = plugin_order.to_vec();
    meta.disabled_plugins = disabled_plugins.to_vec();
    store.save_meta(&meta)?;
    store.instance_detail(id)
}

pub fn restore(store: &Store, id: &str, snapshot_id: &str) -> AppResult<InstanceDetail> {
    store.ensure_mutable(id)?;
    let list = list(store, id)?;
    let snapshot = list
        .into_iter()
        .find(|entry| entry.id == snapshot_id)
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这份排序快照")))?;
    let detail = apply_state(
        store,
        id,
        &snapshot.mods,
        &snapshot.plugin_order,
        &snapshot.disabled_plugins,
    )?;
    Ok(detail)
}

pub fn delete(store: &Store, id: &str, snapshot_id: &str) -> AppResult<Vec<OrderSnapshot>> {
    store.ensure_mutable(id)?;
    let mut list = list(store, id)?;
    let Some(position) = list.iter().position(|entry| entry.id == snapshot_id) else {
        return Err(AppError::msg(crate::tr!("找不到这份排序快照")));
    };
    list.remove(position);
    write_json(&snapshots_path(store, id)?, &list)?;
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceMeta, ModEntry, SaveBackupSettings};

    fn mod_entry(id: &str, name: &str, enabled: bool, plugins: Vec<&str>) -> ModEntry {
        ModEntry {
            id: id.to_string(),
            name: name.to_string(),
            enabled,
            plugins: plugins.iter().map(|name| name.to_string()).collect(),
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

    fn setup() -> (tempfile::TempDir, Store, String) {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();
        let id = "i_snapshots".to_string();
        std::fs::create_dir_all(store.instance_dir(&id).unwrap().join("mods")).unwrap();
        let meta = InstanceMeta {
            id: id.clone(),
            name: "快照测试".to_string(),
            accent: "frost".to_string(),
            created_at: 0,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".to_string(),
            mods: vec![
                mod_entry("m_a", "甲", true, vec!["a.esp"]),
                mod_entry("m_b", "乙", true, vec!["b.esp"]),
            ],
            plugin_order: vec![],
            disabled_plugins: vec![],
            play_time_ms: 0,
            save_backup: SaveBackupSettings::default(),
            auto_snapshot_keep: None,
        };
        store.save_meta(&meta).unwrap();
        (temp, store, id)
    }

    #[test]
    fn auto_snapshots_dedupe_and_keep_the_newest_auto_entries() {
        let (_temp, store, id) = setup();
        assert!(record_auto(&store, &id).unwrap().is_some());
        assert!(record_auto(&store, &id).unwrap().is_none());
        let mut meta = store.load_meta(&id).unwrap();
        meta.mods[0].enabled = false;
        store.save_meta(&meta).unwrap();
        assert!(record_auto(&store, &id).unwrap().is_some());
        let snapshots = list(&store, &id).unwrap();
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].kind, "auto");
        assert_eq!(snapshots[0].mods[0].enabled, false);
        assert_eq!(snapshots[1].mods[0].enabled, true);
    }

    #[test]
    fn manual_snapshot_restores_mod_state_plugin_order_and_disabled_plugins() {
        let (_temp, store, id) = setup();
        let mut meta = store.load_meta(&id).unwrap();
        meta.disabled_plugins = vec!["b.esp".to_string()];
        meta.plugin_order = vec!["a.esp".to_string()];
        store.save_meta(&meta).unwrap();
        let saved = create_manual(&store, &id, "好用的排序").unwrap();
        assert_eq!(saved.kind, "manual");
        assert_eq!(saved.label, "好用的排序");
        assert_eq!(saved.plugin_order, vec!["a.esp".to_string()]);

        let mut changed = store.load_meta(&id).unwrap();
        changed.mods.reverse();
        changed.plugin_order = vec![];
        changed.disabled_plugins = vec![];
        store.save_meta(&changed).unwrap();
        let detail = restore(&store, &id, &saved.id).unwrap();
        assert_eq!(detail.mods[0].id, "m_b"); // display order is reversed again
        let meta = store.load_meta(&id).unwrap();
        assert_eq!(meta.plugin_order, vec!["a.esp".to_string()]);
        assert_eq!(meta.disabled_plugins, vec!["b.esp".to_string()]);

        let left = delete(&store, &id, &saved.id).unwrap();
        assert!(left.iter().all(|entry| entry.id != saved.id));
        assert!(delete(&store, &id, &saved.id).is_err());
    }

    #[test]
    fn restoring_a_snapshot_does_not_create_another_auto_snapshot() {
        let (_temp, store, id) = setup();
        assert!(record_auto(&store, &id).unwrap().is_some());
        let full = list(&store, &id).unwrap()[0].clone();
        let mut meta = store.load_meta(&id).unwrap();
        meta.mods[0].enabled = false;
        store.save_meta(&meta).unwrap();
        assert!(record_auto(&store, &id).unwrap().is_some());
        assert_eq!(list(&store, &id).unwrap().len(), 2);

        restore(&store, &id, &full.id).unwrap();
        let after = list(&store, &id).unwrap();
        assert_eq!(after.len(), 2);
        assert!(store.load_meta(&id).unwrap().mods[0].enabled);
    }

    #[test]
    fn auto_snapshot_limit_uses_instance_override() {
        let (_temp, store, id) = setup();
        assert_eq!(default_auto_snapshot_keep(&store), DEFAULT_AUTO_SNAPSHOT_KEEP);
        assert_eq!(auto_snapshot_limit(&store, &id), DEFAULT_AUTO_SNAPSHOT_KEEP);
        store.set_global_auto_snapshot_keep(7).unwrap();
        assert_eq!(default_auto_snapshot_keep(&store), 7);
        assert_eq!(auto_snapshot_limit(&store, &id), 7);
        store.set_instance_auto_snapshot_keep(&id, Some(3)).unwrap();
        assert_eq!(auto_snapshot_limit(&store, &id), 3);
        store.set_instance_auto_snapshot_keep(&id, None).unwrap();
        assert_eq!(auto_snapshot_limit(&store, &id), 7);
    }
}
