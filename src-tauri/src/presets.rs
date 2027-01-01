use std::collections::HashMap;
use std::path::PathBuf;

use crate::error::{AppError, AppResult};
use crate::model::{InstanceDetail, OrderSnapshot, Preset, PresetList, SnapshotMod};
use crate::store::Store;
use crate::util::{new_id, now_ms, read_json, write_json};

const FILE_NAME: &str = "presets.json";
const ACTIVE_FILE_NAME: &str = "preset-active.json";
const MAX_PRESETS: usize = 50;
const MAX_NAME_CHARS: usize = 60;
const MAX_NOTE_CHARS: usize = 200;

fn presets_path(store: &Store, id: &str) -> AppResult<PathBuf> {
    Ok(store.instance_dir(id)?.join(FILE_NAME))
}

pub fn list(store: &Store, id: &str) -> AppResult<Vec<Preset>> {
    let path = presets_path(store, id)?;
    if !path.is_file() {
        return Ok(Vec::new());
    }
    Ok(read_json(&path).unwrap_or_default())
}

fn write_list(store: &Store, id: &str, list: &Vec<Preset>) -> AppResult<()> {
    write_json(&presets_path(store, id)?, list)
}

fn active_path(store: &Store, id: &str) -> AppResult<PathBuf> {
    Ok(store.instance_dir(id)?.join(ACTIVE_FILE_NAME))
}

/// The preset the user last applied. Two presets can hold an identical state,
/// so matching by state alone can never tell them apart.
fn read_active(store: &Store, id: &str) -> Option<String> {
    let path = active_path(store, id).ok()?;
    if !path.is_file() {
        return None;
    }
    read_json::<String>(&path).ok()
}

fn write_active(store: &Store, id: &str, preset_id: Option<&str>) -> AppResult<()> {
    let path = active_path(store, id)?;
    match preset_id {
        Some(value) => write_json(&path, &value.to_string()),
        None => {
            if path.is_file() {
                std::fs::remove_file(path)?;
            }
            Ok(())
        }
    }
}

fn state_matches(state: &OrderSnapshot, preset: &Preset) -> bool {
    state.mods == preset.mods
        && state.plugin_order == preset.plugin_order
        && state.disabled_plugins == preset.disabled_plugins
}

fn normalize_kind(kind: &str) -> String {
    match kind.trim().to_ascii_lowercase().as_str() {
        "enb" => "enb".to_string(),
        "cs" => "cs".to_string(),
        _ => "custom".to_string(),
    }
}

/// Writes a preset state list together with the preset that currently matches
/// the instance's live state (if any).
pub fn report(store: &Store, id: &str) -> AppResult<PresetList> {
    let presets = list(store, id)?;
    let state = crate::snapshots::current_snapshot(store, id)?;
    let recorded = read_active(store, id);
    let active_id = recorded
        .and_then(|active| {
            presets
                .iter()
                .find(|preset| preset.id == active && state_matches(&state, preset))
                .map(|preset| preset.id.clone())
        })
        .or_else(|| {
            presets
                .iter()
                .find(|preset| state_matches(&state, preset))
                .map(|preset| preset.id.clone())
        });
    Ok(PresetList { presets, active_id })
}

/// Saves the current Mod order / enabled state / plugin order as a new preset.
pub fn create(store: &Store, id: &str, name: &str, kind: &str, note: &str) -> AppResult<PresetList> {
    store.ensure_mutable(id)?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::msg(crate::tr!("预设名称不能为空")));
    }
    let name: String = trimmed.chars().take(MAX_NAME_CHARS).collect();
    let mut presets = list(store, id)?;
    if presets.len() >= MAX_PRESETS {
        return Err(AppError::msg(crate::tr!("预设数量已达上限（{} 个）", MAX_PRESETS)));
    }
    if presets
        .iter()
        .any(|preset| preset.name.eq_ignore_ascii_case(&name))
    {
        return Err(AppError::msg(crate::tr!("已有同名预设：{}", name)));
    }
    let snapshot = crate::snapshots::current_snapshot(store, id)?;
    let now = now_ms();
    let preset_id = new_id("p");
    presets.push(Preset {
        id: preset_id.clone(),
        name,
        kind: normalize_kind(kind),
        note: note.trim().chars().take(MAX_NOTE_CHARS).collect(),
        created_at: now,
        updated_at: now,
        mods: snapshot.mods,
        plugin_order: snapshot.plugin_order,
        disabled_plugins: snapshot.disabled_plugins,
    });
    write_list(store, id, &presets)?;
    write_active(store, id, Some(&preset_id))?;
    report(store, id)
}

