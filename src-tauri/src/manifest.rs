use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::error::{AppError, AppResult, ResultExt};
use crate::inifile::{ensure_save_path, virtual_save_folder};
use crate::model::{
    InstanceImportPreview, InstanceImportResult, InstanceManifest, ManifestIni, ManifestMod,
    INSTANCE_MANIFEST_FORMAT, INSTANCE_MANIFEST_VERSION,
};
use crate::presets;
use crate::store::Store;
use crate::util::{now_ms, read_text, write_text};

const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;
const MAX_INI_BYTES: usize = 1024 * 1024;

fn read_ini_file(path: &Path) -> Option<String> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_INI_BYTES as u64 {
        return None;
    }
    read_text(path).ok()
}

fn read_instance_ini(dir: &Path) -> Option<ManifestIni> {
    let config = dir.join("config");
    let skyrim_ini = read_ini_file(&config.join("Skyrim.ini"));
    let skyrim_prefs_ini = read_ini_file(&config.join("SkyrimPrefs.ini"));
    if skyrim_ini.is_none() && skyrim_prefs_ini.is_none() {
        return None;
    }
    Some(ManifestIni {
        skyrim_ini,
        skyrim_prefs_ini,
    })
}

/// Builds the portable configuration of one instance. It carries Mod metadata,
/// enabled state and order, the effective plugin order, disabled plugins,
/// presets and the instance INI files, but never Mod files or saves.
pub fn export(store: &Store, id: &str) -> AppResult<InstanceManifest> {
    let meta = store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    let detail = store.instance_detail(id)?;
    let save_mode = meta.effective_save_mode();
    let mods = meta
        .mods
        .iter()
        .rev()
        .map(|entry| ManifestMod {
            id: entry.id.clone(),
            name: entry.name.clone(),
            enabled: entry.enabled,
            plugins: entry.plugins.clone(),
            source_archive: entry.source_archive.clone(),
            file_count: entry.file_count,
            size_bytes: entry.size_bytes,
            root_file_count: entry.root_file_count,
            installed_at: entry.installed_at,
            nexus_mod_id: entry.nexus_mod_id.clone(),
            nexus_version: entry.nexus_version.clone(),
        })
        .collect();
    Ok(InstanceManifest {
        format: INSTANCE_MANIFEST_FORMAT.to_string(),
        version: INSTANCE_MANIFEST_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: now_ms(),
        name: meta.name,
        accent: meta.accent,
        save_mode,
        mods,
        plugin_order: detail.active_plugins,
        disabled_plugins: meta.disabled_plugins,
        presets: presets::list(store, id)?,
        ini: read_instance_ini(&dir),
    })
}

/// File-name-safe prefix derived from an instance name: invalid Windows file
/// name characters are replaced and the length is bounded.
pub fn file_prefix(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .take(60)
        .collect();
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if cleaned.is_empty() {
        "instance".to_string()
    } else {
        cleaned.to_string()
    }
}

/// Default file name offered when exporting an instance configuration.
pub fn default_file_name(name: &str) -> String {
    format!("{}-hsl-config.json", file_prefix(name))
}

/// Parses and validates an exported configuration file.
pub fn parse(text: &str) -> AppResult<InstanceManifest> {
    let mut manifest: InstanceManifest = serde_json::from_str(text).map_err(|error| {
        AppError::msg(crate::tr!("实例配置文件格式无法识别：{}", error))
    })?;
    if manifest.format != INSTANCE_MANIFEST_FORMAT {
        return Err(AppError::msg(crate::tr!(
            "这不是花际启动器导出的实例配置文件"
        )));
    }
    if manifest.version != INSTANCE_MANIFEST_VERSION {
        return Err(AppError::msg(crate::tr!(
            "不支持的实例配置文件版本（v{}），当前只支持 v{}",
            manifest.version,
            INSTANCE_MANIFEST_VERSION
        )));
    }
    if let Some(ini) = &manifest.ini {
        for (label, value) in [
            ("Skyrim.ini", &ini.skyrim_ini),
            ("SkyrimPrefs.ini", &ini.skyrim_prefs_ini),
        ] {
            if let Some(value) = value {
                if value.len() > MAX_INI_BYTES {
                    return Err(AppError::msg(crate::tr!(
                        "配置文件中的 {} 超过 1 MB，已拒绝导入",
                        label
                    )));
                }
                if value.contains('\0') {
                    return Err(AppError::msg(crate::tr!(
                        "配置文件中的 {} 含有无效字符",
                        label
                    )));
                }
            }
        }
    }
    manifest.mods.retain(|item| !item.name.trim().is_empty());
    Ok(manifest)
}

