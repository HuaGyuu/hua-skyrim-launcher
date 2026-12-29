use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Local;

use crate::base::{
    documents_my_games_dir, local_appdata_game_dir, read_global_active_plugins, validate_base,
};
use crate::error::{AppError, AppResult, ResultExt};
use crate::inifile::{ensure_save_path, seed_config_files, virtual_save_folder};
use crate::model::{LaunchLogInfo, LaunchResult};
use crate::plugins::{compute_load_order_with_prefs, write_plugin_lists};
use crate::saves::{backup_saves, saves_dir};
use crate::store::Store;
use crate::util::{now_ms, write_bytes, write_text};

const HELPER_EXE: &[u8] = include_bytes!("../../helper/bin/hua_launch_helper.exe");
const USVFS_DLL: &[u8] = include_bytes!("../../helper/bin/usvfs_x64.dll");
const USVFS_PROXY: &[u8] = include_bytes!("../../helper/bin/usvfs_proxy_x64.exe");
const MSVCP140: &[u8] = include_bytes!("../../helper/bin/msvcp140.dll");
const VCRUNTIME140: &[u8] = include_bytes!("../../helper/bin/vcruntime140.dll");
const VCRUNTIME140_1: &[u8] = include_bytes!("../../helper/bin/vcruntime140_1.dll");
const RUNTIME_TAG: &str = "runtime-v2";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) struct RuntimePaths {
    pub(crate) helper: PathBuf,
    pub(crate) dir: PathBuf,
}

fn ensure_embedded_file(path: &Path, bytes: &[u8], label: &str) -> AppResult<()> {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() == bytes.len() as u64 {
            return Ok(());
        }
    }
    write_bytes(path, bytes).map_err(|error| {
        AppError::msg(crate::tr!("无法释放{}：{}。如果游戏正在运行，请先退出后再试", label, error))
    })
}

pub(crate) fn ensure_runtime(store: &Store) -> AppResult<RuntimePaths> {
    let dir = store.root().join("runtime");
    fs::create_dir_all(&dir).with_context(|| {
        crate::tr!("无法创建运行目录 {}", dir.display())
    })?;
    let helper = dir.join("hua_launch_helper.exe");
    let dll = dir.join("usvfs_x64.dll");
    let proxy = dir.join("usvfs_proxy_x64.exe");
    let msvcp = dir.join("msvcp140.dll");
    let vcruntime = dir.join("vcruntime140.dll");
    let vcruntime_1 = dir.join("vcruntime140_1.dll");
    let stamp = dir.join("runtime.stamp");
    let stamp_ok = fs::read_to_string(&stamp)
        .map(|value| value.trim() == RUNTIME_TAG)
        .unwrap_or(false);
    let sizes_ok = [
        (&helper, HELPER_EXE.len()),
        (&dll, USVFS_DLL.len()),
        (&proxy, USVFS_PROXY.len()),
        (&msvcp, MSVCP140.len()),
        (&vcruntime, VCRUNTIME140.len()),
        (&vcruntime_1, VCRUNTIME140_1.len()),
    ]
    .iter()
    .all(|(path, len)| {
        fs::metadata(path)
            .map(|m| m.len() as usize == *len)
            .unwrap_or(false)
    });
    if !(stamp_ok && sizes_ok) {
        ensure_embedded_file(&helper, HELPER_EXE, &crate::tr!("启动助手"))?;
        ensure_embedded_file(&dll, USVFS_DLL, &crate::tr!("USVFS 运行库"))?;
        ensure_embedded_file(&proxy, USVFS_PROXY, &crate::tr!("USVFS 代理"))?;
        ensure_embedded_file(&msvcp, MSVCP140, &crate::tr!("VC++ 运行库"))?;
        ensure_embedded_file(&vcruntime, VCRUNTIME140, &crate::tr!("VC++ 运行库"))?;
        ensure_embedded_file(
            &vcruntime_1,
            VCRUNTIME140_1,
            &crate::tr!("VC++ 运行库"),
        )?;
        write_text(&stamp, RUNTIME_TAG)?;
    }
    Ok(RuntimePaths { helper, dir })
}