/// Switches the instance to a preset: restores its Mod order / enabled state
/// and plugin order. An automatic snapshot of the previous state is recorded
/// first, so the switch can always be rolled back from the snapshot list.
pub fn apply(store: &Store, id: &str, preset_id: &str) -> AppResult<InstanceDetail> {
    store.ensure_mutable(id)?;
    let presets = list(store, id)?;
    let preset = presets
        .into_iter()
        .find(|entry| entry.id == preset_id)
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这个预设")))?;
    let _ = crate::snapshots::record_auto(store, id);
    let detail = crate::snapshots::apply_state(
        store,
        id,
        &preset.mods,
        &preset.plugin_order,
        &preset.disabled_plugins,
    )?;
    let _ = crate::snapshots::record_auto(store, id);
    write_active(store, id, Some(&preset.id))?;
    Ok(detail)
}

/// Replaces a preset's stored state with the instance's current state.
pub fn overwrite(store: &Store, id: &str, preset_id: &str) -> AppResult<PresetList> {
    store.ensure_mutable(id)?;
    let mut presets = list(store, id)?;
    let position = presets
        .iter()
        .position(|entry| entry.id == preset_id)
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这个预设")))?;
    let snapshot = crate::snapshots::current_snapshot(store, id)?;
    let preset = &mut presets[position];
    preset.mods = snapshot.mods;
    preset.plugin_order = snapshot.plugin_order;
    preset.disabled_plugins = snapshot.disabled_plugins;
    preset.updated_at = now_ms();
    write_list(store, id, &presets)?;
    write_active(store, id, Some(preset_id))?;
    report(store, id)
}

/// Renames a preset and/or changes its note. `None` leaves a field unchanged.
pub fn edit(
    store: &Store,
    id: &str,
    preset_id: &str,
    name: Option<&str>,
    note: Option<&str>,
) -> AppResult<PresetList> {
    store.ensure_mutable(id)?;
    let mut presets = list(store, id)?;
    let position = presets
        .iter()
        .position(|entry| entry.id == preset_id)
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这个预设")))?;
    if let Some(raw) = name {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(AppError::msg(crate::tr!("预设名称不能为空")));
        }
        let next: String = trimmed.chars().take(MAX_NAME_CHARS).collect();
        if presets
            .iter()
            .enumerate()
            .any(|(index, preset)| index != position && preset.name.eq_ignore_ascii_case(&next))
        {
            return Err(AppError::msg(crate::tr!("已有同名预设：{}", next)));
        }
        presets[position].name = next;
    }
    if let Some(raw) = note {
        presets[position].note = raw.trim().chars().take(MAX_NOTE_CHARS).collect();
    }
    presets[position].updated_at = now_ms();
    write_list(store, id, &presets)?;
    report(store, id)
}

pub fn delete(store: &Store, id: &str, preset_id: &str) -> AppResult<PresetList> {
    store.ensure_mutable(id)?;
    let mut presets = list(store, id)?;
    let Some(position) = presets.iter().position(|entry| entry.id == preset_id) else {
        return Err(AppError::msg(crate::tr!("找不到这个预设")));
    };
    presets.remove(position);
    write_list(store, id, &presets)?;
    if read_active(store, id).as_deref() == Some(preset_id) {
        write_active(store, id, None)?;
    }
    report(store, id)
}

