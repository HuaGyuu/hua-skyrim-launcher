use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sevenz_rust2::{ArchiveReader, Password};
use zip::ZipArchive;

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{ArchiveGroup, ArchiveGroupChoice, ArchivePreview, ModEntry, PluginRef};
use crate::plugins::parse_plugin_header;
use crate::util::{copy_dir_all, new_id, now_ms};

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
    Config,
}

impl Layer {
    fn directory(self) -> &'static str {
        match self {
            Layer::Data => "data",
            Layer::Root => "root",
            Layer::Config => "config",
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
    config_files: u64,
    size_bytes: u64,
}

impl Stats {
    fn add(&mut self, layer: Layer, bytes: u64) {
        match layer {
            Layer::Data => self.data_files += 1,
            Layer::Root => self.root_files += 1,
            Layer::Config => self.config_files += 1,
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
        other => Err(AppError::msg(crate::tr!("仅支持 .zip 和 .7z 格式的 Mod 压缩包（收到：.{}）", other))),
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

fn is_runtime_root_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".bat") || lower.ends_with(".cmd") || lower.ends_with(".ps1") {
        return false;
    }
    matches!(
        lower.rsplit('.').next().unwrap_or(""),
        "dll" | "exe" | "ini" | "ccc"
    )
}

/// Normalizes archive entries, drops metadata files and removes a single
/// wrapper folder when the whole archive is nested inside one.
fn prepare_entries(raw_files: &[String]) -> Vec<(String, String)> {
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
    let strip = compute_strip(&normalized);
    let mut entries = Vec::with_capacity(normalized.len());
    for path in normalized {
        let rel = strip_wrapper(&path, &strip).to_string();
        if rel.is_empty() {
            continue;
        }
        entries.push((path, rel));
    }
    entries
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupKind {
    Data,
    Root,
    Config,
    Skip,
}

impl GroupKind {
    fn as_str(self) -> &'static str {
        match self {
            GroupKind::Data => "data",
            GroupKind::Root => "root",
            GroupKind::Config => "config",
            GroupKind::Skip => "skip",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "data" | "mod" => Some(GroupKind::Data),
            "root" | "gameroot" => Some(GroupKind::Root),
            "config" => Some(GroupKind::Config),
            "skip" | "ignore" => Some(GroupKind::Skip),
            _ => None,
        }
    }
}

/// File types that mean "this folder belongs in the game's Data directory".
const ASSET_EXTS: &[&str] = &[
    "dds", "nif", "esp", "esm", "esl", "bsa", "ba2", "fuz", "xwm", "wav", "hkx", "swf",
    "gfx", "pex", "kf", "tri", "hdt", "seq", "spt", "egm", "egt", "lip",
];

fn file_ext(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}

/// Entries are grouped by their first path segment; files sitting at the very
/// top of the archive share the empty key so the wizard can move them together.
fn group_key(rel: &str) -> String {
    match rel.split_once('/') {
        Some((first, _)) => format!("{}/", first.to_ascii_lowercase()),
        None => String::new(),
    }
}

fn default_group_kind(key: &str, files: &[&str]) -> GroupKind {
    if key.is_empty() {
        let has_runtime = files.iter().any(|rel| {
            let name = rel.rsplit('/').next().unwrap_or("");
            is_known_root_name(&name.to_ascii_lowercase()) || is_runtime_root_file(name)
        });
        return if has_runtime {
            GroupKind::Root
        } else {
            GroupKind::Data
        };
    }
    let first = key.trim_end_matches('/');
    if first == "data" {
        return GroupKind::Data;
    }
    if first == "fomod" {
        return GroupKind::Skip;
    }
    if KNOWN_ROOT_NAMES.contains(&first) {
        return GroupKind::Root;
    }
    if files.iter().all(|rel| file_ext(rel) == "ini") {
        // A folder holding only INI files is a game config preset.
        return GroupKind::Config;
    }
    if is_known_data_dir(first) {
        return GroupKind::Data;
    }
    // Unknown folder: guess from the file types it contains, so source trees
    // and bundled tools default to skipped while asset folders are imported.
    let assets = files
        .iter()
        .filter(|rel| {
            let name = rel.rsplit('/').next().unwrap_or("");
            ASSET_EXTS.contains(&file_ext(name).as_str())
        })
        .count();
    if !files.is_empty() && assets * 2 >= files.len() {
        GroupKind::Data
    } else {
        GroupKind::Skip
    }
}

fn group_kinds(entries: &[(String, String)]) -> HashMap<String, GroupKind> {
    let mut grouped: HashMap<String, Vec<&str>> = HashMap::new();
    for (_, rel) in entries {
        grouped.entry(group_key(rel)).or_default().push(rel.as_str());
    }
    grouped
        .into_iter()
        .map(|(key, files)| {
            let kind = default_group_kind(&key, &files);
            (key, kind)
        })
        .collect()
}

fn build_plan(raw_files: &[String]) -> AppResult<Plan> {
    build_choice_plan(raw_files, &HashMap::<String, GroupKind>::new())
}

fn build_choice_plan(
    raw_files: &[String],
    choices: &HashMap<String, GroupKind>,
) -> AppResult<Plan> {
    let entries = prepare_entries(raw_files);
    if entries.is_empty() {
        return Err(AppError::msg(crate::tr!("压缩包中没有可安装的文件")));
    }

    let defaults = group_kinds(&entries);
    let mut kinds: HashMap<String, GroupKind> = defaults.clone();
    for (key, kind) in choices {
        if kinds.contains_key(key) {
            kinds.insert(key.clone(), *kind);
        }
    }

    let mut targets: HashMap<String, (Layer, String)> = HashMap::new();
    for (raw, rel) in &entries {
        let kind = kinds
            .get(&group_key(rel))
            .copied()
            .unwrap_or(GroupKind::Data);
        let lower = rel.to_ascii_lowercase();
        let target = match kind {
            GroupKind::Skip => continue,
            GroupKind::Config => {
                let relative = match rel.split_once('/') {
                    Some((_, rest)) if !rest.is_empty() => rest.to_string(),
                    _ => rel.clone(),
                };
                (Layer::Config, relative)
            }
            GroupKind::Data => {
                if let Some(rest) = lower.strip_prefix("data/") {
                    if rest.is_empty() {
                        continue;
                    }
                    (Layer::Data, rel[5..].to_string())
                } else {
                    (Layer::Data, rel.clone())
                }
            }
            GroupKind::Root => {
                if lower.starts_with("data/") {
                    (Layer::Data, rel[5..].to_string())
                } else if rel.contains('/') {
                    (Layer::Root, rel.clone())
                } else if matches!(file_ext(rel).as_str(), "esp" | "esm" | "esl")
                    || (!is_runtime_root_file(rel) && !is_known_root_name(&lower))
                {
                    // Plugins and loose documents stay in Data so they never
                    // land in the game root by mistake.
                    (Layer::Data, rel.clone())
                } else {
                    (Layer::Root, rel.clone())
                }
            }
        };
        targets.insert(raw.clone(), target);
    }

    if targets.is_empty() {
        return Err(AppError::msg(crate::tr!("按当前分类没有可安装的文件，请至少保留一类")));
    }
    Ok(Plan { targets })
}

fn list_archive_entries(path: &Path, format: ArchiveFormat) -> AppResult<Vec<(String, u64)>> {
    match format {
        ArchiveFormat::Zip => {
            let file = File::open(path).with_context(|| {
                crate::tr!("无法打开 {}", path.display())
            })?;
            let mut archive = ZipArchive::new(file).with_context(|| {
                crate::tr!("无法读取 ZIP：{}", path.display())
            })?;
            let mut names = Vec::with_capacity(archive.len());
            for index in 0..archive.len() {
                let entry = archive
                    .by_index_raw(index)
                    .with_context(|| {
                        crate::tr!("ZIP 条目损坏（{}）", path.display())
                    })?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry
                    .name()
                    .with_context(|| {
                        crate::tr!("ZIP 文件名无效（{}）", path.display())
                    })?;
                names.push((name.to_string(), entry.size()));
            }
            Ok(names)
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(path).with_context(|| {
                crate::tr!("无法打开 {}", path.display())
            })?;
            let reader = ArchiveReader::new(file, Password::empty()).map_err(|e| {
                AppError::msg(crate::tr!("无法读取 7z：{}（{}）", path.display(), e))
            })?;
            Ok(reader
                .archive()
                .files
                .iter()
                .filter(|entry| !entry.is_directory())
                .map(|entry| (entry.name.clone(), entry.size))
                .collect())
        }
    }
}

fn list_archive_files(path: &Path, format: ArchiveFormat) -> AppResult<Vec<String>> {
    Ok(list_archive_entries(path, format)?
        .into_iter()
        .map(|(name, _)| name)
        .collect())
}

const MAX_METADATA_BYTES: u64 = 4_000_000;

/// Reads one small entry (FOMOD metadata) without unpacking the whole archive.
fn read_entry(
    path: &Path,
    format: ArchiveFormat,
    wanted: &str,
    max_bytes: u64,
) -> Option<Vec<u8>> {
    match format {
        ArchiveFormat::Zip => {
            let file = File::open(path).ok()?;
            let mut archive = ZipArchive::new(file).ok()?;
            for index in 0..archive.len() {
                let mut entry = archive.by_index(index).ok()?;
                let name_cow = entry.name().ok()?;
                let name = normalize_raw(&name_cow)?;
                if name == wanted && entry.size() <= max_bytes {
                    let mut buffer = Vec::new();
                    entry.read_to_end(&mut buffer).ok()?;
                    return Some(buffer);
                }
            }
            None
        }
        ArchiveFormat::SevenZ => {
            let file = File::open(path).ok()?;
            let mut reader = ArchiveReader::new(file, Password::empty()).ok()?;
            let actual = reader
                .archive()
                .files
                .iter()
                .filter(|entry| !entry.is_directory() && entry.size <= max_bytes)
                .find(|entry| normalize_raw(&entry.name).as_deref() == Some(wanted))
                .map(|entry| entry.name.clone())?;
            reader.read_file(&actual).ok()
        }
    }
}

const MAX_FOMOD_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

fn image_mime(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

/// Reads an image referenced by a FOMOD config straight from the archive, so
/// the wizard can preview options before anything is extracted.
pub fn read_fomod_image(
    archive_path: &Path,
    image_path: &str,
) -> AppResult<(Vec<u8>, &'static str)> {
    if !archive_path.is_file() {
        return Err(AppError::msg(crate::tr!(
            "找不到 Mod 压缩包：{}",
            archive_path.display()
        )));
    }
    let format = archive_format(archive_path)?;
    let Some(normalized) = normalize_raw(image_path) else {
        return Err(AppError::msg(crate::tr!(
            "FOMOD 图片路径无效：{}",
            image_path
        )));
    };
    let raw_entries = list_archive_entries(archive_path, format)?;
    let raw_files: Vec<String> = raw_entries.into_iter().map(|(name, _)| name).collect();
    let prepared = prepare_entries(&raw_files);
    let raw = prepared
        .iter()
        .find_map(|(raw, rel)| rel.eq_ignore_ascii_case(&normalized).then(|| raw.clone()))
        .ok_or_else(|| {
            AppError::msg(crate::tr!(
                "压缩包里找不到 FOMOD 图片：{}",
                image_path
            ))
        })?;
    let bytes = read_entry(archive_path, format, &raw, MAX_FOMOD_IMAGE_BYTES)
        .ok_or_else(|| {
            AppError::msg(crate::tr!("无法读取 FOMOD 图片：{}", image_path))
        })?;
    Ok((bytes, image_mime(&normalized)))
}

/// Info-only FOMODs (for example a warning page made entirely of NotUsable
/// entries) have no file mapping at all and must fall back to the regular
/// archive classification. When mappings exist, always keep the FOMOD wizard
/// so locked/NotUsable entries are not accidentally installed by a fallback.
fn fomod_has_file_mappings(config: &crate::model::FomodConfig) -> bool {
    config
        .required_files
        .iter()
        .any(|mapping| !mapping.source.trim().is_empty())
        || config
        .steps
        .iter()
        .flat_map(|step| step.groups.iter())
        .flat_map(|group| group.plugins.iter())
        .any(|plugin| {
            plugin
                .files
                .iter()
                .any(|mapping| !mapping.source.trim().is_empty())
        })
}

/// Detects whether a FOMOD config actually selects between optional folders.
fn fomod_needs_choice(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    text.contains("<folder")
}

/// Pre-scans an archive and reports how each top-level folder would be
/// installed, so the import wizard can show and adjust it before writing.
pub fn scan_archive(archive_path: &Path) -> AppResult<ArchivePreview> {
    if !archive_path.is_file() {
        return Err(AppError::msg(crate::tr!("找不到 Mod 压缩包：{}", archive_path.display())));
    }
    let format = archive_format(archive_path)?;
    let raw_entries = list_archive_entries(archive_path, format)?;
    let sizes: HashMap<String, u64> = raw_entries
        .iter()
        .filter_map(|(name, size)| normalize_raw(name).map(|normalized| (normalized, *size)))
        .collect();
    let raw_files: Vec<String> = raw_entries.into_iter().map(|(name, _)| name).collect();
    let entries = prepare_entries(&raw_files);
    if entries.is_empty() {
        return Err(AppError::msg(crate::tr!("压缩包中没有可安装的文件")));
    }

    let fomod_raw = entries.iter().find_map(|(raw, rel)| {
        let lower = rel.to_ascii_lowercase();
        if lower == "fomod/moduleconfig.xml" {
            Some(raw.clone())
        } else {
            None
        }
    });
    let fomod_present = fomod_raw.is_some()
        || entries
            .iter()
            .any(|(_, rel)| rel.to_ascii_lowercase().starts_with("fomod/"));
    let fomod_bytes = fomod_raw
        .as_deref()
        .and_then(|raw| read_entry(archive_path, format, raw, MAX_METADATA_BYTES));
    let fomod_requires_choice = fomod_bytes
        .as_deref()
        .map(fomod_needs_choice)
        .unwrap_or(false);
    let fomod = fomod_bytes
        .as_deref()
        .and_then(crate::fomod::parse)
        .filter(fomod_has_file_mappings);
    let had_fomod_config = fomod_bytes.is_some();

    let kinds = group_kinds(&entries);
    let mut buckets: HashMap<String, (usize, u64, Vec<String>)> = HashMap::new();
    for (raw, rel) in &entries {
        let slot = buckets.entry(group_key(rel)).or_default();
        slot.0 += 1;
        slot.1 = slot.1.saturating_add(sizes.get(raw).copied().unwrap_or(0));
        if slot.2.len() < 5 {
            slot.2.push(rel.clone());
        }
    }

    let mut groups: Vec<ArchiveGroup> = buckets
        .into_iter()
        .map(|(prefix, (file_count, size_bytes, samples))| {
            let kind = kinds.get(&prefix).copied().unwrap_or(GroupKind::Data);
            ArchiveGroup {
                prefix,
                kind: kind.as_str().to_string(),
                file_count,
                size_bytes,
                samples,
            }
        })
        .collect();
    groups.sort_by(|a, b| match (a.prefix.is_empty(), b.prefix.is_empty()) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.prefix.cmp(&b.prefix),
    });

    let total_files = entries.len();
    let total_bytes = groups.iter().map(|group| group.size_bytes).sum();
    let mut warnings: Vec<String> = Vec::new();
    if fomod.is_some() {
        warnings.push(crate::tr!("检测到 FOMOD 安装向导：将按向导的步骤选择要安装的选项。"));
    } else if had_fomod_config {
        warnings.push(crate::tr!(
            "该 FOMOD 只有说明或不可选的选项，将按压缩包目录结构自动分类安装。"
        ));
    }
    let overwrites_game = groups.iter().any(|group| {
        group.kind == "root"
            && group
                .samples
                .iter()
                .any(|sample| matches!(file_ext(sample).as_str(), "exe" | "dll"))
    });
    if overwrites_game {
        warnings.push(crate::tr!("根目录分类包含 exe/dll，只会在这个实例启动时覆盖游戏文件，其他实例不受影响。"));
    }
    let skipped = groups
        .iter()
        .filter(|group| group.kind == "skip")
        .count();
    if skipped > 0 {
        warnings.push(crate::tr!("有 {} 个顶层目录默认跳过（源码、说明或工具），可在下方改成安装。", skipped));
    }

    Ok(ArchivePreview {
        path: archive_path.to_string_lossy().to_string(),
        format: match format {
            ArchiveFormat::Zip => "zip",
            ArchiveFormat::SevenZ => "7z",
        }
        .to_string(),
        total_files,
        total_bytes,
        groups,
        fomod_present,
        fomod_requires_choice,
        fomod,
        warnings,
    })
}

fn safe_join(base: &Path, rel: &str) -> AppResult<PathBuf> {
    let mut path = base.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return Err(AppError::msg(crate::tr!("压缩包包含不安全的路径：{}", rel)));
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
    let mut output = File::create(&destination).with_context(|| {
        crate::tr!("无法写入 {}", destination.display())
    })?;
    let bytes = io::copy(reader, &mut output).with_context(|| {
        crate::tr!("解压 {} 失败", destination.display())
    })?;
    stats.add(layer, bytes);
    Ok(())
}

fn extract_zip(
    archive_path: &Path,
    temp_dir: &Path,
    plan: &Plan,
    stats: &mut Stats,
    progress: Option<&Progress<'_>>,
) -> AppResult<()> {
    let file = File::open(archive_path).with_context(|| {
        crate::tr!("无法打开 {}", archive_path.display())
    })?;
    let mut archive = ZipArchive::new(file).with_context(|| {
        crate::tr!("无法读取 ZIP：{}", archive_path.display())
    })?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .with_context(|| {
                crate::tr!("ZIP 条目损坏（{}）", archive_path.display())
            })?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .with_context(|| {
                crate::tr!("ZIP 文件名无效（{}）", archive_path.display())
            })?
            .to_string();
        write_target(temp_dir, plan, &name, &mut entry, stats)?;
        if let Some(progress) = progress {
            progress.report(stats);
        }
    }
    Ok(())
}

fn extract_7z(
    archive_path: &Path,
    temp_dir: &Path,
    plan: &Plan,
    stats: &mut Stats,
    progress: Option<&Progress<'_>>,
) -> AppResult<()> {
    let file = File::open(archive_path).with_context(|| {
        crate::tr!("无法打开 {}", archive_path.display())
    })?;
    let mut reader = ArchiveReader::new(file, Password::empty()).map_err(|e| {
        AppError::msg(crate::tr!("无法读取 7z：{}（{}）", archive_path.display(), e))
    })?;
    reader
        .for_each_entries(|entry, data| {
            if entry.is_directory() {
                return Ok(true);
            }
            write_target(temp_dir, plan, entry.name(), data, stats).map_err(|e| {
                sevenz_rust2::Error::Other(Cow::Owned(e.to_string()))
            })?;
            if let Some(progress) = progress {
                progress.report(stats);
            }
            Ok(true)
        })
        .map_err(|e| {
            AppError::msg(crate::tr!("解压 7z 失败：{}", e))
        })?;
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

pub fn install_archive(
    archive_path: &Path,
    mods_dir: &Path,
    config_dir: &Path,
) -> AppResult<ModEntry> {
    install_archive_with_progress(archive_path, mods_dir, config_dir, &[], None)
}

/// Installs an archive using the per-group classification chosen in the import
/// wizard. Groups missing from `choices` fall back to their default kind.
pub fn install_archive_with(
    archive_path: &Path,
    mods_dir: &Path,
    config_dir: &Path,
    choices: &[ArchiveGroupChoice],
) -> AppResult<ModEntry> {
    install_archive_with_progress(archive_path, mods_dir, config_dir, choices, None)
}

pub fn install_archive_with_progress(
    archive_path: &Path,
    mods_dir: &Path,
    config_dir: &Path,
    choices: &[ArchiveGroupChoice],
    progress: Option<&dyn Fn(u64, u64, usize, usize)>,
) -> AppResult<ModEntry> {
    let format = archive_format(archive_path)?;
    let entries = list_archive_entries(archive_path, format)?;
    let sizes: HashMap<String, u64> = entries
        .iter()
        .filter_map(|(name, size)| normalize_raw(name).map(|key| (key, *size)))
        .collect();
    let raw_files: Vec<String> = entries.into_iter().map(|(name, _)| name).collect();
    let choice_map: HashMap<String, GroupKind> = choices
        .iter()
        .filter_map(|choice| {
            GroupKind::parse(&choice.kind).map(|kind| (choice.prefix.to_ascii_lowercase(), kind))
        })
        .collect();
    let plan = build_choice_plan(&raw_files, &choice_map)?;
    let total_files = plan.targets.len();
    let total_bytes: u64 = plan
        .targets
        .keys()
        .map(|key| sizes.get(key).copied().unwrap_or(0))
        .sum();
    extract_into_mod(
        archive_path,
        mods_dir,
        config_dir,
        format,
        &plan,
        progress,
        total_bytes,
        total_files,
    )
}

/// Installs an archive following its FOMOD `ModuleConfig.xml`: only the files
/// of the selected plugins are written, each at the destination the FOMOD
/// declares (relative to the game `Data` folder).
pub fn install_archive_fomod(
    archive_path: &Path,
    mods_dir: &Path,
    config_dir: &Path,
    selected: &[String],
    progress: Option<&dyn Fn(u64, u64, usize, usize)>,
) -> AppResult<ModEntry> {
    let format = archive_format(archive_path)?;
    let entries = list_archive_entries(archive_path, format)?;
    let sizes: HashMap<String, u64> = entries
        .iter()
        .filter_map(|(name, size)| normalize_raw(name).map(|key| (key, *size)))
        .collect();
    let raw_files: Vec<String> = entries.into_iter().map(|(name, _)| name).collect();
    let prepared = prepare_entries(&raw_files);
    let fomod_raw = prepared
        .iter()
        .find_map(|(raw, rel)| rel.eq_ignore_ascii_case("fomod/moduleconfig.xml").then(|| raw.clone()))
        .ok_or_else(|| AppError::msg(crate::tr!("压缩包里没有找到 FOMOD 安装配置")))?;
    let config = read_entry(archive_path, format, &fomod_raw, MAX_METADATA_BYTES)
        .and_then(|bytes| crate::fomod::parse(&bytes))
        .ok_or_else(|| AppError::msg(crate::tr!("无法读取 FOMOD 安装配置")))?;
    if !fomod_has_file_mappings(&config) {
        return install_archive_with_progress(archive_path, mods_dir, config_dir, &[], progress);
    }
    let plan = build_fomod_plan(&prepared, &config, selected)?;
    let total_files = plan.targets.len();
    let total_bytes: u64 = plan
        .targets
        .keys()
        .map(|key| sizes.get(key).copied().unwrap_or(0))
        .sum();
    extract_into_mod(
        archive_path,
        mods_dir,
        config_dir,
        format,
        &plan,
        progress,
        total_bytes,
        total_files,
    )
}

fn build_fomod_plan(
    entries: &[(String, String)],
    config: &crate::model::FomodConfig,
    selected: &[String],
) -> AppResult<Plan> {
    let mut plugins = Vec::new();
    for step in &config.steps {
        for group in &step.groups {
            for plugin in &group.plugins {
                if selected.iter().any(|id| id == &plugin.id) {
                    plugins.push(plugin);
                }
            }
        }
    }
    if plugins.is_empty() && config.required_files.is_empty() {
        return Err(AppError::msg(crate::tr!("还没有在 FOMOD 向导里选择要安装的选项")));
    }
    let mut targets: HashMap<String, (Layer, String)> = HashMap::new();
    for mapping in &config.required_files {
        apply_fomod_mapping(&mut targets, entries, mapping);
    }
    for plugin in plugins {
        for mapping in &plugin.files {
            apply_fomod_mapping(&mut targets, entries, mapping);
        }
    }
    if targets.is_empty() {
        return Err(AppError::msg(crate::tr!("选中的 FOMOD 选项里没有可安装的文件")));
    }
    Ok(Plan { targets })
}

fn apply_fomod_mapping(
    targets: &mut HashMap<String, (Layer, String)>,
    entries: &[(String, String)],
    mapping: &crate::model::FomodFileMapping,
) {
    let source = mapping.source.replace('\\', "/");
    let source = source.trim_matches('/').to_ascii_lowercase();
    if source.is_empty() {
        return;
    }
    let destination = mapping.destination.replace('\\', "/");
    let destination = destination.trim_matches('/').to_string();
    if mapping.is_folder {
        let prefix = format!("{source}/");
        for (raw, rel) in entries {
            let lower = rel.to_ascii_lowercase();
            if lower.starts_with(&prefix) {
                let rest = &rel[prefix.len()..];
                let target = if destination.is_empty() {
                    rest.to_string()
                } else {
                    format!("{destination}/{rest}")
                };
                targets.insert(raw.clone(), (Layer::Data, target));
            }
        }
    } else {
        for (raw, rel) in entries {
            if rel.eq_ignore_ascii_case(&source) {
                let target = if destination.is_empty() {
                    rel.clone()
                } else {
                    destination.clone()
                };
                targets.insert(raw.clone(), (Layer::Data, target));
            }
        }
    }
}

fn extract_into_mod(
    archive_path: &Path,
    mods_dir: &Path,
    config_dir: &Path,
    format: ArchiveFormat,
    plan: &Plan,
    progress: Option<&dyn Fn(u64, u64, usize, usize)>,
    total_bytes: u64,
    total_files: usize,
) -> AppResult<ModEntry> {
    if !archive_path.is_file() {
        return Err(AppError::msg(crate::tr!("找不到 Mod 压缩包：{}", archive_path.display())));
    }
    fs::create_dir_all(mods_dir).with_context(|| {
        crate::tr!("无法创建 mods 目录")
    })?;
    let mod_id = new_id("m");
    let temp_dir = mods_dir.join(format!("{mod_id}.partial"));
    let final_dir = mods_dir.join(&mod_id);
    if temp_dir.exists() || final_dir.exists() {
        return Err(AppError::msg(crate::tr!("生成的 Mod 标识发生冲突，请重试")));
    }
    fs::create_dir_all(&temp_dir)?;

    let progress = progress.map(|callback| Progress {
        total_bytes,
        total_files,
        callback,
    });
    let mut stats = Stats::default();
    let extraction = match format {
        ArchiveFormat::Zip => extract_zip(archive_path, &temp_dir, plan, &mut stats, progress.as_ref()),
        ArchiveFormat::SevenZ => extract_7z(archive_path, &temp_dir, plan, &mut stats, progress.as_ref()),
    };
    if let Err(error) = extraction {
        let _ = fs::remove_dir_all(&temp_dir);
        return Err(error);
    }
    if stats.config_files > 0 {
        let source = temp_dir.join("config");
        if let Err(error) = copy_dir_all(&source, config_dir) {
            let _ = fs::remove_dir_all(&temp_dir);
            return Err(error);
        }
        let _ = fs::remove_dir_all(&source);
    }

    if stats.data_files == 0 && stats.root_files == 0 {
        let _ = fs::remove_dir_all(&temp_dir);
        if stats.config_files > 0 {
            return Err(AppError::msg(crate::tr!("这个压缩包只包含 INI 配置，配置已写入当前实例，没有需要安装的 Mod 文件")));
        }
        return Err(AppError::msg(crate::tr!("压缩包中没有可安装的文件")));
    }

    if stats.data_files == 0 {
        let _ = fs::remove_dir_all(temp_dir.join("data"));
    }
    if stats.root_files == 0 {
        let _ = fs::remove_dir_all(temp_dir.join("root"));
    }

    let plugin_headers = collect_plugins(&temp_dir);
    fs::rename(&temp_dir, &final_dir).with_context(|| {
        crate::tr!("无法完成 Mod 安装：{}", final_dir.display())
    })?;

    let name = archive_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| crate::tr!("未命名 Mod"));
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
        nexus_mod_id: None,
        nexus_mod_name: None,
        nexus_file_version_id: None,
        nexus_version: None,
        nexus_url: None,
    })
}