pub fn latest_log_info(instance_dir: &Path) -> Option<LaunchLogInfo> {
    let dir = instance_dir.join("logs");
    let entries = fs::read_dir(dir).ok()?;
    let mut logs: Vec<(i64, String)> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("launch-") || !name.ends_with(".log") {
                return None;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            Some((modified, name))
        })
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    logs.into_iter().next().map(|(modified_at, file_name)| LaunchLogInfo {
        file_name,
        modified_at,
    })
}

pub fn read_latest_log(instance_dir: &Path) -> Option<String> {
    let info = latest_log_info(instance_dir)?;
    let path = instance_dir.join("logs").join(info.file_name);
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if text.chars().count() > 60_000 {
        let skip = text.chars().count() - 60_000;
        Some(text.chars().skip(skip).collect())
    } else {
        Some(text)
    }
}

fn unique_launch_stem(logs_dir: &Path) -> String {
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let base = format!("launch-{stamp}");
    if !logs_dir.join(format!("{base}.log")).exists() && !logs_dir.join(format!("{base}.tsv")).exists() {
        return base;
    }
    for suffix in 2..1000 {
        let candidate = format!("launch-{stamp}-{suffix}");
        if !logs_dir.join(format!("{candidate}.log")).exists()
            && !logs_dir.join(format!("{candidate}.tsv")).exists()
        {
            return candidate;
        }
    }
    format!("launch-{stamp}-{}", now_ms())
}

fn read_log_tail(path: &Path) -> String {
    match fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if text.chars().count() > 6000 {
                let skip = text.chars().count() - 6000;
                text.chars().skip(skip).collect()
            } else if text.trim().is_empty() {
                crate::tr!("（日志为空）")
            } else {
                text
            }
        }
        Err(_) => crate::tr!("（未能读取启动日志）"),
    }
}

/// USVFS redirects `NtCreateFile` to the mapping source verbatim and fails with
/// `STATUS_OBJECT_NAME_INVALID` when that source carries the `\\?\` verbatim
/// prefix (`std::fs::canonicalize` adds it, and a migrated data root stores
/// it). Every path written into the launch plan must therefore be a plain
/// Win32 path, or the game silently reads nothing from the mapped Mods.
pub(crate) fn usvfs_path(path: &Path) -> String {
    crate::util::strip_verbatim(path.to_path_buf())
        .display()
        .to_string()
}

/// The per-instance USVFS mappings shared by a game launch and an external
/// tool run: Mod data/root layers, the overwrite layer, INI files, saves and
/// plugin lists.
pub(crate) struct InstanceMappings<'a> {
    pub base_root: &'a Path,
    pub dir: &'a Path,
    pub docs: &'a Path,
    pub local: &'a Path,
    pub save_virtual: &'a Path,
}

pub(crate) fn push_instance_mappings(
    lines: &mut Vec<String>,
    meta: &crate::model::InstanceMeta,
    m: &InstanceMappings<'_>,
) {
    let data_dest = m.base_root.join("Data");
    let overwrite_data = m.dir.join("overwrite").join("data");
    let overwrite_root = m.dir.join("overwrite").join("root");

    let enabled_mods: Vec<_> = meta.mods.iter().filter(|entry| entry.enabled).collect();
    for entry in &enabled_mods {
        let source = m.dir.join("mods").join(&entry.id).join("data");
        if source.is_dir() {
            lines.push(format!("mapd\t{}\t{}", usvfs_path(&data_dest), usvfs_path(&source)));
        }
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        usvfs_path(&data_dest),
        usvfs_path(&overwrite_data)
    ));
    add_preloader_data_mappings(lines, meta, m.dir, &overwrite_data);

    for entry in &enabled_mods {
        let source = m.dir.join("mods").join(&entry.id).join("root");
        add_root_mappings(lines, m.base_root, &source);
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        usvfs_path(m.base_root),
        usvfs_path(&overwrite_root)
    ));

    let skyrim_ini = m.dir.join("config").join("Skyrim.ini");
    if skyrim_ini.is_file() {
        lines.push(format!(
            "mapf\t{}\t{}",
            usvfs_path(&m.docs.join("Skyrim.ini")),
            usvfs_path(&skyrim_ini)
        ));
    }
    let prefs_ini = m.dir.join("config").join("SkyrimPrefs.ini");
    if prefs_ini.is_file() {
        lines.push(format!(
            "mapf\t{}\t{}",
            usvfs_path(&m.docs.join("SkyrimPrefs.ini")),
            usvfs_path(&prefs_ini)
        ));
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        usvfs_path(m.save_virtual),
        usvfs_path(&saves_dir(m.dir))
    ));
    for file in ["plugins.txt", "loadorder.txt"] {
        lines.push(format!(
            "mapf\t{}\t{}",
            usvfs_path(&m.local.join(file)),
            usvfs_path(&m.dir.join("localappdata").join(file))
        ));
    }
}

