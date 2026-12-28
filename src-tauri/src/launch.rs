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
use crate::plugins::{compute_load_order, write_plugin_lists};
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

struct RuntimePaths {
    helper: PathBuf,
    dir: PathBuf,
}

fn ensure_embedded_file(path: &Path, bytes: &[u8], label: &str) -> AppResult<()> {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() == bytes.len() as u64 {
            return Ok(());
        }
    }
    write_bytes(path, bytes).map_err(|error| {
        AppError::msg(crate::i18n::tr(
            format!("无法释放{label}：{error}。如果游戏正在运行，请先退出后再试"),
            format!(
                "Failed to unpack {label}: {error}. If the game is running, exit it and try again"
            ),
        ))
    })
}

fn ensure_runtime(store: &Store) -> AppResult<RuntimePaths> {
    let dir = store.root().join("runtime");
    fs::create_dir_all(&dir).with_context(|| {
        crate::i18n::tr(
            format!("无法创建运行目录 {}", dir.display()),
            format!("Failed to create the runtime directory {}", dir.display()),
        )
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
        ensure_embedded_file(&helper, HELPER_EXE, &crate::i18n::tr("启动助手", "launch helper"))?;
        ensure_embedded_file(&dll, USVFS_DLL, &crate::i18n::tr("USVFS 运行库", "USVFS runtime"))?;
        ensure_embedded_file(&proxy, USVFS_PROXY, &crate::i18n::tr("USVFS 代理", "USVFS proxy"))?;
        ensure_embedded_file(&msvcp, MSVCP140, &crate::i18n::tr("VC++ 运行库", "VC++ runtime"))?;
        ensure_embedded_file(&vcruntime, VCRUNTIME140, &crate::i18n::tr("VC++ 运行库", "VC++ runtime"))?;
        ensure_embedded_file(
            &vcruntime_1,
            VCRUNTIME140_1,
            &crate::i18n::tr("VC++ 运行库", "VC++ runtime"),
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
                crate::i18n::tr("（日志为空）", "(log is empty)")
            } else {
                text
            }
        }
        Err(_) => crate::i18n::tr("（未能读取启动日志）", "(could not read the launch log)"),
    }
}

