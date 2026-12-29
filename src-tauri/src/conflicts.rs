use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::model::{
    InstanceDetail, InstanceMeta, ModConflict, ModConflictProvider, ModConflictReport,
    ModConflictSummary, PluginOrderEntry, PluginOrderReport,
};
use crate::store::Store;
use crate::util::{now_ms, read_json, write_json};

/// Cap the returned conflict rows so an extreme instance cannot produce an
/// unbounded payload. `conflict_count` still reports the full number.
const MAX_CONFLICT_ROWS: usize = 5000;
/// Bump when the scan result changes so old cache files are ignored.
const CONFLICT_CACHE_VERSION: u32 = 1;
const CONFLICT_CACHE_FILE: &str = "conflicts-cache.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConflictCache {
    version: u32,
    signature: String,
    computed_at: i64,
    report: ModConflictReport,
}

/// A cheap fingerprint of everything the conflict scan depends on: which Mods
/// exist, their enabled state and order, their recorded sizes, and the mtimes
/// of their data/root directories (to notice files changed outside the UI).
fn conflict_signature(meta: &InstanceMeta, dir: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    CONFLICT_CACHE_VERSION.hash(&mut hasher);
    for entry in &meta.mods {
        entry.id.hash(&mut hasher);
        entry.enabled.hash(&mut hasher);
        entry.file_count.hash(&mut hasher);
        entry.size_bytes.hash(&mut hasher);
        entry.root_file_count.hash(&mut hasher);
        for layer in ["data", "root"] {
            if let Ok(metadata) = fs::metadata(dir.join("mods").join(&entry.id).join(layer)) {
                if let Ok(modified) = metadata.modified() {
                    if let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH) {
                        duration.as_nanos().hash(&mut hasher);
                    }
                }
            }
        }
    }
    format!("{:016x}", hasher.finish())
}

struct Slot {
    /// Display path (original casing) of the highest-priority provider seen so
    /// far.
    display: String,
    /// `(index in meta.mods, size in bytes)`, in scan order (low -> high).
    providers: Vec<(usize, u64)>,
}

fn walk_files(dir: &Path, prefix: &str, out: &mut Vec<(String, u64)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}\\{name}")
        };
        if file_type.is_dir() {
            walk_files(&entry.path(), &rel, out);
        } else if file_type.is_file() {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push((rel, size));
        }
    }
}

/// Scans the enabled Mods of an instance for files at the same relative path.
///
/// Both the `data` and `root` layer are compared separately (a file in
/// `data\...` never conflicts with a file in the game root). Windows paths are
/// case-insensitive, so the comparison key is the lower-cased relative path.
/// Provider order follows the instance priority: later entries in
/// `meta.mods` (lowest -> highest priority) win, which is the Mod at the top
/// of the Mod list in the UI.
pub fn scan_mod_conflicts(store: &Store, id: &str) -> AppResult<ModConflictReport> {
    scan_mod_conflicts_cached(store, id, false)
}

/// Same scan, ignoring any cached report (the manual refresh button).
pub fn scan_mod_conflicts_force(store: &Store, id: &str) -> AppResult<ModConflictReport> {
    scan_mod_conflicts_cached(store, id, true)
}

fn scan_mod_conflicts_cached(
    store: &Store,
    id: &str,
    force: bool,
) -> AppResult<ModConflictReport> {
    let meta = store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    let signature = conflict_signature(&meta, &dir);
    let cache_path = dir.join(CONFLICT_CACHE_FILE);
    if !force {
        if let Ok(cache) = read_json::<ConflictCache>(&cache_path) {
            if cache.version == CONFLICT_CACHE_VERSION && cache.signature == signature {
                return Ok(cache.report);
            }
        }
    }
    let report = scan_mod_conflicts_uncached(store, id)?;
    let _ = write_json(
        &cache_path,
        &ConflictCache {
            version: CONFLICT_CACHE_VERSION,
            signature,
            computed_at: now_ms(),
            report: report.clone(),
        },
    );
    Ok(report)
}

