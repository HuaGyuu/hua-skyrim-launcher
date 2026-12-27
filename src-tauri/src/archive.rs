use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sevenz_rust2::{ArchiveReader, Password};
use zip::ZipArchive;

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{ModEntry, PluginRef};
use crate::plugins::parse_plugin_header;
use crate::util::{new_id, now_ms};

const KNOWN_DATA_DIRS: &[&str] = &[
    "meshes",
    "textures",
    "interface",
    "scripts",
    "skse",
    "strings",
    "sound",
    "music",
    "video",
    "shaders",
    "seq",
    "grass",
    "lodsettings",
    "materials",
    "facegen",
    "character",
    "actors",
    "animations",
    "behaviors",
    "behavior",
    "nemesis_engine",
    "pandora_engine",
    "calientetools",
    "source",
    "dialogueviews",
];

const KNOWN_ROOT_NAMES: &[&str] = &[
    "enbseries.ini",
    "enblocal.ini",
    "enbseries",
    "reshade.ini",
    "reshadepreset.ini",
    "reshade-shaders",
    "reshade-presets",
    "dxgi.ini",
    "d3dx.ini",
    "d3dx_user.ini",
    "f10.ini",
    "dxvk.conf",
    "skse64_loader.exe",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Data,
    Root,
}

impl Layer {
    fn directory(self) -> &'static str {
        match self {
            Layer::Data => "data",
            Layer::Root => "root",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveFormat {
    Zip,
    SevenZ,
}

#[derive(Default)]
struct Stats {
    data_files: u64,
    root_files: u64,
    size_bytes: u64,
}

impl Stats {
    fn add(&mut self, layer: Layer, bytes: u64) {
        match layer {
            Layer::Data => self.data_files += 1,
            Layer::Root => self.root_files += 1,
        }
        self.size_bytes = self.size_bytes.saturating_add(bytes);
    }
}

#[derive(Debug)]
struct Plan {
    targets: HashMap<String, (Layer, String)>,
}

impl Plan {
    fn target_for(&self, raw_name: &str) -> Option<(Layer, String)> {
        let normalized = normalize_raw(raw_name)?;
        self.targets.get(&normalized).cloned()
    }
}

fn archive_format(path: &Path) -> AppResult<ArchiveFormat> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "zip" => Ok(ArchiveFormat::Zip),
        "7z" => Ok(ArchiveFormat::SevenZ),
        other => Err(AppError::msg(format!(
            "仅支持 .zip 和 .7z 格式的 Mod 压缩包（收到：.{other}）"
        ))),
    }
}

fn normalize_raw(raw: &str) -> Option<String> {
    let replaced = raw.replace('\\', "/");
    let mut parts = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') || part.contains('\0') {
            return None;
        }
        parts.push(part);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn should_ignore(normalized: &str) -> bool {
    let lower = normalized.to_ascii_lowercase();
    if lower.starts_with("__macosx/") {
        return true;
    }
    let name = lower.rsplit('/').next().unwrap_or("");
    matches!(name, ".ds_store" | "thumbs.db")
}

fn is_known_data_dir(first_lower: &str) -> bool {
    KNOWN_DATA_DIRS.contains(&first_lower)
}

fn is_known_root_name(first_lower: &str) -> bool {
    KNOWN_ROOT_NAMES.contains(&first_lower)
        || first_lower.ends_with(".dll")
        || first_lower.ends_with(".exe")
}

fn compute_strip(normalized: &[String]) -> Option<String> {
    let firsts: BTreeSet<String> = normalized
        .iter()
        .filter_map(|p| p.split('/').next())
        .map(|p| p.to_ascii_lowercase())
        .collect();
    if firsts.len() != 1 {
        return None;
    }
    let first = firsts.into_iter().next()?;
    if first == "data" {
        return Some("data".to_string());
    }
    if !is_known_data_dir(&first)
        && !is_known_root_name(&first)
        && normalized.iter().all(|p| p.contains('/'))
    {
        return Some(first);
    }
    None
}

fn strip_wrapper<'a>(normalized: &'a str, strip: &Option<String>) -> &'a str {
    if let Some(prefix) = strip {
        let mut parts = normalized.splitn(2, '/');
        let first = parts.next().unwrap_or("");
        if first.eq_ignore_ascii_case(prefix) {
            return parts.next().unwrap_or("");
        }
    }
    normalized
}

fn is_root_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let first = lower.split('/').next().unwrap_or("");
    is_known_root_name(first)
}

