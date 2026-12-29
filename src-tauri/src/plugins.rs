use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{MissingMaster, ModEntry, PluginRef};
use crate::util::write_text;

pub const OFFICIAL_ORDER: [&str; 5] = [
    "skyrim.esm",
    "update.esm",
    "dawnguard.esm",
    "hearthfires.esm",
    "dragonborn.esm",
];

const ESL_FLAG: u32 = 0x0000_0200;
const MAX_HEADER_SIZE: u32 = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct LoadOrderResult {
    pub order: Vec<String>,
    pub missing_masters: Vec<MissingMaster>,
}

pub fn parse_plugin_header(path: &Path) -> AppResult<PluginRef> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| {
            AppError::msg(crate::tr!("插件文件名不是有效的 UTF-8"))
        })?
        .to_string();
    let mut file = File::open(path).with_context(|| {
        crate::tr!("无法打开插件 {}", path.display())
    })?;
    let mut header = [0u8; 24];
    file.read_exact(&mut header).with_context(|| {
        crate::tr!("插件头部不完整：{}", path.display())
    })?;
    if &header[0..4] != b"TES4" {
        return Err(AppError::msg(crate::tr!("{} 不是有效的 TES4 插件", name)));
    }
    let data_size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if data_size > MAX_HEADER_SIZE {
        return Err(AppError::msg(crate::tr!("{} 的插件头部异常过大", name)));
    }
    let mut data = vec![0u8; data_size as usize];
    file.read_exact(&mut data).with_context(|| {
        crate::tr!("无法读取 {} 的插件头部", name)
    })?;
    let flags = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
    let masters = parse_tes4_masters(&data);
    Ok(PluginRef {
        name,
        masters,
        is_light: flags & ESL_FLAG != 0,
    })
}

fn parse_tes4_masters(data: &[u8]) -> Vec<String> {
    let mut masters = Vec::new();
    let mut index = 0usize;
    while index + 6 <= data.len() {
        let kind = &data[index..index + 4];
        let size = u16::from_le_bytes([data[index + 4], data[index + 5]]) as usize;
        index += 6;

        if kind == b"XXXX" {
            if index + 4 > data.len() {
                break;
            }
            let real_size = u32::from_le_bytes([
                data[index],
                data[index + 1],
                data[index + 2],
                data[index + 3],
            ]) as usize;
            index += 4;
            if index + 6 > data.len() {
                break;
            }
            let next_kind = &data[index..index + 4];
            index += 6;
            let end = index.saturating_add(real_size).min(data.len());
            if next_kind == b"MAST" {
                if let Some(name) = zstring(&data[index..end]) {
                    masters.push(name);
                }
            }
            index = end;
            continue;
        }

        let end = index.saturating_add(size).min(data.len());
        if kind == b"MAST" {
            if let Some(name) = zstring(&data[index..end]) {
                masters.push(name);
            }
        }
        index = end;
    }
    masters
}

fn zstring(bytes: &[u8]) -> Option<String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let value = String::from_utf8_lossy(&bytes[..end]).trim().to_string();
    if value.is_empty() { None } else { Some(value) }
}

/// Parses a global `plugins.txt` into the set of lower-case active plugin names.
/// Lines prefixed with `*` are active. If no line has an asterisk, every
/// non-comment line is treated as active for compatibility with older files.
pub fn parse_active_plugins_list(text: &str) -> HashSet<String> {
    let mut starred = HashSet::new();
    let mut plain = HashSet::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('*') {
            let name = rest.trim();
            if !name.is_empty() {
                starred.insert(name.to_ascii_lowercase());
            }
        } else {
            plain.insert(line.to_ascii_lowercase());
        }
    }
    if starred.is_empty() { plain } else { starred }
}

fn base_plugin_is_active(lower: &str, global_active: Option<&HashSet<String>>) -> bool {
    if OFFICIAL_ORDER.contains(&lower) {
        return true;
    }
    match global_active {
        Some(active) => active.contains(lower),
        None => true,
    }
}

struct Node {
    name: String,
    masters: Vec<String>,
    active: bool,
    base_origin: bool,
    mod_priority: Option<usize>,
    mod_name: Option<String>,
}

fn sort_weight(lower: &str, node: &Node, manual_rank: &HashMap<String, usize>) -> (u8, u64, String) {
    if let Some(index) = OFFICIAL_ORDER.iter().position(|name| *name == lower) {
        (0, index as u64, lower.to_string())
    } else if let Some(rank) = manual_rank.get(lower) {
        (1, *rank as u64, lower.to_string())
    } else if node.base_origin {
        (2, 0, lower.to_string())
    } else {
        (
            3,
            node.mod_priority.unwrap_or(usize::MAX) as u64,
            lower.to_string(),
        )
    }
}