pub fn read_file(path: &Path) -> AppResult<InstanceManifest> {
    let metadata = fs::metadata(path)
        .with_context(|| crate::tr!("无法读取 {}", path.display()))?;
    if !metadata.is_file() {
        return Err(AppError::msg(crate::tr!("请选择有效的实例配置文件")));
    }
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(AppError::msg(crate::tr!(
            "实例配置文件过大（{} 字节），已拒绝导入",
            metadata.len()
        )));
    }
    let text = read_text(path)?;
    parse(&text)
}

/// Matches manifest Mods to target Mods by name (case-insensitive, trimmed).
/// Each target Mod can be matched at most once, so duplicate names map in order.
fn match_mods(target: &[crate::model::ModEntry], manifest: &[ManifestMod]) -> Vec<Option<usize>> {
    let mut used = vec![false; target.len()];
    let mut result = Vec::with_capacity(manifest.len());
    for item in manifest {
        let name = item.name.trim();
        let found = target.iter().enumerate().position(|(index, entry)| {
            !used[index] && entry.name.trim().eq_ignore_ascii_case(name)
        });
        if let Some(index) = found {
            used[index] = true;
        }
        result.push(found);
    }
    result
}

fn ini_file_names(ini: &Option<ManifestIni>) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(ini) = ini {
        if ini.skyrim_ini.as_deref().is_some_and(|text| !text.trim().is_empty()) {
            names.push("Skyrim.ini".to_string());
        }
        if ini.skyrim_prefs_ini.as_deref().is_some_and(|text| !text.trim().is_empty()) {
            names.push("SkyrimPrefs.ini".to_string());
        }
    }
    names
}

pub fn preview(store: &Store, id: &str, manifest: &InstanceManifest) -> AppResult<InstanceImportPreview> {
    let target = store.load_meta(id)?;
    let matches = match_mods(&target.mods, &manifest.mods);
    let mut matched_mods = 0usize;
    let mut enabled_changes = 0usize;
    let mut missing_mods = Vec::new();
    for (item, found) in manifest.mods.iter().zip(matches.iter()) {
        match found {
            Some(index) => {
                matched_mods += 1;
                if target.mods[*index].enabled != item.enabled {
                    enabled_changes += 1;
                }
            }
            None => missing_mods.push(item.name.clone()),
        }
    }
    let extra_mods = target.mods.len().saturating_sub(matched_mods);
    let ini_files = ini_file_names(&manifest.ini);
    let mut warnings = Vec::new();
    if !missing_mods.is_empty() {
        warnings.push(crate::tr!(
            "有 {} 个 Mod 在当前实例中未安装，它们的启用状态与排序会被跳过",
            missing_mods.len()
        ));
    }
    if extra_mods > 0 {
        warnings.push(crate::tr!(
            "当前实例另有 {} 个未包含在配置里的 Mod，导入后会保留并排在列表末尾",
            extra_mods
        ));
    }
    if manifest.save_mode != target.effective_save_mode() {
        warnings.push(crate::tr!(
            "导入不会更改当前实例的存档来源、存档文件与已安装的 Mod 文件"
        ));
    }
    Ok(InstanceImportPreview {
        source_name: manifest.name.clone(),
        exported_at: manifest.exported_at,
        app_version: manifest.app_version.clone(),
        target_name: target.name,
        total_mods: manifest.mods.len(),
        matched_mods,
        missing_mods,
        extra_mods,
        enabled_changes,
        preset_count: manifest.presets.len(),
        has_ini: !ini_files.is_empty(),
        ini_files,
        warnings,
    })
}