fn build_plan(raw_files: &[String]) -> AppResult<Plan> {
    let mut normalized: Vec<String> = Vec::new();
    for raw in raw_files {
        let Some(path) = normalize_raw(raw) else {
            continue;
        };
        if should_ignore(&path) {
            continue;
        }
        normalized.push(path);
    }
    if normalized.is_empty() {
        return Err(AppError::msg("压缩包中没有可安装的文件"));
    }

    let strip = compute_strip(&normalized);
    let mut targets: HashMap<String, (Layer, String)> = HashMap::new();
    let mut has_fomod = false;

    for path in &normalized {
        let rel = strip_wrapper(path, &strip);
        if rel.is_empty() {
            continue;
        }
        let lower = rel.to_ascii_lowercase();
        if lower == "fomod" || lower.starts_with("fomod/") {
            let name = lower.rsplit('/').next().unwrap_or("");
            if name == "moduleconfig.xml" || lower == "fomod/moduleconfig.xml" {
                has_fomod = true;
            }
            continue;
        }

        let (layer, target_rel) = if let Some(rest) = lower.strip_prefix("data/") {
            if rest.is_empty() {
                continue;
            }
            // Keep the original casing from the stripped path.
            let original = &rel[5..];
            (Layer::Data, original.to_string())
        } else if is_root_path(rel) {
            (Layer::Root, rel.to_string())
        } else {
            (Layer::Data, rel.to_string())
        };

        targets.insert(path.clone(), (layer, target_rel));
    }

    if has_fomod {
        return Err(AppError::msg(
            "检测到 FOMOD 安装向导（fomod/ModuleConfig.xml）。当前版本暂不支持 FOMOD，请先用其他工具安装这个 Mod。",
        ));
    }
    if targets.is_empty() {
        return Err(AppError::msg("压缩包中没有可安装的文件"));
    }
    Ok(Plan { targets })
}

fn list_archive_files(path: &Path, format: ArchiveFormat) -> AppResult<Vec<String>> {
    match format {
        ArchiveFormat::Zip => {
            let file = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
            let mut archive =
                ZipArchive::new(file).with_context(|| format!("无法读取 ZIP：{}", path.display()))?;
            let mut names = Vec::with_capacity(archive.len());
            for index in 0..archive.len() {
                let entry = archive
                    .by_index_raw(index)
                    .with_context(|| format!("ZIP 条目损坏（{}）", path.display()))?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry
                    .name()
                    .with_context(|| format!("ZIP 文件名无效（{}）", path.display()))?;
                names.push(name.to_string());
            }
            Ok(names)
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(path).with_context(|| format!("无法打开 {}", path.display()))?;
            let reader = ArchiveReader::new(file, Password::empty())
                .map_err(|e| AppError::msg(format!("无法读取 7z：{}（{e}）", path.display())))?;
            Ok(reader
                .archive()
                .files
                .iter()
                .filter(|entry| !entry.is_directory())
                .map(|entry| entry.name.clone())
                .collect())
        }
    }
}

fn safe_join(base: &Path, rel: &str) -> AppResult<PathBuf> {
    let mut path = base.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return Err(AppError::msg(format!("压缩包包含不安全的路径：{rel}")));
        }
        path.push(part);
    }
    Ok(path)
}

fn write_target(
    temp_dir: &Path,
    plan: &Plan,
    raw_name: &str,
    reader: &mut dyn Read,
    stats: &mut Stats,
) -> AppResult<()> {
    let Some((layer, rel)) = plan.target_for(raw_name) else {
        return Ok(());
    };
    let destination = safe_join(&temp_dir.join(layer.directory()), &rel)?;
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut output = File::create(&destination)
        .with_context(|| format!("无法写入 {}", destination.display()))?;
    let bytes = io::copy(reader, &mut output)
        .with_context(|| format!("解压 {} 失败", destination.display()))?;
    stats.add(layer, bytes);
    Ok(())
}

