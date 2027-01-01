use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{
    InstanceMeta, InstancePackageExport, InstancePackageImportResult, InstancePackageMeta,
    InstancePackagePreview,
    INSTANCE_PACKAGE_FORMAT, INSTANCE_PACKAGE_VERSION,
};
use crate::store::Store;
use crate::util::{new_id, now_ms, validate_mod_id, write_json};

/// Marker entry at the root of every full export archive.
pub const PACKAGE_MARKER: &str = "hsl-package.json";
/// Top-level entries inside an instance folder that a full export leaves out:
/// saves and their backups. Everything else (Mod files, config, overwrite, tools,
/// presets, snapshots, logs, ...) is packaged.
pub const EXCLUDED_ENTRIES: [&str; 2] = ["saves", "backups"];

/// Default archive name offered when exporting an instance.
pub fn default_file_name(name: &str) -> String {
    format!("{}-hsl-full.zip", crate::manifest::file_prefix(name))
}

/// One file that goes into the archive, with its path relative to the
/// instance directory (forward slashes) and its size at collection time.
struct PackageEntry {
    relative: String,
    path: PathBuf,
    size: u64,
}

fn zip_relative(root: &Path, path: &Path) -> AppResult<String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| AppError::msg(crate::tr!("无法读取 {}", path.display())))?;
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_string())
        .collect();
    Ok(parts.join("/"))
}

fn collect_entry(
    root: &Path,
    path: &Path,
    entries: &mut Vec<PackageEntry>,
    total_bytes: &mut u64,
) -> AppResult<()> {
    let link_metadata =
        fs::symlink_metadata(path).with_context(|| crate::tr!("无法读取 {}", path.display()))?;
    // Symlinks / junctions are skipped so a link cycle cannot make the walk
    // loop or pull in files from outside the instance.
    if link_metadata.file_type().is_symlink() {
        return Ok(());
    }
    if link_metadata.is_dir() {
        let mut children: Vec<PathBuf> = fs::read_dir(path)
            .with_context(|| crate::tr!("无法读取 {}", path.display()))?
            .flatten()
            .map(|entry| entry.path())
            .collect();
        children.sort();
        for child in children {
            collect_entry(root, &child, entries, total_bytes)?;
        }
    } else if link_metadata.is_file() {
        entries.push(PackageEntry {
            relative: zip_relative(root, path)?,
            path: path.to_path_buf(),
            size: link_metadata.len(),
        });
        *total_bytes = total_bytes.saturating_add(link_metadata.len());
    }
    Ok(())
}