fn apply_ini(store: &Store, id: &str, ini: &Option<ManifestIni>) -> AppResult<(bool, Option<String>)> {
    let Some(ini) = ini else {
        return Ok((false, None));
    };
    let files: Vec<(&str, &str)> = [
        ("Skyrim.ini", ini.skyrim_ini.as_deref()),
        ("SkyrimPrefs.ini", ini.skyrim_prefs_ini.as_deref()),
    ]
    .into_iter()
    .filter_map(|(name, text)| {
        text.filter(|value| !value.trim().is_empty())
            .map(|value| (name, value))
    })
    .collect();
    if files.is_empty() {
        return Ok((false, None));
    }
    let dir = store.instance_dir(id)?;
    let config_dir = dir.join("config");
    fs::create_dir_all(&config_dir)
        .with_context(|| crate::tr!("无法创建目录 {}", config_dir.display()))?;

    // Keep a copy of every INI file being replaced under config/ini-backups/.
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup_root = config_dir.join("ini-backups");
    let mut backup_dir = backup_root.join(&stamp);
    let mut suffix = 1usize;
    while backup_dir.exists() {
        backup_dir = backup_root.join(format!("{stamp}-{suffix}"));
        suffix += 1;
    }
    let mut backed_up = false;
    for (name, _) in &files {
        let existing = config_dir.join(name);
        if existing.is_file() {
            fs::create_dir_all(&backup_dir)?;
            fs::copy(&existing, backup_dir.join(name))
                .with_context(|| crate::tr!("无法备份 {}", existing.display()))?;
            backed_up = true;
        }
    }

    for (name, text) in &files {
        let target = config_dir.join(name);
        write_text(&target, text)?;
        if *name == "Skyrim.ini" {
            // The source INI references the source instance's virtual save
            // folder; always point it at this instance's own folder.
            ensure_save_path(&target, &virtual_save_folder(id))?;
        }
    }
    Ok((
        true,
        backed_up.then(|| backup_dir.to_string_lossy().to_string()),
    ))
}