/// Adds the mapping lines that expose one Mod's `root` layer at the game root.
///
/// `skse64_loader.exe` is deliberately never exposed there: when the SKSE
/// loader is also visible inside the mapped game folder, USVFS rewrites the
/// loader's own module path to the game folder, the loader then resolves a
/// different SKSE DLL location, and SkyrimSE.exe dies right after launch with
/// an access violation at address 0. The loader is started from its real
/// instance path anyway, so the remaining files in that root are mapped one by
/// one (the loader excluded) while every other root Mod keeps a single
/// directory mapping.
fn add_root_mappings(lines: &mut Vec<String>, base_root: &Path, source: &Path) {
    if !source.is_dir() {
        return;
    }
    let has_loader = source.join("skse64_loader.exe").is_file();
    if !has_loader {
        lines.push(format!(
            "mapd\t{}\t{}",
            usvfs_path(base_root),
            usvfs_path(source)
        ));
        return;
    }
    let Ok(items) = fs::read_dir(source) else {
        return;
    };
    let mut entries: Vec<_> = items.flatten().collect();
    entries.sort_by_key(|item| item.file_name());
    for item in entries {
        let name = item.file_name();
        if name
            .to_string_lossy()
            .eq_ignore_ascii_case("skse64_loader.exe")
        {
            continue;
        }
        let path = item.path();
        let destination = base_root.join(&name);
        let kind = if path.is_dir() { "mapd" } else { "mapf" };
        lines.push(format!(
            "{}\t{}\t{}",
            kind,
            usvfs_path(&destination),
            usvfs_path(&path)
        ));
    }
}

/// When an enabled Mod provides `root\SkyrimSE.exe`, USVFS's GetModuleFileName
/// hook reports that Mod's root as the process image path. Engine Fixes 7's
/// preloader builds `<exe dir>\Data\SKSE\Plugins` from that path to find its
/// `EngineFixes_preload.txt`; pointing into the Mod makes it report
/// "failed to search skse plugin directory" and Engine Fixes aborts with
/// "plugin did not preload". Mirror the same Data mapping stack at that
/// directory so the preloader sees the regular virtual Data folder.
fn add_preloader_data_mappings(
    lines: &mut Vec<String>,
    meta: &crate::model::InstanceMeta,
    dir: &Path,
    overwrite_data: &Path,
) {
    // meta.mods is lowest to highest priority: later entries override earlier.
    let Some(exe_dir) = meta
        .mods
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| dir.join("mods").join(&entry.id).join("root"))
        .filter(|root| root.join("SkyrimSE.exe").is_file())
        .last()
    else {
        return;
    };
    let shadow_data = exe_dir.join("Data");
    for entry in meta.mods.iter().filter(|entry| entry.enabled) {
        let source = dir.join("mods").join(&entry.id).join("data");
        if source.is_dir() {
            lines.push(format!(
                "mapd\t{}\t{}",
                usvfs_path(&shadow_data),
                usvfs_path(&source)
            ));
        }
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        usvfs_path(&shadow_data),
        usvfs_path(overwrite_data)
    ));
}