/// Lists every file under the instance directory except saves and save backups.
/// Returns the entries (sorted by path for a stable archive) and their total size.
fn collect_files(instance_dir: &Path) -> AppResult<(Vec<PackageEntry>, u64)> {
    let mut top: Vec<PathBuf> = fs::read_dir(instance_dir)
        .with_context(|| crate::tr!("无法读取 {}", instance_dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    top.sort();
    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    for path in top {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if EXCLUDED_ENTRIES
            .iter()
            .any(|excluded| name.eq_ignore_ascii_case(excluded))
        {
            continue;
        }
        collect_entry(instance_dir, &path, &mut entries, &mut total_bytes)?;
    }
    Ok((entries, total_bytes))
}

/// Files that are already compressed: storing them avoids wasting CPU on
/// deflate without meaningfully changing the archive size.
fn should_store(path: &Path) -> bool {
    const STORED: [&str; 16] = [
        "bsa", "ba2", "dds", "png", "jpg", "jpeg", "webp", "ogg", "mp3", "mp4", "wem", "bnk",
        "7z", "zip", "rar", "pex",
    ];
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| STORED.contains(&extension.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Sizes at or above this use a ZIP64 local header (individual entries over
/// 4 GiB); the central directory switches to ZIP64 automatically.
const ZIP64_THRESHOLD: u64 = 0xFFFF_0000;
const COPY_BUFFER: usize = 1024 * 1024;

fn zip_error(error: zip::result::ZipError) -> AppError {
    AppError::msg(crate::tr!("无法写入导出压缩包：{}", error))
}

fn zip_write_error(error: std::io::Error) -> AppError {
    AppError::msg(crate::tr!("无法写入导出压缩包：{}", error))
}

fn temp_path_for(destination: &Path) -> PathBuf {
    let mut name = destination.as_os_str().to_os_string();
    name.push(format!(".{}.part", std::process::id()));
    PathBuf::from(name)
}

fn write_archive<F: FnMut(u64, u64, usize, usize)>(
    meta: &InstanceMeta,
    entries: &[PackageEntry],
    total_bytes: u64,
    temp: &Path,
    progress: &mut Option<F>,
) -> AppResult<u64> {
    let total_files = entries.len();
    let file = File::create(temp).with_context(|| crate::tr!("无法写入 {}", temp.display()))?;
    let mut writer = zip::ZipWriter::new(file);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let marker = InstancePackageMeta {
        format: INSTANCE_PACKAGE_FORMAT.to_string(),
        version: INSTANCE_PACKAGE_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        exported_at: now_ms(),
        instance_id: meta.id.clone(),
        instance_name: meta.name.clone(),
        excluded: EXCLUDED_ENTRIES
            .iter()
            .map(|name| name.to_string())
            .collect(),
    };
    let marker_json = serde_json::to_vec_pretty(&marker)?;
    writer
        .start_file(PACKAGE_MARKER, deflated)
        .map_err(zip_error)?;
    writer.write_all(&marker_json).map_err(zip_write_error)?;

    let mut done_bytes = 0u64;
    let mut done_files = 0usize;
    if let Some(callback) = progress.as_mut() {
        callback(0, total_bytes, 0, total_files);
    }
    let mut buffer = vec![0u8; COPY_BUFFER];
    for entry in entries {
        let method = if should_store(&entry.path) {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(method)
            .large_file(entry.size >= ZIP64_THRESHOLD);
        writer
            .start_file(entry.relative.as_str(), options)
            .map_err(zip_error)?;
        let mut source = File::open(&entry.path)
            .with_context(|| crate::tr!("无法读取 {}", entry.path.display()))?;
        loop {
            let read = source
                .read(&mut buffer)
                .with_context(|| crate::tr!("无法读取 {}", entry.path.display()))?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read]).map_err(zip_write_error)?;
            done_bytes = done_bytes.saturating_add(read as u64);
            if let Some(callback) = progress.as_mut() {
                callback(done_bytes, total_bytes, done_files, total_files);
            }
        }
        done_files += 1;
        if let Some(callback) = progress.as_mut() {
            callback(done_bytes, total_bytes, done_files, total_files);
        }
    }
    let file = writer.finish().map_err(zip_error)?;
    let archive_bytes = file
        .metadata()
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    drop(file);
    if let Some(callback) = progress.as_mut() {
        callback(done_bytes, total_bytes, done_files, total_files);
    }
    Ok(archive_bytes)
}

/// Packages every file of an instance except `saves` and `backups` (save
/// backups) into a ZIP archive at `destination`. The archive is first written
/// to a sibling temporary file and only then moved into place, so a failed
/// export never leaves a half-written archive at the chosen path.
pub fn export<F: FnMut(u64, u64, usize, usize)>(
    store: &Store,
    id: &str,
    destination: &Path,
    mut progress: Option<F>,
) -> AppResult<InstancePackageExport> {
    store.ensure_mutable(id)?;
    let meta = store.load_meta(id)?;
    let instance_dir = store.instance_dir(id)?;
    let (entries, total_bytes) = collect_files(&instance_dir)?;
    let file_count = entries.len();

    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .with_context(|| crate::tr!("无法创建目录 {}", parent.display()))?;
        }
    }
    let temp = temp_path_for(destination);
    let written = write_archive(
        &meta,
        &entries,
        total_bytes,
        &temp,
        &mut progress,
    );
    let archive_bytes = match written {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }
    };
    if let Err(error) = fs::rename(&temp, destination) {
        let _ = fs::remove_file(&temp);
        return Err(AppError::msg(crate::tr!(
            "无法写入 {}：{}",
            destination.display(),
            error
        )));
    }
    Ok(InstancePackageExport {
        path: destination.to_string_lossy().to_string(),
        archive_bytes,
        file_count,
        source_bytes: total_bytes,
    })
}

/// One file of an imported package, relative to the target instance directory.
fn archive_entry_path(name: &str) -> AppResult<Option<PathBuf>> {
    if name.eq_ignore_ascii_case(PACKAGE_MARKER) || name.eq_ignore_ascii_case("instance.json") {
        return Ok(None);
    }
    let normalized = name.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(AppError::msg(crate::tr!(
            "实例包包含不安全的路径：{}",
            name
        )));
    }
    let mut relative = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') || part.contains('\0') || is_reserved_name(part) {
            return Err(AppError::msg(crate::tr!(
                "实例包包含不安全的路径：{}",
                name
            )));
        }
        relative.push(part);
    }
    if relative.as_os_str().is_empty() {
        return Err(AppError::msg(crate::tr!(
            "实例包包含不安全的路径：{}",
            name
        )));
    }
    let first = relative
        .components()
        .next()
        .map(|part| part.as_os_str().to_string_lossy().to_string())
        .unwrap_or_default();
    if EXCLUDED_ENTRIES
        .iter()
        .any(|excluded| first.eq_ignore_ascii_case(excluded))
    {
        return Ok(None);
    }
    Ok(Some(relative))
}

/// Windows device names cannot be used as regular file names. Such entries are
/// rejected instead of letting Windows redirect them to a device.
fn is_reserved_name(part: &str) -> bool {
    let trimmed = part.trim_end_matches(|c| c == ' ' || c == '.');
    let base = trimmed
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn read_json_entry<T: DeserializeOwned>(
    archive: &mut zip::ZipArchive<File>,
    name: &str,
) -> AppResult<T> {
    let mut entry = archive.by_name(name).map_err(|_| {
        AppError::msg(crate::tr!("实例包缺少 {} 文件，可能已损坏", name))
    })?;
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|error| {
        AppError::msg(crate::tr!("无法读取实例包：{}", error))
    })?;
    serde_json::from_str(&text).map_err(|error| {
        AppError::msg(crate::tr!("实例包内容无法解析：{}", error))
    })
}