fn extract_zip(
    archive_path: &Path,
    temp_dir: &Path,
    plan: &Plan,
    stats: &mut Stats,
) -> AppResult<()> {
    let file = File::open(archive_path).with_context(|| format!("无法打开 {}", archive_path.display()))?;
    let mut archive =
        ZipArchive::new(file).with_context(|| format!("无法读取 ZIP：{}", archive_path.display()))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .with_context(|| format!("ZIP 条目损坏（{}）", archive_path.display()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .with_context(|| format!("ZIP 文件名无效（{}）", archive_path.display()))?
            .to_string();
        write_target(temp_dir, plan, &name, &mut entry, stats)?;
    }
    Ok(())
}

fn extract_7z(
    archive_path: &Path,
    temp_dir: &Path,
    plan: &Plan,
    stats: &mut Stats,
) -> AppResult<()> {
    let file = File::open(archive_path).with_context(|| format!("无法打开 {}", archive_path.display()))?;
    let mut reader = ArchiveReader::new(file, Password::empty())
        .map_err(|e| AppError::msg(format!("无法读取 7z：{}（{e}）", archive_path.display())))?;
    reader
        .for_each_entries(|entry, data| {
            if entry.is_directory() {
                return Ok(true);
            }
            write_target(temp_dir, plan, entry.name(), data, stats).map_err(|e| {
                sevenz_rust2::Error::Other(Cow::Owned(e.to_string()))
            })?;
            Ok(true)
        })
        .map_err(|e| AppError::msg(format!("解压 7z 失败：{e}")))?;
    Ok(())
}

fn collect_plugins(temp_dir: &Path) -> Vec<PluginRef> {
    let data_dir = temp_dir.join("data");
    let Ok(entries) = fs::read_dir(&data_dir) else {
        return Vec::new();
    };
    let mut plugins = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "esp" | "esm" | "esl") {
            continue;
        }
        match parse_plugin_header(&path) {
            Ok(plugin) => plugins.push(plugin),
            Err(_) => plugins.push(PluginRef {
                name: entry.file_name().to_string_lossy().to_string(),
                masters: Vec::new(),
                is_light: false,
            }),
        }
    }
    plugins.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    plugins
}