/// Applies an exported configuration to an instance. Only matched Mods get
/// their enabled state and order from the manifest; Mods that are not
/// installed here are skipped, and Mods only present here stay at the end.
pub fn import(
    store: &Store,
    id: &str,
    manifest: &InstanceManifest,
    import_ini: bool,
) -> AppResult<InstanceImportResult> {
    store.ensure_mutable(id)?;
    let mut meta = store.load_meta(id)?;
    let matches = match_mods(&meta.mods, &manifest.mods);

    // Snapshot the state before importing, so the user can roll back.
    let _ = crate::snapshots::record_auto(store, id);

    let mut used = vec![false; meta.mods.len()];
    let mut id_map: HashMap<String, String> = HashMap::new();
    let mut ordered: Vec<crate::model::ModEntry> = Vec::with_capacity(meta.mods.len());
    for (item, found) in manifest.mods.iter().zip(matches.iter()) {
        let Some(index) = found else { continue };
        if used[*index] {
            continue;
        }
        used[*index] = true;
        let mut entry = meta.mods[*index].clone();
        entry.enabled = item.enabled;
        if !item.id.trim().is_empty() {
            id_map.entry(item.id.clone()).or_insert_with(|| entry.id.clone());
        }
        ordered.push(entry);
    }
    // Untouched Mods keep their previous display order (highest priority first).
    for (index, entry) in meta.mods.iter().enumerate().rev() {
        if !used[index] {
            ordered.push(entry.clone());
        }
    }
    // `ordered` is display order (highest priority first); storage is reversed.
    ordered.reverse();
    meta.mods = ordered;

    // Disabled plugins come from the manifest, minus official masters (which
    // can never be disabled) and duplicates.
    let mut disabled: Vec<String> = Vec::new();
    let mut seen_disabled: HashSet<String> = HashSet::new();
    for plugin in &manifest.disabled_plugins {
        let name = plugin.trim();
        if name.is_empty()
            || crate::plugins::OFFICIAL_ORDER.contains(&name.to_ascii_lowercase().as_str())
        {
            continue;
        }
        if seen_disabled.insert(name.to_ascii_lowercase()) {
            disabled.push(name.to_string());
        }
    }
    meta.disabled_plugins = disabled;

    // Recompute the active plugins of the updated Mod list with automatic
    // order, then apply the manifest's order among the plugins that exist here.
    meta.plugin_order.clear();
    let base = store.base_info();
    let global_active = crate::base::read_global_active_plugins();
    let base_plugins = base.as_ref().map(|info| info.plugins.as_slice()).unwrap_or(&[]);
    let auto = crate::plugins::compute_load_order_with_prefs(
        base_plugins,
        &meta.mods,
        global_active.as_ref(),
        &meta.plugin_order,
        &meta.disabled_plugins,
    );
    let active = auto.order;
    let lower_to_name: HashMap<String, String> = active
        .iter()
        .map(|name| (name.to_ascii_lowercase(), name.clone()))
        .collect();
    let mut next: Vec<String> = Vec::with_capacity(active.len());
    let mut seen: HashSet<String> = HashSet::new();
    let mut matched_any = false;
    for name in &manifest.plugin_order {
        let lower = name.to_ascii_lowercase();
        if let Some(actual) = lower_to_name.get(&lower) {
            if seen.insert(lower) {
                next.push(actual.clone());
                matched_any = true;
            }
        }
    }
    if matched_any {
        for name in &active {
            if seen.insert(name.to_ascii_lowercase()) {
                next.push(name.clone());
            }
        }
        meta.plugin_order = next;
    }

    store.save_meta(&meta)?;

    let (imported_presets, skipped_presets) =
        presets::import_presets(store, id, &manifest.presets, &id_map)?;

    let (ini_imported, ini_backup_dir) = if import_ini {
        apply_ini(store, id, &manifest.ini)?
    } else {
        (false, None)
    };

    let _ = crate::snapshots::record_auto(store, id);

    Ok(InstanceImportResult {
        matched_mods: matches.iter().filter(|found| found.is_some()).count(),
        missing_mods: matches.iter().filter(|found| found.is_none()).count(),
        imported_presets,
        skipped_presets,
        ini_imported,
        ini_backup_dir,
        detail: store.instance_detail(id)?,
    })
}