struct PackageInspection {
    marker: InstancePackageMeta,
    meta: InstanceMeta,
    file_count: usize,
    total_bytes: u64,
    folders: Vec<String>,
}

fn inspect_archive(path: &Path) -> AppResult<PackageInspection> {
    let file = File::open(path).with_context(|| crate::tr!("无法读取 {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?;
    if archive.by_name(PACKAGE_MARKER).is_err() {
        return Err(AppError::msg(crate::tr!(
            "这不是花际启动器导出的实例包"
        )));
    }
    let marker: InstancePackageMeta = read_json_entry(&mut archive, PACKAGE_MARKER)?;
    if marker.format != INSTANCE_PACKAGE_FORMAT {
        return Err(AppError::msg(crate::tr!(
            "这不是花际启动器导出的实例包"
        )));
    }
    if marker.version != INSTANCE_PACKAGE_VERSION {
        return Err(AppError::msg(crate::tr!(
            "不支持的实例包版本（v{}），当前只支持 v{}",
            marker.version,
            INSTANCE_PACKAGE_VERSION
        )));
    }
    let meta: InstanceMeta = read_json_entry(&mut archive, "instance.json")?;
    if (!marker.instance_id.is_empty() && meta.id != marker.instance_id)
        || meta
            .mods
            .iter()
            .any(|entry| validate_mod_id(&entry.id).is_err())
    {
        return Err(AppError::msg(crate::tr!(
            "实例包内容不一致，可能已损坏"
        )));
    }

    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut folders: BTreeSet<String> = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?
            .to_string();
        let Some(relative) = archive_entry_path(&name)? else {
            continue;
        };
        if relative.components().count() > 1 {
            if let Some(first) = relative.components().next() {
                folders.insert(first.as_os_str().to_string_lossy().to_string());
            }
        }
        file_count += 1;
        total_bytes = total_bytes.saturating_add(entry.size());
    }
    Ok(PackageInspection {
        marker,
        meta,
        file_count,
        total_bytes,
        folders: folders.into_iter().collect(),
    })
}

fn source_name(meta: &InstanceMeta, marker: &InstancePackageMeta) -> String {
    let name = meta.name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let fallback = marker.instance_name.trim();
    if fallback.is_empty() {
        crate::tr!("导入实例")
    } else {
        fallback.to_string()
    }
}

/// Reads the package metadata and summarizes what importing it would replace in
/// the current instance.
pub fn preview(store: &Store, target_id: &str, path: &Path) -> AppResult<InstancePackagePreview> {
    let target = store.load_meta(target_id)?;
    let inspection = inspect_archive(path)?;
    let source = source_name(&inspection.meta, &inspection.marker);
    let mut warnings = Vec::new();
    if !inspection.meta.mods.is_empty()
        && !inspection
            .folders
            .iter()
            .any(|folder| folder.eq_ignore_ascii_case("mods"))
    {
        warnings.push(crate::tr!(
            "实例包中没有 mods 文件夹，Mod 列表会保留但文件缺失"
        ));
    }
    Ok(InstancePackagePreview {
        source_name: source,
        app_version: inspection.marker.app_version.clone(),
        exported_at: inspection.marker.exported_at,
        target_name: target.name,
        mod_count: inspection.meta.mods.len(),
        file_count: inspection.file_count,
        total_bytes: inspection.total_bytes,
        folders: inspection.folders.clone(),
        excluded: inspection.marker.excluded.clone(),
        warnings,
    })
}

fn extract_archive<F: FnMut(u64, u64, usize, usize)>(
    archive_path: &Path,
    target_dir: &Path,
    total_bytes: u64,
    total_files: usize,
    progress: &mut Option<F>,
) -> AppResult<()> {
    let file = File::open(archive_path)
        .with_context(|| crate::tr!("无法读取 {}", archive_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?;
    let mut done_bytes = 0u64;
    let mut done_files = 0usize;
    if let Some(callback) = progress.as_mut() {
        callback(0, total_bytes, 0, total_files);
    }
    let mut buffer = vec![0u8; COPY_BUFFER];
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?
            .to_string();
        let Some(relative) = archive_entry_path(&name)? else {
            continue;
        };
        let target = target_dir.join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| crate::tr!("无法创建目录 {}", parent.display()))?;
        }
        let mut output = File::create(&target)
            .with_context(|| crate::tr!("无法写入 {}", target.display()))?;
        loop {
            let read = entry
                .read(&mut buffer)
                .map_err(|error| AppError::msg(crate::tr!("无法读取实例包：{}", error)))?;
            if read == 0 {
                break;
            }
            output
                .write_all(&buffer[..read])
                .with_context(|| crate::tr!("无法写入 {}", target.display()))?;
            done_bytes = done_bytes.saturating_add(read as u64);
            if let Some(callback) = progress.as_mut() {
                callback(done_bytes, total_bytes, done_files, total_files);
            }
        }
        done_files += 1;
        if let Some(callback) = progress.as_mut() {
            callback(done_bytes, total_bytes, done_files, total_files);
        }
    }
    Ok(())
}