pub fn launch_instance(store: &Store, id: &str) -> AppResult<LaunchResult> {
    if crate::runtime::is_instance_running(id) {
        return Err(AppError::msg(crate::tr!("这个实例的游戏已经在运行中，请先停止它")));
    }
    if crate::tools::has_active_run(id) {
        return Err(AppError::msg(crate::tr!("这个实例有工具正在运行，请先等它结束再启动游戏")));
    }
    // If an installed (possibly disabled) mod provides a missing master, enable
    // it and put it before its dependents instead of blocking the launch.
    let _ = store.repair_missing_masters(id)?;
    let meta = store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    // Mirror save mode keeps the instance saves and the Steam Cloud folder in
    // step: pull the saves Steam downloaded, then push what is already newer.
    if meta.effective_save_mode() == "mirror" {
        let _ = crate::saves::mirror_with_steam(&dir);
    }
    let base_path = store
        .config_base_path()
        .ok_or_else(|| {
            AppError::msg(crate::tr!("请先登记游戏本体"))
        })?;
    let base = validate_base(&base_path);
    if !base.valid {
        return Err(AppError::msg(crate::tr!("游戏本体不可用：{}", base.errors.join("；"))));
    }
    let base_root = PathBuf::from(&base.path);
    // A SKSE shipped by an enabled instance Mod (MO2-style root Mod) wins over
    // the shared game root; the base is only a fallback.
    let (skse_loader, skse_in_instance) = match crate::store::skse_from_mods(&meta, &dir) {
        Some((_, loader)) => (loader, true),
        None if base.skse_present => (base_root.join("skse64_loader.exe"), false),
        None => {
            return Err(AppError::msg(crate::tr!("未找到 skse64_loader.exe，无法通过 SKSE 启动。请先为游戏安装 SKSE。")));
        }
    };

    let global_active = read_global_active_plugins();
    let load = compute_load_order_with_prefs(
        &base.plugins,
        &meta.mods,
        global_active.as_ref(),
        &meta.plugin_order,
        &meta.disabled_plugins,
    );
    if !load.missing_masters.is_empty() {
        let english = crate::i18n::is_english();
        let preview: Vec<String> = load
            .missing_masters
            .iter()
            .take(4)
            .map(|missing| {
                if english {
                    format!("{} requires {}", missing.plugin, missing.master)
                } else {
                    format!("{} 需要 {}", missing.plugin, missing.master)
                }
            })
            .collect();
        let extra = if load.missing_masters.len() > 4 {
            if english {
                format!(" and {} more", load.missing_masters.len() - 4)
            } else {
                format!(" 等 {} 项", load.missing_masters.len())
            }
        } else {
            String::new()
        };
        return Err(AppError::msg(crate::tr!("存在缺失的前置插件，无法启动：{}{}。请停用相关 Mod 或补齐前置。", preview.join("；"), extra)));
    }

    for sub in [
        "overwrite/data",
        "overwrite/root",
        "logs",
        "localappdata",
        "saves",
        "config",
    ] {
        fs::create_dir_all(dir.join(sub))
            .with_context(|| {
                crate::tr!("无法准备实例目录 {}", dir.join(sub).display())
            })?;
    }
    seed_config_files(&dir, &base_root, id)?;
    ensure_save_path(
        &dir.join("config").join("Skyrim.ini"),
        &virtual_save_folder(id),
    )?;
    write_plugin_lists(&dir.join("localappdata"), &load)?;

    // Automatic backup before launch, following the instance backup policy.
    let backup_policy = meta.save_backup.clone();
    if backup_policy.auto_enabled && backup_policy.before_launch {
        let keep = backup_policy.keep_auto.clamp(1, 100) as usize;
        let _ = backup_saves(&dir, "auto", keep)?;
    }

    let docs = documents_my_games_dir()
        .ok_or_else(|| {
            AppError::msg(crate::tr!("无法定位系统的“文档”目录"))
        })?;
    let local = local_appdata_game_dir()
        .ok_or_else(|| {
            AppError::msg(crate::tr!("无法定位 LocalAppData 目录"))
        })?;
    fs::create_dir_all(&docs).with_context(|| {
        crate::tr!("无法准备目录 {}", docs.display())
    })?;
    fs::create_dir_all(&local).with_context(|| {
        crate::tr!("无法准备目录 {}", local.display())
    })?;
    let physical_saves = docs.join("Saves");
    fs::create_dir_all(&physical_saves).with_context(|| {
        crate::tr!("无法准备目录 {}", physical_saves.display())
    })?;
    let virtual_save_folder_name = virtual_save_folder(id);
    let save_virtual = physical_saves.join(&virtual_save_folder_name);
    if save_virtual.exists() {
        return Err(AppError::msg(crate::tr!("检测到与虚拟存档目录冲突的真实目录：{}。请先重命名或移走它。", save_virtual.display())));
    }

    let runtime = ensure_runtime(store)?;
    let logs_dir = dir.join("logs");
    let stem = unique_launch_stem(&logs_dir);
    let plan_path = logs_dir.join(format!("{stem}.tsv"));
    let log_path = logs_dir.join(format!("{stem}.log"));

    let path_fields = [
        &base_root,
        &dir,
        &docs,
        &local,
        &runtime.dir,
        &logs_dir,
    ];
    for field in path_fields {
        let text = field.to_string_lossy();
        if text.contains('\t') || text.contains('\n') || text.contains('\r') {
            return Err(AppError::msg(crate::tr!("相关路径中包含制表符或换行，无法生成启动映射")));
        }
    }

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("exe\t{}", usvfs_path(&skse_loader)));
    if skse_in_instance {
        // The loader lives inside the instance, so it cannot infer the game
        // folder from its own location; point it at the real runtime.
        lines.push("arg\t-altexe".to_string());
        lines.push(format!("arg\t{}", usvfs_path(&base_root.join("SkyrimSE.exe"))));
    }
    lines.push(format!("cwd\t{}", usvfs_path(&base_root)));
    lines.push(format!("log\t{}", usvfs_path(&log_path)));
    lines.push("loglevel\tinfo".to_string());
    push_instance_mappings(
        &mut lines,
        &meta,
        &InstanceMappings {
            base_root: &base_root,
            dir: &dir,
            docs: &docs,
            local: &local,
            save_virtual: &save_virtual,
        },
    );
    write_text(&plan_path, &(lines.join("\n") + "\n"))?;

    let mut command = Command::new(&runtime.helper);
    command
        .arg("--config")
        .arg(&plan_path)
        .current_dir(&runtime.dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .with_context(|| {
            crate::tr!("无法启动隔离助手 {}", runtime.helper.display())
        })?;
    let helper_pid = child.id();

    // Wait until the helper confirms that the loader was spawned, or fails.
    // Large mod lists can take a while to map, so do not treat a slow start as
    // an error; only an early exit without a "spawned loader" marker is fatal.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let spawned = fs::read_to_string(&log_path)
            .map(|text| text.contains("spawned loader pid="))
            .unwrap_or(false);
        if spawned {
            break;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let tail = read_log_tail(&log_path);
                if spawned && status.success() {
                    break;
                }
                return Err(AppError::msg(crate::tr!("启动助手提前退出（{}）。\n{}", status, tail)));
            }
            Err(error) => {
                return Err(AppError::msg(crate::tr!("无法检查启动助手状态：{}", error)));
            }
            Ok(None) => {}
        }
        if Instant::now() >= deadline {
            // The helper is still running; mapping is just taking longer than
            // usual. Let it continue and report success to the UI.
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }

    let started_at = now_ms();
    crate::runtime::register_session(id, helper_pid, &log_path, store.root(), started_at)?;
    let mut updated = store.load_meta(id)?;
    updated.last_played_at = Some(started_at);
    store.save_meta(&updated)?;

    Ok(LaunchResult {
        log_path: log_path.to_string_lossy().to_string(),
        helper_pid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_embedded_runtime_files() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store::new(temp.path().to_path_buf());
        let runtime = ensure_runtime(&store).unwrap();
        assert!(runtime.helper.is_file());
        assert!(runtime.dir.join("usvfs_x64.dll").is_file());
        assert!(runtime.dir.join("usvfs_proxy_x64.exe").is_file());
        assert!(runtime.dir.join("runtime.stamp").is_file());
    }

    #[test]
    fn latest_log_picks_newest_launch_log() {
        let temp = tempfile::tempdir().unwrap();
        let logs = temp.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("launch-20260101-000000.log"), "old").unwrap();
        thread::sleep(Duration::from_millis(20));
        fs::write(logs.join("launch-20260101-000001.log"), "new").unwrap();
        fs::write(logs.join("launch-20260101-000002.tsv"), "map").unwrap();
        let info = latest_log_info(temp.path()).unwrap();
        assert_eq!(info.file_name, "launch-20260101-000001.log");
        assert_eq!(read_latest_log(temp.path()).as_deref(), Some("new"));
    }

    #[test]
    fn plan_paths_drop_the_verbatim_prefix() {
        assert_eq!(
            usvfs_path(Path::new(r"\\?\D:\data\SkyrimSpecialEditionMods\instances\i_test\mods\m_1\data")),
            r"D:\data\SkyrimSpecialEditionMods\instances\i_test\mods\m_1\data"
        );
        assert_eq!(usvfs_path(Path::new(r"D:\game\Data")), r"D:\game\Data");
        assert_eq!(
            usvfs_path(Path::new(r"\\?\UNC\server\share\mods")),
            r"\\server\share\mods"
        );
    }

    #[test]
    fn root_mapping_hides_the_skse_loader_but_keeps_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("game");
        let root = temp.path().join("mods").join("m_skse").join("root");
        fs::create_dir_all(root.join("enbseries")).unwrap();
        fs::write(root.join("skse64_loader.exe"), b"loader").unwrap();
        fs::write(root.join("skse64_1_7_104.dll"), b"dll").unwrap();
        fs::write(root.join("d3d11.dll"), b"proxy").unwrap();

        let mut lines = Vec::new();
        add_root_mappings(&mut lines, &base, &root);
        assert_eq!(lines.len(), 3);
        assert!(lines
            .iter()
            .all(|line| !line.to_ascii_lowercase().contains("skse64_loader.exe")));
        assert!(lines
            .iter()
            .any(|line| line.starts_with("mapf\t") && line.ends_with("skse64_1_7_104.dll")));
        assert!(lines
            .iter()
            .any(|line| line.starts_with("mapd\t") && line.ends_with("enbseries")));

        // A root folder without the SKSE loader keeps the single directory mapping.
        let plain = temp.path().join("mods").join("m_enb").join("root");
        fs::create_dir_all(&plain).unwrap();
        let mut plain_lines = Vec::new();
        add_root_mappings(&mut plain_lines, &base, &plain);
        assert_eq!(plain_lines.len(), 1);
        assert!(plain_lines[0].starts_with("mapd\t"));
    }

    fn launch_mod(id: &str, enabled: bool) -> crate::model::ModEntry {
        crate::model::ModEntry {
            id: id.into(),
            name: id.into(),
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

    #[test]
    fn preloader_data_mapping_mirrors_data_when_a_mod_supplies_skyrimse_exe() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let lower = dir.join("mods").join("m_low");
        let exe_mod = dir.join("mods").join("m_exe");
        fs::create_dir_all(lower.join("data")).unwrap();
        fs::create_dir_all(exe_mod.join("data")).unwrap();
        fs::create_dir_all(exe_mod.join("root")).unwrap();
        fs::write(exe_mod.join("root").join("SkyrimSE.exe"), b"exe").unwrap();

        let meta = crate::model::InstanceMeta {
            id: "i_test".into(),
            name: "test".into(),
            accent: "frost".into(),
            created_at: 0,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".into(),
            mods: vec![launch_mod("m_low", true), launch_mod("m_exe", true)],
            plugin_order: vec![],
            disabled_plugins: vec![],
            play_time_ms: 0,
            save_backup: Default::default(),
            auto_snapshot_keep: None,
        };
        let overwrite_data = dir.join("overwrite").join("data");
        let mut lines = Vec::new();
        add_preloader_data_mappings(&mut lines, &meta, dir, &overwrite_data);

        let shadow = exe_mod.join("root").join("Data");
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines.iter().any(|line| line
            .starts_with(&format!("mapd\t{}\t", usvfs_path(&shadow)))
            && line.ends_with(&usvfs_path(&lower.join("data")))));
        assert!(lines.iter().any(|line| line
            .starts_with(&format!("mapd\t{}\t", usvfs_path(&shadow)))
            && line.ends_with(&usvfs_path(&exe_mod.join("data")))));
        assert!(lines.iter().any(|line| line
            == &format!(
                "mapd\t{}\t{}\tct",
                usvfs_path(&shadow),
                usvfs_path(&overwrite_data)
            )));
    }

    #[test]
    fn preloader_data_mapping_is_skipped_without_instance_skyrimse_exe() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::create_dir_all(dir.join("mods").join("m_plain").join("data")).unwrap();
        let meta = crate::model::InstanceMeta {
            id: "i_test".into(),
            name: "test".into(),
            accent: "frost".into(),
            created_at: 0,
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".into(),
            mods: vec![launch_mod("m_plain", true)],
            plugin_order: vec![],
            disabled_plugins: vec![],
            play_time_ms: 0,
            save_backup: Default::default(),
            auto_snapshot_keep: None,
        };
        let mut lines = Vec::new();
        add_preloader_data_mappings(
            &mut lines,
            &meta,
            dir,
            &dir.join("overwrite").join("data"),
        );
        assert!(lines.is_empty());
    }
}