struct Progress<'a> {
    total_bytes: u64,
    total_files: usize,
    callback: &'a dyn Fn(u64, u64, usize, usize),
}

impl Progress<'_> {
    fn report(&self, stats: &Stats) {
        let done_files = (stats.data_files + stats.root_files + stats.config_files) as usize;
        (self.callback)(stats.size_bytes, self.total_bytes, done_files, self.total_files);
    }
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
    fn skips_fomod_metadata_by_default() {
        let plan = build_plan(&names(&[
            "fomod/ModuleConfig.xml",
            "textures/a.dds",
        ]))
        .unwrap();
        assert!(plan.target_for("fomod/ModuleConfig.xml").is_none());
        assert_eq!(plan.target_for("textures/a.dds").unwrap().0, Layer::Data);
    }

    #[test]
    fn classifies_prerequisite_pack_and_honours_choices() {
        let files = names(&[
            "Data/Dawnguard.esm",
            "skse64_loader.exe",
            "vcruntime140.dll",
            "Skyrim/Skyrim.ini",
            "src/common/main.cpp",
            "说明/readme.txt",
            "readme.txt",
        ]);
        let plan = build_plan(&files).unwrap();
        assert_eq!(
            plan.target_for("Data/Dawnguard.esm"),
            Some((Layer::Data, "Dawnguard.esm".to_string()))
        );
        assert_eq!(plan.target_for("skse64_loader.exe").unwrap().0, Layer::Root);
        assert_eq!(plan.target_for("vcruntime140.dll").unwrap().0, Layer::Root);
        assert_eq!(
            plan.target_for("Skyrim/Skyrim.ini"),
            Some((Layer::Config, "Skyrim.ini".to_string()))
        );
        assert!(plan.target_for("src/common/main.cpp").is_none());
        assert_eq!(plan.target_for("readme.txt").unwrap().0, Layer::Data);

        let mut choices = HashMap::new();
        choices.insert("src/".to_string(), GroupKind::Data);
        choices.insert("skyrim/".to_string(), GroupKind::Skip);
        let custom = build_choice_plan(&files, &choices).unwrap();
        assert_eq!(
            custom.target_for("src/common/main.cpp"),
            Some((Layer::Data, "src/common/main.cpp".to_string()))
        );
        assert!(custom.target_for("Skyrim/Skyrim.ini").is_none());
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
        let config_dir = dir.path().join("config");
        let installed = install_archive(&archive_path, &mods_dir, &config_dir).unwrap();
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
        let config_dir = dir.path().join("config");
        let installed = install_archive(&archive_path, &mods_dir, &config_dir).unwrap();
        assert_eq!(installed.name, "Seven Mod");
        assert_eq!(installed.plugins, vec!["Seven.esp"]);
        assert_eq!(installed.file_count, 2);
        assert!(mods_dir
            .join(&installed.id)
            .join("data/textures/seven.dds")
            .is_file());
    }

    #[test]
    fn info_only_fomod_falls_back_to_archive_classification() {
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("Prereq.zip");
        let xml = r#"<?xml version="1.0" encoding="utf-16"?>
<config>
  <moduleName>前置包</moduleName>
  <installSteps><installStep name="说明"><optionalFileGroups>
    <group name="错误" type="SelectAny"><plugins>
      <plugin name="说明">
        <description>仅说明</description>
        <image path="fomod\pic.png" />
        <typeDescriptor><type name="NotUsable" /></typeDescriptor>
      </plugin>
    </plugins></group>
  </optionalFileGroups></installStep></installSteps>
</config>"#;
        let mut encoded = vec![0xFF, 0xFE];
        for unit in xml.encode_utf16() {
            encoded.extend_from_slice(&unit.to_le_bytes());
        }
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
            writer.start_file("fomod/ModuleConfig.xml", options).unwrap();
            writer.write_all(&encoded).unwrap();
            writer.start_file("fomod/pic.png", options).unwrap();
            writer.write_all(b"PNGDATA").unwrap();
            writer.start_file("Data/Info.esp", options).unwrap();
            writer.write_all(&plugin).unwrap();
            writer.start_file("skse64_loader.exe", options).unwrap();
            writer.write_all(b"loader").unwrap();
            writer.finish().unwrap();
        }

        let preview = scan_archive(&archive_path).unwrap();
        assert!(preview.fomod.is_none(), "info-only FOMOD must not open the choice wizard");
        assert!(preview.fomod_present);
        assert!(preview.warnings.iter().any(|warning| warning.contains("FOMOD")));
        assert!(preview.groups.iter().any(|group| group.kind == "root"));

        let (bytes, mime) = read_fomod_image(&archive_path, r"fomod\pic.png").unwrap();
        assert_eq!(bytes, b"PNGDATA");
        assert_eq!(mime, "image/png");

        let mods_dir = dir.path().join("mods");
        let config_dir = dir.path().join("config");
        let installed = install_archive_fomod(&archive_path, &mods_dir, &config_dir, &[], None).unwrap();
        assert_eq!(installed.file_count, 1);
        assert_eq!(installed.root_file_count, 1);
        assert!(mods_dir.join(&installed.id).join("data/Info.esp").is_file());
        assert!(mods_dir.join(&installed.id).join("root/skse64_loader.exe").is_file());
    }

    #[test]
    fn only_info_only_fomods_fall_back() {
        let with_files = crate::fomod::parse(
            br#"<config><moduleName>Mod</moduleName><installSteps><installStep name="Step">
<optionalFileGroups><group name="Group" type="SelectAny"><plugins><plugin name="Patch">
<files><folder source="Patch" destination="" /></files>
<typeDescriptor><type name="Optional" /></typeDescriptor>
</plugin></plugins></group></optionalFileGroups>
</installStep></installSteps></config>"#,
        )
        .unwrap();
        assert!(fomod_has_file_mappings(&with_files));

        let locked_only = crate::fomod::parse(
            br#"<config><moduleName>Info</moduleName><installSteps><installStep name="Step">
<optionalFileGroups><group name="Group" type="SelectAny"><plugins><plugin name="Info">
<files><folder source="Info" destination="" /></files>
<typeDescriptor><type name="NotUsable" /></typeDescriptor>
</plugin></plugins></group></optionalFileGroups>
</installStep></installSteps></config>"#,
        )
        .unwrap();
        assert!(fomod_has_file_mappings(&locked_only));

        let info_only = crate::fomod::parse(
            br#"<config><moduleName>Info</moduleName><installSteps><installStep name="Step">
<optionalFileGroups><group name="Group" type="SelectAny"><plugins><plugin name="Info">
<typeDescriptor><type name="NotUsable" /></typeDescriptor>
</plugin></plugins></group></optionalFileGroups>
</installStep></installSteps></config>"#,
        )
        .unwrap();
        assert!(!fomod_has_file_mappings(&info_only));
    }

    #[test]
    fn fomod_required_install_files_are_installed_without_being_selected() {
        let dir = tempfile::tempdir().unwrap();
        let archive_path = dir.path().join("Required Pack.zip");
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<config>
  <moduleName>Required Pack</moduleName>
  <requiredInstallFiles>
    <folder source="0-SMP物理前置AIO" destination="" />
    <file source="note.txt" destination="docs/note.txt" />
  </requiredInstallFiles>
  <installSteps><installStep name="Step"><optionalFileGroups>
    <group name="Group" type="SelectAny"><plugins>
      <plugin name="Optional"><files><folder source="Option" destination="" /></files>
        <typeDescriptor><type name="Optional" /></typeDescriptor>
      </plugin>
    </plugins></group>
  </optionalFileGroups></installStep></installSteps>
</config>"#;
        {
            let file = File::create(&archive_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file("fomod/ModuleConfig.xml", options).unwrap();
            writer.write_all(xml.as_bytes()).unwrap();
            writer.start_file("0-SMP物理前置AIO/SKSE/Plugins/hdtSMP64.dll", options).unwrap();
            writer.write_all(b"hdt").unwrap();
            writer.start_file("0-SMP物理前置AIO/meshes/x.hkx", options).unwrap();
            writer.write_all(b"hkx").unwrap();
            writer.start_file("note.txt", options).unwrap();
            writer.write_all(b"note").unwrap();
            writer.start_file("Option/a.txt", options).unwrap();
            writer.write_all(b"a").unwrap();
            writer.finish().unwrap();
        }
        let preview = scan_archive(&archive_path).unwrap();
        let fomod = preview.fomod.expect("FOMOD with required files opens the wizard");
        assert_eq!(fomod.required_files.len(), 2);
        let selected = vec![fomod.steps[0].groups[0].plugins[0].id.clone()];
        let mods_dir = dir.path().join("mods");
        let config_dir = dir.path().join("config");
        let installed = install_archive_fomod(&archive_path, &mods_dir, &config_dir, &selected, None).unwrap();
        let data = mods_dir.join(&installed.id).join("data");
        assert!(data.join("SKSE/Plugins/hdtSMP64.dll").is_file(), "required folder must be installed: {data:?}");
        assert!(data.join("meshes/x.hkx").is_file());
        assert!(data.join("docs/note.txt").is_file());
        assert!(data.join("a.txt").is_file());
        assert_eq!(installed.file_count, 4);
    }
}