pub fn compute_load_order(
    base_plugins: &[PluginRef],
    mods: &[ModEntry],
    global_active: Option<&HashSet<String>>,
) -> LoadOrderResult {
    compute_load_order_with_prefs(base_plugins, mods, global_active, &[], &[])
}

/// Like [`compute_load_order`], but honours the user's manual plugin order and
/// individually disabled plugins.
///
/// `manual_order` is a list of plugin names (any order of the active set; the
/// list payload usually contains every active plugin). Plugins present in it
/// are taken in that order when the dependency graph allows; missing plugins
/// keep their automatic position. Official masters always stay first and
/// master dependencies always win over the manual preference.
pub fn compute_load_order_with_prefs(
    base_plugins: &[PluginRef],
    mods: &[ModEntry],
    global_active: Option<&HashSet<String>>,
    manual_order: &[String],
    disabled_plugins: &[String],
) -> LoadOrderResult {
    let mut nodes: HashMap<String, Node> = HashMap::new();

    for plugin in base_plugins {
        let lower = plugin.name.to_ascii_lowercase();
        nodes.insert(
            lower.clone(),
            Node {
                name: plugin.name.clone(),
                masters: plugin.masters.clone(),
                active: base_plugin_is_active(&lower, global_active),
                base_origin: true,
                mod_priority: None,
                mod_name: None,
            },
        );
    }

    for (priority, entry) in mods.iter().enumerate() {
        if !entry.enabled {
            continue;
        }
        for plugin in entry.effective_plugin_headers() {
            let lower = plugin.name.to_ascii_lowercase();
            let base_origin = nodes.get(&lower).map(|n| n.base_origin).unwrap_or(false);
            nodes.insert(
                lower,
                Node {
                    name: plugin.name.clone(),
                    masters: plugin.masters.clone(),
                    active: true,
                    base_origin,
                    mod_priority: Some(priority),
                    mod_name: Some(entry.name.clone()),
                },
            );
        }
    }

    if !disabled_plugins.is_empty() {
        let disabled_lower: HashSet<String> = disabled_plugins
            .iter()
            .map(|name| name.to_ascii_lowercase())
            .collect();
        for name in &disabled_lower {
            if OFFICIAL_ORDER.contains(&name.as_str()) {
                continue;
            }
            if let Some(node) = nodes.get_mut(name) {
                node.active = false;
            }
        }
    }

    let manual_rank: HashMap<String, usize> = manual_order
        .iter()
        .enumerate()
        .map(|(index, name)| (name.to_ascii_lowercase(), index))
        .collect();

    let active_lower: HashSet<String> = nodes
        .iter()
        .filter(|(_, node)| node.active)
        .map(|(lower, _)| lower.clone())
        .collect();

    let mut missing_seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut missing_masters: Vec<MissingMaster> = Vec::new();
    for (lower, node) in &nodes {
        if !node.active {
            continue;
        }
        for master in &node.masters {
            let master_lower = master.to_ascii_lowercase();
            if master_lower == *lower || active_lower.contains(&master_lower) {
                continue;
            }
            if missing_seen.insert((lower.clone(), master_lower)) {
                missing_masters.push(MissingMaster {
                    plugin: node.name.clone(),
                    master: master.clone(),
                    mod_name: node.mod_name.clone(),
                });
            }
        }
    }
    missing_masters.sort_by(|a, b| {
        a.plugin
            .to_ascii_lowercase()
            .cmp(&b.plugin.to_ascii_lowercase())
            .then_with(|| a.master.to_ascii_lowercase().cmp(&b.master.to_ascii_lowercase()))
    });

    let active_keys: Vec<String> = active_lower.iter().cloned().collect();
    let index_of: HashMap<String, usize> = active_keys
        .iter()
        .enumerate()
        .map(|(i, key)| (key.clone(), i))
        .collect();

    let mut indegree = vec![0usize; active_keys.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); active_keys.len()];
    for (key, node) in &nodes {
        if !node.active {
            continue;
        }
        let Some(&node_index) = index_of.get(key) else {
            continue;
        };
        let mut deps = HashSet::new();
        for master in &node.masters {
            let master_lower = master.to_ascii_lowercase();
            if master_lower == *key {
                continue;
            }
            if let Some(&master_index) = index_of.get(&master_lower) {
                if deps.insert(master_index) {
                    dependents[master_index].push(node_index);
                    indegree[node_index] += 1;
                }
            }
        }
    }

    let mut ready: BTreeSet<(u8, u64, String, usize)> = BTreeSet::new();
    for (index, key) in active_keys.iter().enumerate() {
        if indegree[index] == 0 {
            if let Some(node) = nodes.get(key) {
                let (group, rank, lower) = sort_weight(key, node, &manual_rank);
                ready.insert((group, rank, lower, index));
            }
        }
    }

    let mut order = Vec::with_capacity(active_keys.len());
    let mut processed = vec![false; active_keys.len()];
    while let Some(item) = ready.iter().next().cloned() {
        ready.remove(&item);
        let index = item.3;
        if processed[index] {
            continue;
        }
        processed[index] = true;
        if let Some(node) = nodes.get(&active_keys[index]) {
            order.push(node.name.clone());
        }
        for &dependent in &dependents[index] {
            if indegree[dependent] > 0 {
                indegree[dependent] -= 1;
            }
            if indegree[dependent] == 0 && !processed[dependent] {
                let key = &active_keys[dependent];
                if let Some(node) = nodes.get(key) {
                    let (group, rank, lower) = sort_weight(key, node, &manual_rank);
                    ready.insert((group, rank, lower, dependent));
                }
            }
        }
    }

    // Cycles or unresolvable ordering: keep the remaining plugins deterministic.
    let mut leftovers: Vec<(u8, u64, String, usize)> = active_keys
        .iter()
        .enumerate()
        .filter(|(index, _)| !processed[*index])
        .filter_map(|(index, key)| {
            nodes.get(key).map(|node| {
                let (group, rank, lower) = sort_weight(key, node, &manual_rank);
                (group, rank, lower, index)
            })
        })
        .collect();
    leftovers.sort();
    for item in leftovers {
        if let Some(node) = nodes.get(&active_keys[item.3]) {
            order.push(node.name.clone());
        }
    }

    LoadOrderResult {
        order,
        missing_masters,
    }
}