pub fn import_path(
    store: &Store,
    id: &str,
    path: &Path,
    import_ini: bool,
) -> AppResult<InstanceImportResult> {
    let manifest = read_file(path)?;
    import(store, id, &manifest, import_ini)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceMeta, ModEntry, SaveBackupSettings};
    use std::path::PathBuf;

    fn mod_entry(id: &str, name: &str, enabled: bool, plugins: Vec<&str>) -> ModEntry {
        ModEntry {
            id: id.to_string(),
            name: name.to_string(),
            enabled,
            plugins: plugins.iter().map(|name| name.to_string()).collect(),
            file_count: 1,
            size_bytes: 10,
            root_file_count: 0,
            source_archive: format!("{name}.zip"),
            installed_at: 1,
            plugin_headers: vec![],
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        }
    }

    fn setup_instance(store: &Store, id: &str, name: &str, mods: Vec<ModEntry>) -> PathBuf {
        let dir = store.instance_dir(id).unwrap();
        for sub in ["mods", "saves", "config", "logs", "overwrite/data", "overwrite/root", "backups/saves"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let meta = InstanceMeta {
            id: id.to_string(),
            name: name.to_string(),
            accent: "frost".to_string(),
            created_at: 0,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".to_string(),
            mods,
            plugin_order: vec![],
            disabled_plugins: vec![],
            play_time_ms: 0,
            save_backup: SaveBackupSettings::default(),
            auto_snapshot_keep: None,
        };
        store.save_meta(&meta).unwrap();
        dir
    }

    fn setup_store() -> (tempfile::TempDir, Store) {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();
        (temp, store)
    }

    #[test]
    fn export_captures_mod_order_plugins_presets_and_ini() {
        let (_temp, store) = setup_store();
        let dir = setup_instance(
            &store,
            "i_source",
            "来源实例",
            vec![
                mod_entry("m_b", "乙", false, vec!["b.esp"]),
                mod_entry("m_a", "甲", true, vec!["a.esp"]),
            ],
        );
        write_text(&dir.join("config").join("Skyrim.ini"), "[General]\nsLocalSavePath=Saves\\__HSL_i_source__\\\n").unwrap();
        write_text(&dir.join("config").join("SkyrimPrefs.ini"), "[Display]\niSize W=1920\n").unwrap();
        presets::create(&store, "i_source", "ENB", "enb", "备注").unwrap();

        let manifest = export(&store, "i_source").unwrap();
        assert_eq!(manifest.format, INSTANCE_MANIFEST_FORMAT);
        assert_eq!(manifest.version, INSTANCE_MANIFEST_VERSION);
        assert_eq!(manifest.name, "来源实例");
        // Display order: highest priority first.
        assert_eq!(manifest.mods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["甲", "乙"]);
        assert!(manifest.mods[0].enabled);
        assert!(!manifest.mods[1].enabled);
        // 乙 is disabled, so only 甲's plugin is part of the active order.
        assert_eq!(manifest.plugin_order, vec!["a.esp"]);
        assert_eq!(manifest.presets.len(), 1);
        let ini = manifest.ini.as_ref().unwrap();
        assert!(ini.skyrim_ini.as_ref().unwrap().contains("__HSL_i_source__"));
        assert!(ini.skyrim_prefs_ini.as_ref().unwrap().contains("iSize W=1920"));
    }

    #[test]
    fn parse_rejects_foreign_or_newer_files() {
        let mut manifest = InstanceManifest {
            format: "other".to_string(),
            version: 1,
            app_version: String::new(),
            exported_at: 0,
            name: String::new(),
            accent: String::new(),
            save_mode: String::new(),
            mods: vec![],
            plugin_order: vec![],
            disabled_plugins: vec![],
            presets: vec![],
            ini: None,
        };
        let foreign = serde_json::to_string(&manifest).unwrap();
        assert!(parse(&foreign).is_err());
        manifest.format = INSTANCE_MANIFEST_FORMAT.to_string();
        manifest.version = INSTANCE_MANIFEST_VERSION + 1;
        let newer = serde_json::to_string(&manifest).unwrap();
        assert!(parse(&newer).is_err());
        manifest.version = INSTANCE_MANIFEST_VERSION;
        manifest.ini = Some(ManifestIni {
            skyrim_ini: Some("x\0y".to_string()),
            skyrim_prefs_ini: None,
        });
        let invalid = serde_json::to_string(&manifest).unwrap();
        assert!(parse(&invalid).is_err());
    }

    #[test]
    fn import_matches_mods_remaps_presets_and_rewrites_save_path() {
        let (_temp, store) = setup_store();
        let source_dir = setup_instance(
            &store,
            "i_source",
            "来源实例",
            vec![
                mod_entry("m_sb", "乙", false, vec!["b.esp"]),
                mod_entry("m_sa", "甲", true, vec!["a.esp"]),
            ],
        );
        write_text(
            &source_dir.join("config").join("Skyrim.ini"),
            "[General]\nsLocalSavePath=Saves\\__HSL_i_source__\\\n[Display]\niMaxAnisotropy=16\n",
        )
        .unwrap();
        presets::create(&store, "i_source", "ENB", "enb", "备注").unwrap();
        let manifest = export(&store, "i_source").unwrap();

        let target_dir = setup_instance(
            &store,
            "i_target",
            "目标实例",
            vec![
                mod_entry("m_c", "丙", false, vec!["c.esp"]),
                mod_entry("m_ta", "甲", false, vec!["a.esp"]),
                mod_entry("m_d", "丁", true, vec!["d.esp"]),
            ],
        );
        write_text(&target_dir.join("config").join("Skyrim.ini"), "[General]\nsLocalSavePath=Saves\\old\\\n").unwrap();
        presets::create(&store, "i_target", "ENB", "enb", "").unwrap();

        let preview = preview(&store, "i_target", &manifest).unwrap();
        assert_eq!(preview.total_mods, 2);
        assert_eq!(preview.matched_mods, 1);
        assert_eq!(preview.missing_mods, vec!["乙".to_string()]);
        assert_eq!(preview.extra_mods, 2);
        assert_eq!(preview.enabled_changes, 1);
        assert_eq!(preview.preset_count, 1);
        assert!(preview.has_ini);
        assert_eq!(preview.ini_files, vec!["Skyrim.ini".to_string()]);
        assert!(!preview.warnings.is_empty());

        let result = import(&store, "i_target", &manifest, true).unwrap();
        assert_eq!(result.matched_mods, 1);
        assert_eq!(result.missing_mods, 1);
        assert_eq!(result.imported_presets, 1);
        assert_eq!(result.skipped_presets, 0);
        assert!(result.ini_imported);
        assert!(result.ini_backup_dir.is_some());

        let meta = store.load_meta("i_target").unwrap();
        // Display order: matched manifest Mods first, then untouched Mods in
        // their previous display order (丁, 丙).
        let names: Vec<&str> = meta.mods.iter().rev().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["甲", "丁", "丙"]);
        assert!(meta.mods.iter().find(|m| m.name == "甲").unwrap().enabled);
        assert!(meta.mods.iter().find(|m| m.name == "丙").unwrap().enabled == false);
        assert!(meta.mods.iter().find(|m| m.name == "丁").unwrap().enabled);
        // Manual plugin order starts from the manifest order; the extra
        // enabled Mod's plugin is appended so it stays active (丙 is disabled).
        assert_eq!(meta.plugin_order, vec!["a.esp", "d.esp"]);

        let imported_presets = presets::list(&store, "i_target").unwrap();
        assert_eq!(imported_presets.len(), 2);
        let imported = imported_presets
            .iter()
            .find(|p| p.name == "ENB（导入）")
            .expect("clashing preset gets import suffix");
        assert_eq!(imported.note, "备注");
        // Source preset referenced m_sa (甲, remapped to m_ta) and m_sb (乙,
        // missing here and therefore dropped).
        let target_mod_id = meta.mods.iter().find(|m| m.name == "甲").unwrap().id.clone();
        assert_eq!(imported.mods.len(), 1);
        assert_eq!(imported.mods[0].id, target_mod_id);
        assert!(imported.mods[0].enabled);

        // INI imported, save path rewritten to the target instance, old INI backed up.
        let ini = read_text(&target_dir.join("config").join("Skyrim.ini")).unwrap();
        assert!(ini.contains("__HSL_i_target__"));
        assert!(!ini.contains("__HSL_i_source__"));
        assert!(ini.contains("iMaxAnisotropy=16"));
        let backup_dir = PathBuf::from(result.ini_backup_dir.unwrap());
        assert!(backup_dir.is_dir());
        let backed = read_text(&backup_dir.join("Skyrim.ini")).unwrap();
        assert!(backed.contains("Saves\\old\\"));

        // Importing again does not duplicate the preset, and an import without
        // INI leaves the target INI untouched.
        write_text(&target_dir.join("config").join("Skyrim.ini"), "[General]\nsLocalSavePath=Saves\\keep\\\n").unwrap();
        let second = import(&store, "i_target", &manifest, false).unwrap();
        assert_eq!(second.imported_presets, 1);
        assert!(!second.ini_imported);
        let ini = read_text(&target_dir.join("config").join("Skyrim.ini")).unwrap();
        assert!(ini.contains("Saves\\keep\\"));
        assert_eq!(presets::list(&store, "i_target").unwrap().len(), 3);
    }
}