pub fn install_archive(archive_path: &Path, mods_dir: &Path) -> AppResult<ModEntry> {
    if !archive_path.is_file() {
        return Err(AppError::msg(format!(
            "找不到 Mod 压缩包：{}",
            archive_path.display()
        )));
    }
    let format = archive_format(archive_path)?;
    let raw_files = list_archive_files(archive_path, format)?;
    let plan = build_plan(&raw_files)?;

    fs::create_dir_all(mods_dir).with_context(|| "无法创建 mods 目录".to_string())?;
    let mod_id = new_id("m");
    let temp_dir = mods_dir.join(format!("{mod_id}.partial"));
    let final_dir = mods_dir.join(&mod_id);
    if temp_dir.exists() || final_dir.exists() {
        return Err(AppError::msg("生成的 Mod 标识发生冲突，请重试"));
    }
    fs::create_dir_all(&temp_dir)?;

    let mut stats = Stats::default();
    let extraction = match format {
        ArchiveFormat::Zip => extract_zip(archive_path, &temp_dir, &plan, &mut stats),
        ArchiveFormat::SevenZ => extract_7z(archive_path, &temp_dir, &plan, &mut stats),
    };
    if let Err(error) = extraction {
        let _ = fs::remove_dir_all(&temp_dir);
        return Err(error);
    }
    if stats.data_files == 0 && stats.root_files == 0 {
        let _ = fs::remove_dir_all(&temp_dir);
        return Err(AppError::msg("压缩包中没有可安装的文件"));
    }

    if stats.data_files == 0 {
        let _ = fs::remove_dir_all(temp_dir.join("data"));
    }
    if stats.root_files == 0 {
        let _ = fs::remove_dir_all(temp_dir.join("root"));
    }

    let plugin_headers = collect_plugins(&temp_dir);
    fs::rename(&temp_dir, &final_dir)
        .with_context(|| format!("无法完成 Mod 安装：{}", final_dir.display()))?;

    let name = archive_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "未命名 Mod".to_string());
    Ok(ModEntry {
        id: mod_id,
        name,
        enabled: true,
        plugins: plugin_headers.iter().map(|p| p.name.clone()).collect(),
        file_count: stats.data_files,
        size_bytes: stats.size_bytes,
        root_file_count: stats.root_files,
        source_archive: archive_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default(),
        installed_at: now_ms(),
        plugin_headers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn strips_data_or_single_wrapper_folder() {
        let plan = build_plan(&names(&[
            "MyMod/Data/textures/a.dds",
            "MyMod/Data/MyMod.esp",
        ]))
        .unwrap();
        assert_eq!(
            plan.target_for("MyMod/Data/textures/a.dds"),
            Some((Layer::Data, "textures/a.dds".to_string()))
        );
        assert_eq!(
            plan.target_for("MyMod/Data/MyMod.esp"),
            Some((Layer::Data, "MyMod.esp".to_string()))
        );
    }

    #[test]
    fn keeps_known_data_dirs_and_classifies_root_files() {
        let plan = build_plan(&names(&[
            "textures/a.dds",
            "meshes/b.nif",
            "MyMod.esp",
            "enbseries.ini",
            "enbseries/enbseries.ini",
            "d3d11.dll",
            "readme.txt",
        ]))
        .unwrap();
        assert_eq!(plan.target_for("textures/a.dds").unwrap().0, Layer::Data);
        assert_eq!(plan.target_for("meshes/b.nif").unwrap().0, Layer::Data);
        assert_eq!(plan.target_for("MyMod.esp").unwrap().0, Layer::Data);
        assert_eq!(plan.target_for("readme.txt").unwrap().0, Layer::Data);
        assert_eq!(
            plan.target_for("enbseries.ini"),
            Some((Layer::Root, "enbseries.ini".to_string()))
        );
        assert_eq!(
            plan.target_for("enbseries/enbseries.ini"),
            Some((Layer::Root, "enbseries/enbseries.ini".to_string()))
        );
        assert_eq!(plan.target_for("d3d11.dll").unwrap().0, Layer::Root);
    }

    #[test]
    fn rejects_fomod_wizard() {
        let error = build_plan(&names(&[
            "fomod/ModuleConfig.xml",
            "textures/a.dds",
        ]))
        .unwrap_err()
        .to_string();
        assert!(error.contains("FOMOD"));
    }

    #[test]
    fn ignores_macos_metadata_and_traversal() {
        let plan = build_plan(&names(&[
            "__MACOSX/._a.dds",
            "../evil.txt",
            "textures/a.dds",
        ]))
        .unwrap();
        assert!(plan.target_for("../evil.txt").is_none());
        assert!(plan.target_for("__MACOSX/._a.dds").is_none());
        assert_eq!(plan.target_for("textures/a.dds").unwrap().0, Layer::Data);
    }

    #[test]
    fn installs_zip_archive_with_data_and_root_layers() {
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("My Cool Mod.zip");
        let mut plugin = Vec::new();
        plugin.extend_from_slice(b"TES4");
        plugin.extend_from_slice(&0u32.to_le_bytes());
        plugin.extend_from_slice(&0u32.to_le_bytes());
        plugin.extend_from_slice(&0u32.to_le_bytes());
        plugin.extend_from_slice(&[0u8; 8]);

        {
            let file = File::create(&archive_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file("Data/MyMod.esp", options).unwrap();
            writer.write_all(&plugin).unwrap();
            writer.start_file("Data/textures/a.dds", options).unwrap();
            writer.write_all(b"dds").unwrap();
            writer.start_file("enbseries.ini", options).unwrap();
            writer.write_all(b"[GLOBAL]").unwrap();
            writer.finish().unwrap();
        }

        let mods_dir = dir.path().join("mods");
        let installed = install_archive(&archive_path, &mods_dir).unwrap();
        assert_eq!(installed.name, "My Cool Mod");
        assert_eq!(installed.plugins, vec!["MyMod.esp"]);
        assert_eq!(installed.file_count, 2);
        assert_eq!(installed.root_file_count, 1);
        let mod_root = mods_dir.join(&installed.id);
        assert!(mod_root.join("data/MyMod.esp").is_file());
        assert!(mod_root.join("data/textures/a.dds").is_file());
        assert!(mod_root.join("root/enbseries.ini").is_file());
    }

    #[test]
    fn installs_7z_archive() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(src.join("Data/textures")).unwrap();
        fs::write(src.join("Data/textures/seven.dds"), b"seven").unwrap();
        let mut plugin = Vec::new();
        plugin.extend_from_slice(b"TES4");
        plugin.extend_from_slice(&0u32.to_le_bytes());
        plugin.extend_from_slice(&0u32.to_le_bytes());
        plugin.extend_from_slice(&0u32.to_le_bytes());
        plugin.extend_from_slice(&[0u8; 8]);
        fs::write(src.join("Data/Seven.esp"), plugin).unwrap();

        let archive_path = dir.path().join("Seven Mod.7z");
        sevenz_rust2::compress_to_path(&src, &archive_path).unwrap();

        let mods_dir = dir.path().join("mods");
        let installed = install_archive(&archive_path, &mods_dir).unwrap();
        assert_eq!(installed.name, "Seven Mod");
        assert_eq!(installed.plugins, vec!["Seven.esp"]);
        assert_eq!(installed.file_count, 2);
        assert!(mods_dir
            .join(&installed.id)
            .join("data/textures/seven.dds")
            .is_file());
    }
}