pub fn write_plugin_lists(local_app_data_dir: &Path, result: &LoadOrderResult) -> AppResult<()> {
    let mut plugins = String::new();
    let mut load_order = String::new();
    for name in &result.order {
        plugins.push('*');
        plugins.push_str(name);
        plugins.push_str("\r\n");
        load_order.push_str(name);
        load_order.push_str("\r\n");
    }
    write_text(&local_app_data_dir.join("plugins.txt"), &plugins)?;
    write_text(&local_app_data_dir.join("loadorder.txt"), &load_order)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(name: &str, masters: &[&str]) -> PluginRef {
        PluginRef {
            name: name.to_string(),
            masters: masters.iter().map(|s| s.to_string()).collect(),
            is_light: false,
        }
    }

    fn mod_entry(name: &str, enabled: bool, plugins: Vec<PluginRef>) -> ModEntry {
        ModEntry {
            id: "m_test".into(),
            name: name.into(),
            enabled,
            plugins: plugins.iter().map(|p| p.name.clone()).collect(),
            file_count: 0,
            size_bytes: 0,
            root_file_count: 0,
            source_archive: String::new(),
            installed_at: 0,
            plugin_headers: plugins,
            nexus_mod_id: None,
            nexus_mod_name: None,
            nexus_file_version_id: None,
            nexus_version: None,
            nexus_url: None,
        }
    }

    fn plugin_bytes(masters: &[&str], esl: bool) -> Vec<u8> {
        let mut data = Vec::new();
        for master in masters {
            data.extend_from_slice(b"MAST");
            let bytes = master.as_bytes();
            data.extend_from_slice(&(bytes.len() as u16 + 1).to_le_bytes());
            data.extend_from_slice(bytes);
            data.push(0);
            data.extend_from_slice(b"DATA");
            data.extend_from_slice(&8u16.to_le_bytes());
            data.extend_from_slice(&0u64.to_le_bytes());
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"TES4");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(if esl { ESL_FLAG } else { 0 }).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&[0u8; 8]);
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn parses_masters_from_tes4_header() {
        let bytes = plugin_bytes(&["Skyrim.esm", "Update.esm"], true);
        let mut file = tempfile::NamedTempFile::new().unwrap();
        std::io::Write::write_all(&mut file, &bytes).unwrap();
        let parsed = parse_plugin_header(file.path()).unwrap();
        assert_eq!(parsed.masters, vec!["Skyrim.esm", "Update.esm"]);
        assert!(parsed.is_light);
    }

    #[test]
    fn sorts_masters_first_and_places_mods_after_base() {
        let base = vec![
            plugin("Skyrim.esm", &[]),
            plugin("Update.esm", &["Skyrim.esm"]),
            plugin("Dawnguard.esm", &["Skyrim.esm", "Update.esm"]),
            plugin("ccBGSSSE001-Fish.esm", &["Skyrim.esm", "Update.esm"]),
        ];
        let mods = vec![
            mod_entry("A", true, vec![plugin("A.esp", &["Skyrim.esm", "Update.esm"])]),
            mod_entry("B", true, vec![plugin("B.esp", &["A.esp"])]),
            mod_entry("C", false, vec![plugin("C.esp", &[])]),
            mod_entry("D", true, vec![plugin("D.esp", &[])]),
        ];
        let result = compute_load_order(&base, &mods, None);
        assert!(result.missing_masters.is_empty());
        assert_eq!(result.order[0], "Skyrim.esm");
        assert_eq!(result.order[1], "Update.esm");
        assert_eq!(result.order[2], "Dawnguard.esm");
        let pos = |name: &str| result.order.iter().position(|n| n == name).unwrap();
        assert!(pos("A.esp") < pos("B.esp"));
        assert!(!result.order.contains(&"C.esp".to_string()));
        assert!(result.order.contains(&"D.esp".to_string()));
        assert!(pos("ccBGSSSE001-Fish.esm") < pos("A.esp"));
    }

    #[test]
    fn reports_missing_masters() {
        let base = vec![plugin("Skyrim.esm", &[])];
        let mods = vec![mod_entry(
            "Needs Missing",
            true,
            vec![plugin("Needs.esp", &["Skyrim.esm", "Missing.esm"])],
        )];
        let result = compute_load_order(&base, &mods, None);
        assert_eq!(result.missing_masters.len(), 1);
        assert_eq!(result.missing_masters[0].master, "Missing.esm");
        assert_eq!(result.missing_masters[0].mod_name.as_deref(), Some("Needs Missing"));
    }

    #[test]
    fn applies_manual_plugin_order_but_keeps_official_and_master_dependencies() {
        let base = vec![
            plugin("Skyrim.esm", &[]),
            plugin("Update.esm", &["Skyrim.esm"]),
        ];
        let mods = vec![mod_entry(
            "Pack",
            true,
            vec![
                plugin("A.esp", &["Skyrim.esm"]),
                plugin("B.esp", &["Skyrim.esm"]),
                plugin("C.esp", &["A.esp"]),
            ],
        )];
        let manual = vec![
            "Skyrim.esm".to_string(),
            "Update.esm".to_string(),
            "B.esp".to_string(),
            "C.esp".to_string(),
            "A.esp".to_string(),
        ];
        let result = compute_load_order_with_prefs(&base, &mods, None, &manual, &[]);
        assert!(result.missing_masters.is_empty());
        assert_eq!(result.order[0], "Skyrim.esm");
        assert_eq!(result.order[1], "Update.esm");
        assert_eq!(result.order[2], "B.esp");
        // A.esp is a master of C.esp, so the manual order cannot put C first.
        assert_eq!(result.order[3], "A.esp");
        assert_eq!(result.order[4], "C.esp");
    }

    #[test]
    fn disabled_plugins_are_removed_and_their_dependants_report_missing_masters() {
        let base = vec![plugin("Skyrim.esm", &[])];
        let mods = vec![mod_entry(
            "Pack",
            true,
            vec![
                plugin("A.esp", &["Skyrim.esm"]),
                plugin("C.esp", &["A.esp"]),
            ],
        )];
        let disabled = vec!["A.esp".to_string()];
        let result = compute_load_order_with_prefs(&base, &mods, None, &[], &disabled);
        assert!(!result.order.iter().any(|name| name == "A.esp"));
        assert!(result.order.iter().any(|name| name == "C.esp"));
        assert!(result
            .missing_masters
            .iter()
            .any(|missing| missing.plugin == "C.esp" && missing.master == "A.esp"));
    }

    #[test]
    fn respects_global_active_plugins_for_base_content() {
        let base = vec![
            plugin("Skyrim.esm", &[]),
            plugin("Update.esm", &["Skyrim.esm"]),
            plugin("ccBGSSSE001-Fish.esm", &["Skyrim.esm"]),
        ];
        let active: HashSet<String> = ["skyrim.esm", "update.esm"].into_iter().map(String::from).collect();
        let result = compute_load_order(&base, &[], Some(&active));
        assert_eq!(result.order, vec!["Skyrim.esm", "Update.esm"]);
    }

    #[test]
    fn parses_plugin_list_formats() {
        let starred = parse_active_plugins_list("# comment\n*Skyrim.esm\n*Mod.esp\nInactive.esp\n");
        assert!(starred.contains("skyrim.esm"));
        assert!(starred.contains("mod.esp"));
        assert!(!starred.contains("inactive.esp"));
        let plain = parse_active_plugins_list("Skyrim.esm\nMod.esp\n");
        assert_eq!(plain.len(), 2);
    }
}