/// Imports a full instance package into the current instance, replacing its
/// Mod files, config, overwrite, tools, presets, snapshots and logs with the
/// package contents. The instance's identity, its saves, save backups and play
/// history are kept; `Skyrim.ini` and `tools.json` paths are pointed at this
/// instance. The package is extracted into a staging directory first and only
/// swapped in after a complete extraction, so a failure leaves the instance as
/// it was.
pub fn import<F: FnMut(u64, u64, usize, usize)>(
    store: &Store,
    target_id: &str,
    archive_path: &Path,
    mut progress: Option<F>,
) -> AppResult<InstancePackageImportResult> {
    store.ensure_mutable(target_id)?;
    let target_meta = store.load_meta(target_id)?;
    let inspection = inspect_archive(archive_path)?;
    let target_dir = store.instance_dir(target_id)?;
    let Some(parent) = target_dir.parent() else {
        return Err(AppError::msg(crate::tr!("无法读取实例目录")));
    };
    fs::create_dir_all(parent)
        .with_context(|| crate::tr!("无法创建目录 {}", parent.display()))?;
    let staging = parent.join(format!(".import-{}", new_id("i")));
    let replaced = parent.join(format!(".replaced-{}", new_id("i")));
    if staging.exists() || replaced.exists() {
        return Err(AppError::msg(crate::tr!("生成的实例标识发生冲突，请重试")));
    }
    fs::create_dir_all(&staging)
        .with_context(|| crate::tr!("无法创建目录 {}", staging.display()))?;
    let build = (|| -> AppResult<()> {
        extract_archive(
            archive_path,
            &staging,
            inspection.total_bytes,
            inspection.file_count,
            &mut progress,
        )?;
        store.create_instance_dirs(&staging)?;
        // Keep the current instance's saves, save backups and play history.
        for keep in ["saves", "backups"] {
            let from = target_dir.join(keep);
            if from.is_dir() {
                crate::util::copy_dir_all(&from, &staging.join(keep))?;
            }
        }
        let history = staging.join(crate::playstats::PLAY_HISTORY_FILE);
        let target_history = target_dir.join(crate::playstats::PLAY_HISTORY_FILE);
        if target_history.is_file() {
            fs::copy(&target_history, &history)
                .with_context(|| crate::tr!("无法复制 {} 到 {}", target_history.display(), history.display()))?;
        } else if history.is_file() {
            fs::remove_file(&history)
                .with_context(|| crate::tr!("无法删除 {}", history.display()))?;
        }
        // tools.json stores absolute paths inside the source instance directory;
        // point them at this instance instead (the folder name is the id).
        if !inspection.marker.instance_id.is_empty() {
            let tools_path = staging.join("tools.json");
            if tools_path.is_file() {
                if let Ok(text) = fs::read_to_string(&tools_path) {
                    let rewritten =
                        text.replace(&inspection.marker.instance_id, target_id);
                    if rewritten != text {
                        crate::util::write_text(&tools_path, &rewritten)?;
                    }
                }
            }
        }
        let ini = staging.join("config").join("Skyrim.ini");
        if ini.is_file() {
            crate::inifile::ensure_save_path(
                &ini,
                &crate::inifile::virtual_save_folder(target_id),
            )?;
        }
        let meta = InstanceMeta {
            id: target_meta.id.clone(),
            name: target_meta.name.clone(),
            accent: target_meta.accent.clone(),
            created_at: target_meta.created_at,
            last_played_at: target_meta.last_played_at,
            steam_saves: target_meta.steam_saves,
            save_mode: target_meta.save_mode.clone(),
            mods: inspection.meta.mods.clone(),
            plugin_order: inspection.meta.plugin_order.clone(),
            disabled_plugins: inspection.meta.disabled_plugins.clone(),
            play_time_ms: target_meta.play_time_ms,
            save_backup: target_meta.save_backup.clone(),
            auto_snapshot_keep: target_meta.auto_snapshot_keep,
        };
        write_json(&staging.join("instance.json"), &meta)?;
        Ok(())
    })();
    if let Err(error) = build {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if let Err(error) = fs::rename(&target_dir, &replaced) {
        let _ = fs::remove_dir_all(&staging);
        return Err(AppError::msg(crate::tr!(
            "无法替换当前实例内容：{}",
            error
        )));
    }
    if let Err(error) = fs::rename(&staging, &target_dir) {
        let _ = fs::rename(&replaced, &target_dir);
        let _ = fs::remove_dir_all(&staging);
        return Err(AppError::msg(crate::tr!(
            "无法替换当前实例内容：{}",
            error
        )));
    }
    // Best effort: the old content is no longer needed once the swap succeeded.
    let _ = fs::remove_dir_all(&replaced);
    let detail = store.instance_detail(target_id)?;
    Ok(InstancePackageImportResult {
        detail,
        file_count: inspection.file_count,
        total_bytes: inspection.total_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceExportProgress, ModEntry, SaveBackupSettings};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    fn setup_instance(store: &Store, id: &str, name: &str) -> PathBuf {
        let dir = store.instance_dir(id).unwrap();
        for sub in [
            "mods/m_a/Data",
            "config",
            "overwrite/data",
            "saves",
            "backups/saves/old",
            "logs",
            "tools/pandora",
            "localappdata",
        ] {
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
            mods: vec![ModEntry {
                id: "m_a".to_string(),
                name: "甲".to_string(),
                enabled: true,
                plugins: vec!["a.esp".to_string()],
                file_count: 2,
                size_bytes: 8000,
                root_file_count: 0,
                source_archive: "a.zip".to_string(),
                installed_at: 1,
                plugin_headers: vec![],
                nexus_mod_id: None,
                nexus_mod_name: None,
                nexus_file_version_id: None,
                nexus_version: None,
                nexus_url: None,
            }],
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
    fn export_packages_everything_but_saves_and_save_backups() {
        let (temp, store) = setup_store();
        let dir = setup_instance(&store, "i_pkg", "打包测试");
        let binary: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        fs::write(dir.join("mods/m_a/Data/a.esp"), &binary).unwrap();
        fs::write(dir.join("mods/m_a/Data/texture.dds"), vec![7u8; 3000]).unwrap();
        fs::write(
            dir.join("config/Skyrim.ini"),
            "[General]\nsLocalSavePath=Saves\\__HSL_i_pkg__\\\n",
        )
        .unwrap();
        fs::write(dir.join("overwrite/data/out.esp"), b"out").unwrap();
        fs::write(dir.join("logs/launch.log"), b"log").unwrap();
        fs::write(dir.join("tools/pandora/tool.txt"), b"tool").unwrap();
        fs::write(dir.join("tools.json"), "[]").unwrap();
        fs::write(dir.join("localappdata/plugins.txt"), b"plugins").unwrap();
        fs::write(dir.join("conflicts-cache.json"), b"{}").unwrap();
        fs::write(dir.join("saves/Save1.ess"), b"secret-save").unwrap();
        fs::write(dir.join("backups/saves/old/Save1.ess"), b"secret-backup").unwrap();
        crate::presets::create(&store, "i_pkg", "ENB", "enb", "").unwrap();

        let destination = temp.path().join("nested/dir/backup.zip");
        let result = export(
            &store,
            "i_pkg",
            &destination,
            None::<fn(u64, u64, usize, usize)>,
        )
        .unwrap();
        assert_eq!(result.path, destination.to_string_lossy());
        assert_eq!(
            result.archive_bytes,
            fs::metadata(&destination).unwrap().len()
        );

        let file = File::open(&destination).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut names = Vec::new();
        let mut uncompressed = BTreeMap::new();
        for index in 0..archive.len() {
            let entry = archive.by_index(index).unwrap();
            let name = entry.name().unwrap().to_string();
            uncompressed.insert(name.clone(), entry.size());
            names.push(name);
        }
        for expected in [
            "hsl-package.json",
            "instance.json",
            "mods/m_a/Data/a.esp",
            "mods/m_a/Data/texture.dds",
            "config/Skyrim.ini",
            "overwrite/data/out.esp",
            "logs/launch.log",
            "tools/pandora/tool.txt",
            "tools.json",
            "localappdata/plugins.txt",
            "conflicts-cache.json",
            "presets.json",
        ] {
            assert!(names.iter().any(|name| name == expected), "missing {expected}");
        }
        assert!(names.iter().all(|name| !name.contains('\\')));
        assert!(
            names
                .iter()
                .all(|name| !name.starts_with("saves/") && !name.starts_with("backups/"))
        );
        assert!(!names.iter().any(|name| name.contains("secret")));

        let mut marker_text = String::new();
        archive
            .by_name(PACKAGE_MARKER)
            .unwrap()
            .read_to_string(&mut marker_text)
            .unwrap();
        let marker: InstancePackageMeta = serde_json::from_str(&marker_text).unwrap();
        assert_eq!(marker.format, INSTANCE_PACKAGE_FORMAT);
        assert_eq!(marker.version, INSTANCE_PACKAGE_VERSION);
        assert_eq!(marker.instance_id, "i_pkg");
        assert_eq!(marker.instance_name, "打包测试");
        assert_eq!(marker.excluded, vec!["saves", "backups"]);
        assert_eq!(marker.app_version, env!("CARGO_PKG_VERSION"));

        let mut restored = Vec::new();
        archive
            .by_name("mods/m_a/Data/a.esp")
            .unwrap()
            .read_to_end(&mut restored)
            .unwrap();
        assert_eq!(restored, binary);

        // Counts and sizes describe the instance files, not the marker.
        assert_eq!(result.file_count, names.len() - 1);
        let expected_source: u64 = uncompressed
            .iter()
            .filter(|(name, _)| name.as_str() != PACKAGE_MARKER)
            .map(|(_, size)| *size)
            .sum();
        assert_eq!(result.source_bytes, expected_source);
        assert!(result.archive_bytes > 0);
    }

    #[test]
    fn export_overwrites_existing_archive_and_reports_progress() {
        let (temp, store) = setup_store();
        let dir = setup_instance(&store, "i_progress", "进度测试");
        let payload = vec![3u8; 200_000];
        fs::write(dir.join("mods/m_a/Data/a.esp"), &payload).unwrap();

        let destination = temp.path().join("archive.zip");
        fs::write(&destination, b"old archive contents").unwrap();
        let events = RefCell::new(Vec::new());
        let result = export(&store, "i_progress", &destination, Some(|done, total, files, all| {
            events.borrow_mut().push((done, total, files, all));
        }))
        .unwrap();
        assert!(result.archive_bytes > 0);
        // The old contents were replaced by a readable archive.
        let archive = zip::ZipArchive::new(File::open(&destination).unwrap()).unwrap();
        assert!(archive.len() >= 3);

        let events = events.into_inner();
        assert!(events.len() >= 2);
        assert_eq!(events[0], (0, result.source_bytes, 0, result.file_count));
        assert_eq!(
            *events.last().unwrap(),
            (
                result.source_bytes,
                result.source_bytes,
                result.file_count,
                result.file_count
            )
        );
        let mut previous = 0u64;
        for (done, total, files, all) in &events {
            assert_eq!(*total, result.source_bytes);
            assert_eq!(*all, result.file_count);
            assert!(*done >= previous);
            assert!(*files <= *all);
            previous = *done;
        }
        // The temporary file next to the destination is gone after renaming.
        let leftovers: Vec<String> = fs::read_dir(temp.path())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "leftover parts: {leftovers:?}");
        assert_eq!(default_file_name("A/B:C"), "A_B_C-hsl-full.zip");
    }

    #[test]
    fn failed_export_does_not_leave_a_partial_archive() {
        let (temp, store) = setup_store();
        setup_instance(&store, "i_fail", "失败测试");
        // A directory at the destination path cannot be replaced by a file.
        let destination = temp.path().join("existing-dir");
        fs::create_dir_all(&destination).unwrap();
        let error = export(
            &store,
            "i_fail",
            &destination,
            None::<fn(u64, u64, usize, usize)>,
        )
        .unwrap_err();
        assert!(error.to_string().contains("无法写入"));
        let parts: Vec<String> = fs::read_dir(temp.path())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".part"))
            .collect();
        assert!(parts.is_empty(), "leftover parts: {parts:?}");
    }

    #[test]
    fn progress_event_payload_serializes_in_camel_case() {
        let payload = InstanceExportProgress {
            archive_path: "D:/a.zip".to_string(),
            done_bytes: 10,
            total_bytes: 20,
            done_files: 1,
            total_files: 2,
        };
        let json = serde_json::to_string(&payload).unwrap();
        assert!(json.contains("\"archivePath\":\"D:/a.zip\""));
        assert!(json.contains("\"doneBytes\":10"));
        assert!(json.contains("\"totalFiles\":2"));
    }

    #[test]
    fn import_replaces_current_instance_content_and_keeps_saves_and_stats() {
        let (temp, store) = setup_store();
        let source_dir = setup_instance(&store, "i_source", "来源实例");
        let binary: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
        fs::write(source_dir.join("mods/m_a/Data/a.esp"), &binary).unwrap();
        fs::write(
            source_dir.join("config/Skyrim.ini"),
            "[General]\nsLocalSavePath=Saves\\__HSL_i_source__\\\n",
        )
        .unwrap();
        fs::write(source_dir.join("tools/pandora/Pandora.exe"), b"exe").unwrap();
        fs::write(
            source_dir.join("tools.json"),
            r#"[{"id":"pandora","exe":"D:\\data\\instances\\i_source\\tools\\pandora\\Pandora.exe","cwd":"D:\\data\\instances\\i_source\\tools\\pandora"}]"#,
        )
        .unwrap();
        fs::write(source_dir.join("logs/launch.log"), b"log").unwrap();
        fs::write(source_dir.join("saves/Save1.ess"), b"secret-save").unwrap();
        fs::write(source_dir.join("backups/saves/old/Save1.ess"), b"secret-backup")
            .unwrap();
        fs::write(
            source_dir.join(crate::playstats::PLAY_HISTORY_FILE),
            b"source-history",
        )
        .unwrap();
        crate::presets::create(&store, "i_source", "ENB", "enb", "").unwrap();

        let archive = temp.path().join("source.zip");
        export(
            &store,
            "i_source",
            &archive,
            None::<fn(u64, u64, usize, usize)>,
        )
        .unwrap();

        // The target instance already has its own Mods, config, saves and stats.
        let target_dir = setup_instance(&store, "i_target", "目标实例");
        let mut target_meta = store.load_meta("i_target").unwrap();
        target_meta.accent = "gold".to_string();
        target_meta.created_at = 111;
        target_meta.last_played_at = Some(222);
        target_meta.play_time_ms = 12_345;
        target_meta.save_mode = "copy".to_string();
        store.save_meta(&target_meta).unwrap();
        fs::create_dir_all(target_dir.join("mods/m_old")).unwrap();
        fs::write(target_dir.join("mods/m_a/Data/old.esp"), b"old").unwrap();
        fs::write(target_dir.join("mods/m_old/old.esp"), b"old").unwrap();
        fs::write(target_dir.join("overwrite/data/old.esp"), b"old").unwrap();
        fs::write(target_dir.join("stale.txt"), b"stale").unwrap();
        fs::write(target_dir.join("saves/SaveT.ess"), b"target-save").unwrap();
        fs::write(
            target_dir.join("backups/saves/old/SaveT.ess"),
            b"target-backup",
        )
        .unwrap();
        fs::write(
            target_dir.join(crate::playstats::PLAY_HISTORY_FILE),
            b"target-history",
        )
        .unwrap();

        let first_preview = preview(&store, "i_target", &archive).unwrap();
        assert_eq!(first_preview.source_name, "来源实例");
        assert_eq!(first_preview.target_name, "目标实例");
        assert_eq!(first_preview.mod_count, 1);
        // config, logs, mod, tool, tools.json, presets.json, preset-active.json,
        // play-history.json
        assert_eq!(first_preview.file_count, 8);
        assert_eq!(
            first_preview.folders,
            vec!["config", "logs", "mods", "tools"]
        );
        assert!(first_preview.excluded.iter().any(|name| name == "saves"));
        assert!(first_preview.warnings.is_empty());

        let events = RefCell::new(Vec::new());
        let result = import(
            &store,
            "i_target",
            &archive,
            Some(|done, total, files, all| {
                events.borrow_mut().push((done, total, files, all));
            }),
        )
        .unwrap();
        assert_eq!(result.detail.summary.id, "i_target");
        assert_eq!(result.detail.summary.name, "目标实例");
        assert_eq!(result.detail.summary.accent, "gold");
        assert_eq!(result.detail.summary.created_at, 111);
        assert_eq!(result.detail.summary.last_played_at, Some(222));
        assert_eq!(result.detail.summary.play_time_ms, 12_345);
        assert_eq!(result.detail.summary.save_mode, "copy");
        assert_eq!(result.detail.summary.mod_count, 1);
        assert_eq!(result.detail.mods.len(), 1);
        assert_eq!(result.detail.mods[0].name, "甲");
        assert_eq!(result.detail.mods[0].id, "m_a");
        assert_eq!(result.detail.summary.save_count, 1);
        assert_eq!(result.file_count, first_preview.file_count);
        assert_eq!(result.total_bytes, first_preview.total_bytes);

        let events = events.into_inner();
        assert!(events.len() >= 2);
        assert_eq!(events[0], (0, result.total_bytes, 0, result.file_count));
        assert_eq!(
            *events.last().unwrap(),
            (
                result.total_bytes,
                result.total_bytes,
                result.file_count,
                result.file_count
            )
        );

        let target_dir_now = store.instance_dir("i_target").unwrap();
        assert_eq!(
            fs::read(target_dir_now.join("mods/m_a/Data/a.esp")).unwrap(),
            binary
        );
        assert!(!target_dir_now.join("mods/m_a/Data/old.esp").exists());
        assert!(!target_dir_now.join("mods/m_old").exists());
        assert!(!target_dir_now.join("overwrite/data/old.esp").exists());
        assert!(!target_dir_now.join("stale.txt").exists());
        assert!(target_dir_now.join("tools/pandora/Pandora.exe").is_file());
        assert!(target_dir_now.join("presets.json").is_file());
        assert!(target_dir_now.join("logs/launch.log").is_file());
        assert!(!target_dir_now.join(PACKAGE_MARKER).exists());
        assert!(!target_dir_now.join("saves/Save1.ess").exists());
        assert!(!target_dir_now.join("backups/saves/old/Save1.ess").exists());
        assert!(target_dir_now.join("saves/SaveT.ess").is_file());
        assert!(target_dir_now.join("backups/saves/old/SaveT.ess").is_file());
        assert_eq!(
            fs::read(target_dir_now.join(crate::playstats::PLAY_HISTORY_FILE)).unwrap(),
            b"target-history"
        );

        let ini = fs::read_to_string(target_dir_now.join("config/Skyrim.ini")).unwrap();
        assert!(ini.contains("__HSL_i_target__"));
        assert!(!ini.contains("__HSL_i_source__"));
        let tools: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(target_dir_now.join("tools.json")).unwrap())
                .unwrap();
        let exe = tools[0]["exe"].as_str().unwrap();
        assert!(exe.contains("instances\\i_target\\tools"));
        assert!(!exe.contains("i_source"));

        let meta = store.load_meta("i_target").unwrap();
        assert_eq!(meta.id, "i_target");
        assert_eq!(meta.name, "目标实例");
        assert_eq!(meta.save_mode, "copy");
        assert_eq!(meta.play_time_ms, 12_345);
        assert_eq!(meta.mods.len(), 1);
        // The source instance stays untouched.
        assert!(source_dir.join("saves/Save1.ess").is_file());
        assert!(source_dir.join("mods/m_a/Data/a.esp").is_file());

        // Importing the same package again updates the same instance in place.
        let second_preview = preview(&store, "i_target", &archive).unwrap();
        assert_eq!(second_preview.target_name, "目标实例");
        let second = import(&store, "i_target", &archive, None::<fn(u64, u64, usize, usize)>)
            .unwrap();
        assert_eq!(second.detail.summary.id, "i_target");
        assert_eq!(second.detail.summary.name, "目标实例");
        assert_eq!(store.list_instance_ids(), vec!["i_source", "i_target"]);
        assert!(store.instance_dir("i_target").unwrap().join("saves/SaveT.ess").is_file());
    }

    #[test]
    fn preview_rejects_non_packages_and_unsafe_entry_paths() {
        let (temp, store) = setup_store();
        let target_dir = setup_instance(&store, "i_target", "目标实例");
        let plain = temp.path().join("plain.zip");
        {
            let mut writer = zip::ZipWriter::new(File::create(&plain).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("hello.txt", options).unwrap();
            writer.write_all(b"hi").unwrap();
            writer.finish().unwrap();
        }
        let error = preview(&store, "i_target", &plain).unwrap_err();
        assert!(error.to_string().contains("不是花际启动器导出的实例包"));
        assert!(import(
            &store,
            "i_target",
            &plain,
            None::<fn(u64, u64, usize, usize)>
        )
        .is_err());
        // The rejected package leaves the target instance untouched.
        assert!(target_dir.join("mods/m_a/Data").is_dir());
        assert_eq!(store.list_instance_ids(), vec!["i_target"]);

        assert!(archive_entry_path("../evil.txt").is_err());
        assert!(archive_entry_path("mods/../../evil.txt").is_err());
        assert!(archive_entry_path("/abs/path").is_err());
        assert!(archive_entry_path("C:/Windows/evil.dll").is_err());
        assert!(archive_entry_path("mods/CON.txt").is_err());
        assert!(archive_entry_path("mods/a\\..\\..\\b.txt").is_err());
        assert!(archive_entry_path("saves/secret.ess").unwrap().is_none());
        assert!(archive_entry_path("Backups/x").unwrap().is_none());
        assert!(archive_entry_path(PACKAGE_MARKER).unwrap().is_none());
        assert!(archive_entry_path("instance.json").unwrap().is_none());
        assert!(archive_entry_path("INSTANCE.JSON").unwrap().is_none());
        assert_eq!(
            archive_entry_path("mods\\m_a\\Data\\a.esp").unwrap().unwrap(),
            PathBuf::from("mods").join("m_a").join("Data").join("a.esp")
        );
    }

    #[test]
    fn preview_rejects_incomplete_or_mismatched_packages() {
        let (temp, store) = setup_store();
        setup_instance(&store, "i_target", "目标实例");
        let marker = InstancePackageMeta {
            format: INSTANCE_PACKAGE_FORMAT.to_string(),
            version: INSTANCE_PACKAGE_VERSION,
            app_version: "0.0.0".to_string(),
            exported_at: 0,
            instance_id: "i_other".to_string(),
            instance_name: "旧实例".to_string(),
            excluded: vec!["saves".to_string(), "backups".to_string()],
        };
        let write_package = |name: &str, marker: &InstancePackageMeta, meta_json: Option<&str>| {
            let path = temp.path().join(name);
            let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file(PACKAGE_MARKER, options).unwrap();
            writer
                .write_all(serde_json::to_string(marker).unwrap().as_bytes())
                .unwrap();
            if let Some(meta_json) = meta_json {
                writer.start_file("instance.json", options).unwrap();
                writer.write_all(meta_json.as_bytes()).unwrap();
            }
            writer.finish().unwrap();
            path
        };

        let missing_meta = write_package("missing.zip", &marker, None);
        let error = preview(&store, "i_target", &missing_meta).unwrap_err();
        assert!(error.to_string().contains("instance.json"));

        let source_dir = setup_instance(&store, "i_source", "来源");
        let meta_json = fs::read_to_string(source_dir.join("instance.json")).unwrap();
        let mismatched = write_package("mismatch.zip", &marker, Some(&meta_json));
        let error = preview(&store, "i_target", &mismatched).unwrap_err();
        assert!(error.to_string().contains("不一致"));

        let mut newer = marker.clone();
        newer.version = INSTANCE_PACKAGE_VERSION + 1;
        let future = write_package("future.zip", &newer, Some(&meta_json));
        let error = preview(&store, "i_target", &future).unwrap_err();
        assert!(error.to_string().contains("不支持的实例包版本"));
    }
}