fn scan_mod_conflicts_uncached(store: &Store, id: &str) -> AppResult<ModConflictReport> {
    let meta = store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    let total = meta.mods.len();

    let mut by_key: HashMap<(u8, String), Slot> = HashMap::new();
    let mut scanned_files = 0usize;

    for (index, entry) in meta.mods.iter().enumerate() {
        if !entry.enabled {
            continue;
        }
        for (layer_tag, layer_name) in [(0u8, "data"), (1u8, "root")] {
            let layer_dir = dir.join("mods").join(&entry.id).join(layer_name);
            if !layer_dir.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            walk_files(&layer_dir, "", &mut files);
            for (rel, size) in files {
                scanned_files += 1;
                let key = (layer_tag, rel.to_lowercase());
                let slot = by_key.entry(key).or_insert_with(|| Slot {
                    display: rel.clone(),
                    providers: Vec::new(),
                });
                // The scan goes low -> high, so the last display wins.
                slot.display = rel;
                slot.providers.push((index, size));
            }
        }
    }

    let mut per_mod_total = vec![0usize; total];
    let mut per_mod_won = vec![0usize; total];
    let mut conflicts: Vec<ModConflict> = Vec::new();
    let mut different_size_count = 0usize;

    for ((layer_tag, _), slot) in &by_key {
        if slot.providers.len() < 2 {
            continue;
        }
        // Highest priority = largest index in meta.mods (last wins).
        let mut providers = slot.providers.clone();
        providers.sort_by(|a, b| b.0.cmp(&a.0));
        let (winner_index, winner_size) = providers[0];
        let different_size = providers.iter().any(|(_, size)| *size != winner_size);
        if different_size {
            different_size_count += 1;
        }
        for (index, _) in &providers {
            per_mod_total[*index] += 1;
        }
        per_mod_won[winner_index] += 1;

        let provider_models: Vec<ModConflictProvider> = providers
            .iter()
            .map(|(index, size)| ModConflictProvider {
                mod_id: meta.mods[*index].id.clone(),
                mod_name: meta.mods[*index].name.clone(),
                priority: total - *index,
                size_bytes: *size,
            })
            .collect();

        conflicts.push(ModConflict {
            layer: if *layer_tag == 0 { "data" } else { "root" }.to_string(),
            path: if *layer_tag == 0 {
                format!("Data\\{}", slot.display)
            } else {
                slot.display.clone()
            },
            winner_mod_id: meta.mods[winner_index].id.clone(),
            winner_mod_name: meta.mods[winner_index].name.clone(),
            winner_priority: total - winner_index,
            different_size,
            providers: provider_models,
        });
    }

    conflicts.sort_by(|a, b| {
        b.different_size
            .cmp(&a.different_size)
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
    let conflict_count = conflicts.len();
    let mut truncated = false;
    if conflicts.len() > MAX_CONFLICT_ROWS {
        conflicts.truncate(MAX_CONFLICT_ROWS);
        truncated = true;
    }

    let mut mods: Vec<ModConflictSummary> = (0..total)
        .filter(|index| per_mod_total[*index] > 0)
        .map(|index| ModConflictSummary {
            mod_id: meta.mods[index].id.clone(),
            mod_name: meta.mods[index].name.clone(),
            priority: total - index,
            conflict_count: per_mod_total[index],
            won_count: per_mod_won[index],
        })
        .collect();
    mods.sort_by_key(|summary| summary.priority);

    Ok(ModConflictReport {
        enabled_mod_count: meta.mods.iter().filter(|m| m.enabled).count(),
        scanned_files,
        unique_paths: by_key.len(),
        conflict_count,
        different_size_count,
        truncated,
        mods,
        conflicts,
    })
}

/// Lists the computed plugin (ESP / ESL) load order for an instance.
///
/// The order itself comes from `compute_load_order` (`detail.active_plugins`).
/// For every plugin we also report which enabled Mod provides it, whether its
/// header is flagged light, and whether multiple Mods provide the same name
/// (only the highest priority one is loaded by the game).
pub fn scan_plugin_order(store: &Store, id: &str) -> AppResult<PluginOrderReport> {
    let detail = store.instance_detail(id)?;
    let meta = store.load_meta(id)?;
    let entries: Vec<PluginOrderEntry> = detail
        .active_plugins
        .iter()
        .enumerate()
        .map(|(position, name)| plugin_order_entry(&detail, name, position + 1))
        .collect();
    let duplicated_count = entries.iter().filter(|entry| entry.duplicate).count();
    let disabled: Vec<PluginOrderEntry> = meta
        .disabled_plugins
        .iter()
        .filter(|name| {
            !detail
                .active_plugins
                .iter()
                .any(|active| active.eq_ignore_ascii_case(name))
        })
        .map(|name| plugin_order_entry(&detail, name, 0))
        .collect();
    let total = entries.len();
    Ok(PluginOrderReport {
        total,
        duplicated_count,
        manual: !meta.plugin_order.is_empty(),
        entries,
        disabled,
    })
}

fn plugin_order_entry(detail: &InstanceDetail, name: &str, index: usize) -> PluginOrderEntry {
    // `detail.mods` is display order: highest priority first.
    let providers: Vec<_> = detail
        .mods
        .iter()
        .filter(|entry| {
            entry.enabled
                && entry
                    .plugins
                    .iter()
                    .any(|plugin| plugin.eq_ignore_ascii_case(name))
        })
        .collect();

    let (is_light, master_count) = if let Some(first) = providers.first() {
        first
            .effective_plugin_headers()
            .into_iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| (header.is_light, header.masters.len()))
            .unwrap_or((false, 0))
    } else if let Some(base) = detail.base.as_ref() {
        base.plugins
            .iter()
            .find(|plugin| plugin.name.eq_ignore_ascii_case(name))
            .map(|plugin| (plugin.is_light, plugin.masters.len()))
            .unwrap_or((false, 0))
    } else {
        (false, 0)
    };

    PluginOrderEntry {
        index,
        name: name.to_string(),
        source_mod_id: providers.first().map(|entry| entry.id.clone()),
        source_mod_name: providers.first().map(|entry| entry.name.clone()),
        is_light,
        master_count,
        provider_mod_names: providers
            .iter()
            .map(|entry| entry.name.clone())
            .collect(),
        duplicate: providers.len() > 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceMeta, ModEntry, PluginRef, SaveBackupSettings};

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

    fn setup(mods: Vec<ModEntry>) -> (tempfile::TempDir, Store, String) {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().join("data"));
        store.ensure_root().unwrap();
        let id = "i_conflicts".to_string();
        let dir = store.instance_dir(&id).unwrap();
        fs::create_dir_all(dir.join("mods")).unwrap();
        let meta = InstanceMeta {
            id: id.clone(),
            name: "冲突测试".to_string(),
            accent: "frost".to_string(),
            created_at: 0,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".to_string(),
            mods,
            plugin_order: Vec::new(),
            disabled_plugins: Vec::new(),
            play_time_ms: 0,
            save_backup: SaveBackupSettings::default(),
            auto_snapshot_keep: None,
        };
        store.save_meta(&meta).unwrap();
        (temp, store, id)
    }

    fn write_mod_file(store: &Store, id: &str, mod_id: &str, layer: &str, rel: &str, size: usize) {
        let path = store
            .instance_dir(id)
            .unwrap()
            .join("mods")
            .join(mod_id)
            .join(layer)
            .join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; size]).unwrap();
    }

    #[test]
    fn reports_conflicts_and_the_highest_priority_winner() {
        let (_temp, store, id) = setup(vec![
            mod_entry("m_low", "低优先级", true),
            mod_entry("m_mid", "中优先级", true),
            mod_entry("m_high", "高优先级", true),
            mod_entry("m_off", "已停用", false),
        ]);

        // Same path in all three enabled mods; the last meta entry wins.
        write_mod_file(&store, &id, "m_low", "data", "textures/a.dds", 3);
        write_mod_file(&store, &id, "m_mid", "data", "textures/a.dds", 2);
        write_mod_file(&store, &id, "m_high", "data", "textures/a.dds", 1);
        // A disabled mod that also has the path must be ignored.
        write_mod_file(&store, &id, "m_off", "data", "textures/a.dds", 9);
        // Case-insensitive duplicates count as the same path.
        write_mod_file(&store, &id, "m_low", "data", "Meshes/CASE.nif", 5);
        write_mod_file(&store, &id, "m_high", "data", "meshes/case.nif", 5);
        // Same size but different content: still a conflict, not `different_size`.
        write_mod_file(&store, &id, "m_low", "data", "same.bin", 4);
        write_mod_file(&store, &id, "m_high", "data", "same.bin", 4);
        // Root layer conflicts are tracked separately.
        write_mod_file(&store, &id, "m_low", "root", "skse64_loader.exe", 1);
        write_mod_file(&store, &id, "m_high", "root", "skse64_loader.exe", 1);
        // Unique files are not conflicts.
        write_mod_file(&store, &id, "m_low", "data", "only-low.txt", 1);

        let report = scan_mod_conflicts(&store, &id).unwrap();
        assert_eq!(report.enabled_mod_count, 3);
        assert_eq!(report.conflict_count, 4);
        assert_eq!(report.different_size_count, 1);
        assert_eq!(report.scanned_files, 10);
        assert!(!report.truncated);

        let a = report
            .conflicts
            .iter()
            .find(|c| c.path == "Data\\textures\\a.dds")
            .unwrap();
        assert!(a.different_size);
        assert_eq!(a.winner_mod_id, "m_high");
        assert_eq!(a.winner_priority, 2);
        assert_eq!(
            a.providers
                .iter()
                .map(|p| p.mod_id.as_str())
                .collect::<Vec<_>>(),
            vec!["m_high", "m_mid", "m_low"]
        );
        assert_eq!(a.providers[0].priority, 2);
        assert_eq!(a.providers[2].priority, 4);
        // Sorted with different-size conflicts first.
        assert_eq!(report.conflicts[0].path, "Data\\textures\\a.dds");

        let same = report
            .conflicts
            .iter()
            .find(|c| c.path == "Data\\same.bin")
            .unwrap();
        assert!(!same.different_size);

        assert!(report.conflicts.iter().any(|c| c.layer == "root"
            && c.path == "skse64_loader.exe"
            && c.winner_mod_id == "m_high"));
        assert!(!report.conflicts.iter().any(|c| c.path.contains("only-low")));
        assert_eq!(report.unique_paths, 5);

        let low = report.mods.iter().find(|m| m.mod_id == "m_low").unwrap();
        assert_eq!(low.conflict_count, 4);
        assert_eq!(low.won_count, 0);
        assert_eq!(low.priority, 4);
        let high = report.mods.iter().find(|m| m.mod_id == "m_high").unwrap();
        assert_eq!(high.conflict_count, 4);
        assert_eq!(high.won_count, 4);
        assert_eq!(high.priority, 2);
        assert!(report.mods.iter().all(|m| m.mod_id != "m_off"));
    }

    #[test]
    fn no_conflicts_returns_an_empty_report() {
        let (_temp, store, id) = setup(vec![mod_entry("m_only", "唯一", true)]);
        write_mod_file(&store, &id, "m_only", "data", "a.txt", 1);
        let report = scan_mod_conflicts(&store, &id).unwrap();
        assert_eq!(report.conflict_count, 0);
        assert!(report.conflicts.is_empty());
        assert!(report.mods.is_empty());
        assert_eq!(report.unique_paths, 1);
    }

    #[test]
    fn plugin_order_reports_source_mod_light_flag_and_duplicates() {
        let mut low = mod_entry("m_low", "低优先级", true);
        low.plugins = vec!["low.esp".to_string(), "shared.esp".to_string()];
        low.plugin_headers = vec![
            PluginRef {
                name: "low.esp".to_string(),
                masters: vec!["Skyrim.esm".to_string()],
                is_light: false,
            },
            PluginRef {
                name: "shared.esp".to_string(),
                masters: vec!["Skyrim.esm".to_string()],
                is_light: false,
            },
        ];
        let mut high = mod_entry("m_high", "高优先级", true);
        high.plugins = vec!["high.esp".to_string(), "shared.esp".to_string()];
        high.plugin_headers = vec![
            PluginRef {
                name: "high.esp".to_string(),
                masters: vec![],
                is_light: false,
            },
            PluginRef {
                name: "shared.esp".to_string(),
                masters: vec!["Skyrim.esm".to_string(), "Update.esm".to_string()],
                is_light: true,
            },
        ];
        let (_temp, store, id) = setup(vec![low, high]);

        let report = scan_plugin_order(&store, &id).unwrap();
        assert_eq!(report.total, 3);
        assert_eq!(report.duplicated_count, 1);

        let shared = report
            .entries
            .iter()
            .find(|entry| entry.name == "shared.esp")
            .unwrap();
        assert!(shared.duplicate);
        assert_eq!(shared.source_mod_id.as_deref(), Some("m_high"));
        assert_eq!(shared.source_mod_name.as_deref(), Some("高优先级"));
        assert!(shared.is_light);
        assert_eq!(shared.master_count, 2);
        assert_eq!(shared.provider_mod_names, vec!["高优先级", "低优先级"]);

        let low_esp = report
            .entries
            .iter()
            .find(|entry| entry.name == "low.esp")
            .unwrap();
        assert!(!low_esp.duplicate);
        assert_eq!(low_esp.source_mod_name.as_deref(), Some("低优先级"));
        assert_eq!(low_esp.master_count, 1);

        // The index is the 1-based position in the load order.
        assert_eq!(
            report
                .entries
                .iter()
                .map(|entry| entry.index)
                .collect::<Vec<_>>(),
            (1..=report.total).collect::<Vec<_>>()
        );
    }

    #[test]
    fn real_instance_conflict_report_when_requested() {
        let Ok(root) = std::env::var("HSL_TEST_REAL_ROOT") else {
            return;
        };
        let Ok(instance) = std::env::var("HSL_TEST_REAL_INSTANCE") else {
            return;
        };
        let store = Store::new(std::path::PathBuf::from(root));
        let report = scan_mod_conflicts(&store, &instance).expect("conflict scan should succeed");
        println!(
            "CONFLICTS enabled={} scanned={} unique={} conflicts={} diff={} mods={}",
            report.enabled_mod_count,
            report.scanned_files,
            report.unique_paths,
            report.conflict_count,
            report.different_size_count,
            report.mods.len()
        );
        for summary in &report.mods {
            println!(
                "  #{} {} conflicts={} won={}",
                summary.priority, summary.mod_name, summary.conflict_count, summary.won_count
            );
        }
        if let Some(first) = report.conflicts.first() {
            println!(
                "FIRST {} winner={} diff={} providers={}",
                first.path,
                first.winner_mod_name,
                first.different_size,
                first.providers.len()
            );
        }
        assert!(report.conflict_count > 0);
    }

    #[test]
    fn real_instance_plugin_order_when_requested() {
        let Ok(root) = std::env::var("HSL_TEST_REAL_ROOT") else {
            return;
        };
        let Ok(instance) = std::env::var("HSL_TEST_REAL_INSTANCE") else {
            return;
        };
        let store = Store::new(std::path::PathBuf::from(root));
        let report = scan_plugin_order(&store, &instance).expect("plugin order should succeed");
        println!(
            "PLUGIN_ORDER total={} duplicated={}",
            report.total, report.duplicated_count
        );
        for entry in report.entries.iter().take(8) {
            println!(
                "  {} {} <- {} light={} masters={} providers={}",
                entry.index,
                entry.name,
                entry.source_mod_name.as_deref().unwrap_or("本体"),
                entry.is_light,
                entry.master_count,
                entry.provider_mod_names.len()
            );
        }
        for entry in report.entries.iter().filter(|entry| entry.duplicate).take(10) {
            println!(
                "  DUP {} providers={:?}",
                entry.name, entry.provider_mod_names
            );
        }
        assert!(report.total > 0);
    }

    #[test]
    fn conflict_scan_is_cached_until_the_signature_changes() {
        let (_temp, store, id) = setup(vec![
            mod_entry("m_low", "低", true),
            mod_entry("m_high", "高", true),
        ]);
        write_mod_file(&store, &id, "m_low", "data", "a.txt", 1);
        write_mod_file(&store, &id, "m_high", "data", "a.txt", 2);
        let first = scan_mod_conflicts(&store, &id).unwrap();
        assert_eq!(first.conflict_count, 1);
        assert!(store
            .instance_dir(&id)
            .unwrap()
            .join(CONFLICT_CACHE_FILE)
            .is_file());

        let mut meta = store.load_meta(&id).unwrap();
        meta.mods[0].enabled = false;
        store.save_meta(&meta).unwrap();
        let second = scan_mod_conflicts(&store, &id).unwrap();
        assert_eq!(second.conflict_count, 0);

        let forced = scan_mod_conflicts_force(&store, &id).unwrap();
        assert_eq!(forced.conflict_count, 0);
    }
}