/// Merges presets from an exported instance configuration into an instance.
/// `id_map` maps the source instance's Mod ids to this instance's Mod ids, so
/// collected Mod states are remapped; Mods not installed here are dropped from
/// the preset. Name clashes get an import suffix and new ids are generated.
/// Returns `(imported, skipped)`.
pub fn import_presets(
    store: &Store,
    id: &str,
    incoming: &[Preset],
    id_map: &HashMap<String, String>,
) -> AppResult<(usize, usize)> {
    if incoming.is_empty() {
        return Ok((0, 0));
    }
    let mut presets = list(store, id)?;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let now = now_ms();
    for source in incoming {
        if presets.len() >= MAX_PRESETS {
            skipped += 1;
            continue;
        }
        let raw_name: String = source.name.trim().chars().take(MAX_NAME_CHARS).collect();
        let base = if raw_name.is_empty() {
            crate::tr!("导入的预设")
        } else {
            raw_name
        };
        let mut name = base.clone();
        let mut counter = 1usize;
        while presets
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case(&name))
        {
            let suffix = if counter == 1 {
                crate::tr!("（导入）")
            } else {
                crate::tr!("（导入 {}）", counter)
            };
            let suffix_len = suffix.chars().count();
            let max_base = MAX_NAME_CHARS.saturating_sub(suffix_len);
            let trimmed: String = base.chars().take(max_base).collect();
            name = format!("{trimmed}{suffix}");
            counter += 1;
        }
        let mods: Vec<SnapshotMod> = source
            .mods
            .iter()
            .filter_map(|item| {
                id_map.get(&item.id).map(|target| SnapshotMod {
                    id: target.clone(),
                    enabled: item.enabled,
                })
            })
            .collect();
        presets.push(Preset {
            id: new_id("p"),
            name,
            kind: normalize_kind(&source.kind),
            note: source.note.trim().chars().take(MAX_NOTE_CHARS).collect(),
            created_at: now,
            updated_at: now,
            mods,
            plugin_order: source.plugin_order.clone(),
            disabled_plugins: source.disabled_plugins.clone(),
        });
        imported += 1;
    }
    if imported > 0 {
        write_list(store, id, &presets)?;
    }
    Ok((imported, skipped))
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
        let id = "i_presets".to_string();
        std::fs::create_dir_all(store.instance_dir(&id).unwrap().join("mods")).unwrap();
        let meta = InstanceMeta {
            id: id.clone(),
            name: "预设测试".to_string(),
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
    fn creates_presets_reports_active_and_applies_a_switch() {
        let (_temp, store, id) = setup();
        let first = create(&store, &id, "ENB 夜晚", "enb", "主角 ENB").unwrap();
        assert_eq!(first.presets.len(), 1);
        assert_eq!(first.presets[0].kind, "enb");
        assert_eq!(first.presets[0].note, "主角 ENB");
        assert_eq!(first.active_id.as_deref(), Some(first.presets[0].id.as_str()));

        // Change the state: swap the Mod order, disable one Mod and pin a
        // manual plugin order, then save that as the Community Shaders preset.
        let mut meta = store.load_meta(&id).unwrap();
        meta.mods.reverse();
        meta.mods[0].enabled = false;
        meta.plugin_order = vec!["b.esp".to_string()];
        meta.disabled_plugins = vec!["a.esp".to_string()];
        store.save_meta(&meta).unwrap();
        assert!(report(&store, &id).unwrap().active_id.is_none());

        let second = create(&store, &id, "CS 预设", "cs", "").unwrap();
        assert_eq!(second.presets.len(), 2);
        assert_eq!(second.active_id.as_deref(), Some(second.presets[1].id.as_str()));

        let detail = apply(&store, &id, &first.presets[0].id).unwrap();
        assert_eq!(detail.mods[0].id, "m_b");
        let meta = store.load_meta(&id).unwrap();
        assert_eq!(meta.mods[0].id, "m_a");
        assert!(meta.mods.iter().all(|entry| entry.enabled));
        assert!(meta.plugin_order.contains(&"a.esp".to_string()));
        assert!(meta.disabled_plugins.is_empty());
        assert_eq!(report(&store, &id).unwrap().active_id.as_deref(), Some(first.presets[0].id.as_str()));

        // The switch leaves an automatic snapshot of the previous state.
        let snapshots = crate::snapshots::list(&store, &id).unwrap();
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].kind, "auto");
        assert!(snapshots.iter().any(|entry| entry.mods[0].enabled == false));
    }

    #[test]
    fn overwrites_edits_and_deletes_presets() {
        let (_temp, store, id) = setup();
        let created = create(&store, &id, "第一版", "custom", "").unwrap();
        let preset_id = created.presets[0].id.clone();

        let mut meta = store.load_meta(&id).unwrap();
        meta.mods[0].enabled = false;
        store.save_meta(&meta).unwrap();
        let after = overwrite(&store, &id, &preset_id).unwrap();
        assert_eq!(after.active_id.as_deref(), Some(preset_id.as_str()));
        assert_eq!(after.presets[0].mods[0].enabled, false);

        let edited = edit(&store, &id, &preset_id, Some("改名了"), Some("备注")).unwrap();
        assert_eq!(edited.presets[0].name, "改名了");
        assert_eq!(edited.presets[0].note, "备注");
        assert!(edit(&store, &id, &preset_id, Some("  "), None).is_err());

        assert!(create(&store, &id, "", "enb", "").is_err());
        let dup = create(&store, &id, "另一个", "weird", "").unwrap();
        assert_eq!(dup.presets[1].kind, "custom");
        assert!(create(&store, &id, "另一个", "cs", "").is_err());

        let left = delete(&store, &id, &preset_id).unwrap();
        assert_eq!(left.presets.len(), 1);
        assert!(delete(&store, &id, &preset_id).is_err());
        assert!(apply(&store, &id, &preset_id).is_err());
    }

    #[test]
    fn tracks_identical_presets_by_last_applied() {
        let (_temp, store, id) = setup();
        let first = create(&store, &id, "预设一", "enb", "").unwrap();
        let second = create(&store, &id, "预设二", "enb", "").unwrap();
        assert_eq!(
            second.active_id.as_deref(),
            Some(second.presets[1].id.as_str())
        );

        // 两个预设的状态完全相同，切换后应按最近应用的预设显示「使用中」。
        apply(&store, &id, &first.presets[0].id).unwrap();
        assert_eq!(
            report(&store, &id).unwrap().active_id.as_deref(),
            Some(first.presets[0].id.as_str())
        );
        apply(&store, &id, &second.presets[1].id).unwrap();
        assert_eq!(
            report(&store, &id).unwrap().active_id.as_deref(),
            Some(second.presets[1].id.as_str())
        );
    }
}