pub fn launch_instance(store: &Store, id: &str) -> AppResult<LaunchResult> {
    if crate::runtime::is_instance_running(id) {
        return Err(AppError::msg(crate::i18n::tr(
            "这个实例的游戏已经在运行中，请先停止它",
            "The game for this instance is already running; stop it first",
        )));
    }
    // If an installed (possibly disabled) mod provides a missing master, enable
    // it and put it before its dependents instead of blocking the launch.
    let _ = store.repair_missing_masters(id)?;
    let meta = store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    let base_path = store
        .config_base_path()
        .ok_or_else(|| {
            AppError::msg(crate::i18n::tr(
                "请先登记游戏本体",
                "Register the shared game base first",
            ))
        })?;
    let base = validate_base(&base_path);
    if !base.valid {
        return Err(AppError::msg(crate::i18n::tr(
            format!("游戏本体不可用：{}", base.errors.join("；")),
            format!(
                "The shared game base is unavailable: {}",
                base.errors.join("; ")
            ),
        )));
    }
    if !base.skse_present {
        return Err(AppError::msg(crate::i18n::tr(
            "未找到 skse64_loader.exe，无法通过 SKSE 启动。请先为游戏安装 SKSE。",
            "skse64_loader.exe was not found; install SKSE for the game before launching through SKSE.",
        )));
    }
    let base_root = PathBuf::from(&base.path);

    let global_active = read_global_active_plugins();
    let load = compute_load_order(&base.plugins, &meta.mods, global_active.as_ref());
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
        return Err(AppError::msg(crate::i18n::tr(
            format!(
                "存在缺失的前置插件，无法启动：{}{}。请停用相关 Mod 或补齐前置。",
                preview.join("；"),
                extra
            ),
            format!(
                "Missing master plugins; the game cannot launch: {}{}. Disable the affected mods or install the missing masters.",
                preview.join("; "),
                extra
            ),
        )));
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
                crate::i18n::tr(
                    format!("无法准备实例目录 {}", dir.join(sub).display()),
                    format!("Failed to prepare the instance directory {}", dir.join(sub).display()),
                )
            })?;
    }
    seed_config_files(&dir, &base_root, id)?;
    ensure_save_path(
        &dir.join("config").join("Skyrim.ini"),
        &virtual_save_folder(id),
    )?;
    write_plugin_lists(&dir.join("localappdata"), &load)?;

    // Automatic backup before every launch that has saves.
    let _ = backup_saves(&dir, "auto")?;

    let docs = documents_my_games_dir()
        .ok_or_else(|| {
            AppError::msg(crate::i18n::tr(
                "无法定位系统的“文档”目录",
                "Failed to locate the system Documents folder",
            ))
        })?;
    let local = local_appdata_game_dir()
        .ok_or_else(|| {
            AppError::msg(crate::i18n::tr(
                "无法定位 LocalAppData 目录",
                "Failed to locate the LocalAppData directory",
            ))
        })?;
    fs::create_dir_all(&docs).with_context(|| {
        crate::i18n::tr(
            format!("无法准备目录 {}", docs.display()),
            format!("Failed to prepare the directory {}", docs.display()),
        )
    })?;
    fs::create_dir_all(&local).with_context(|| {
        crate::i18n::tr(
            format!("无法准备目录 {}", local.display()),
            format!("Failed to prepare the directory {}", local.display()),
        )
    })?;
    let physical_saves = docs.join("Saves");
    fs::create_dir_all(&physical_saves).with_context(|| {
        crate::i18n::tr(
            format!("无法准备目录 {}", physical_saves.display()),
            format!("Failed to prepare the directory {}", physical_saves.display()),
        )
    })?;
    let virtual_save_folder_name = virtual_save_folder(id);
    let save_virtual = physical_saves.join(&virtual_save_folder_name);
    if save_virtual.exists() {
        return Err(AppError::msg(crate::i18n::tr(
            format!(
                "检测到与虚拟存档目录冲突的真实目录：{}。请先重命名或移走它。",
                save_virtual.display()
            ),
            format!(
                "A real directory conflicts with the virtual save folder: {}. Rename or move it first.",
                save_virtual.display()
            ),
        )));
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
            return Err(AppError::msg(crate::i18n::tr(
                "相关路径中包含制表符或换行，无法生成启动映射",
                "A related path contains a tab or newline; the launch mapping cannot be generated",
            )));
        }
    }

    let data_dest = base_root.join("Data");
    let overwrite_data = dir.join("overwrite").join("data");
    let overwrite_root = dir.join("overwrite").join("root");
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "exe\t{}",
        base_root.join("skse64_loader.exe").display()
    ));
    lines.push(format!("cwd\t{}", base_root.display()));
    lines.push(format!("log\t{}", log_path.display()));
    lines.push("loglevel\tinfo".to_string());

    let enabled_mods: Vec<_> = meta.mods.iter().filter(|m| m.enabled).collect();
    for entry in &enabled_mods {
        let source = dir.join("mods").join(&entry.id).join("data");
        if source.is_dir() {
            lines.push(format!("mapd\t{}\t{}", data_dest.display(), source.display()));
        }
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        data_dest.display(),
        overwrite_data.display()
    ));

    for entry in &enabled_mods {
        let source = dir.join("mods").join(&entry.id).join("root");
        if source.is_dir() {
            lines.push(format!("mapd\t{}\t{}", base_root.display(), source.display()));
        }
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        base_root.display(),
        overwrite_root.display()
    ));

    let skyrim_ini = dir.join("config").join("Skyrim.ini");
    lines.push(format!(
        "mapf\t{}\t{}",
        docs.join("Skyrim.ini").display(),
        skyrim_ini.display()
    ));
    let prefs_ini = dir.join("config").join("SkyrimPrefs.ini");
    if prefs_ini.is_file() {
        lines.push(format!(
            "mapf\t{}\t{}",
            docs.join("SkyrimPrefs.ini").display(),
            prefs_ini.display()
        ));
    }
    lines.push(format!(
        "mapd\t{}\t{}\tct",
        save_virtual.display(),
        saves_dir(&dir).display()
    ));
    for file in ["plugins.txt", "loadorder.txt"] {
        lines.push(format!(
            "mapf\t{}\t{}",
            local.join(file).display(),
            dir.join("localappdata").join(file).display()
        ));
    }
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
            crate::i18n::tr(
                format!("无法启动隔离助手 {}", runtime.helper.display()),
                format!("Failed to start the isolation helper {}", runtime.helper.display()),
            )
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
                return Err(AppError::msg(crate::i18n::tr(
                    format!("启动助手提前退出（{status}）。\n{}", tail),
                    format!("The launch helper exited early ({status}).\n{tail}"),
                )));
            }
            Err(error) => {
                return Err(AppError::msg(crate::i18n::tr(
                    format!("无法检查启动助手状态：{error}"),
                    format!("Failed to check the launch helper status: {error}"),
                )));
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
}
