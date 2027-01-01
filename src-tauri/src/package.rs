use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{
    InstanceMeta, InstancePackageExport, InstancePackageMeta,
    INSTANCE_PACKAGE_FORMAT, INSTANCE_PACKAGE_VERSION,
};
use crate::store::Store;
use crate::util::now_ms;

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
}
