use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::base::{documents_my_games_dir, local_appdata_game_dir, validate_base};
use crate::error::{AppError, AppResult, ResultExt};
use crate::inifile::virtual_save_folder;
use crate::launch::{ensure_runtime, push_instance_mappings, usvfs_path, InstanceMappings};
use crate::model::{PandoraInstallProgress, Tool, ToolRunInfo};
use crate::store::Store;
use crate::util::{now_ms, write_text};

const TOOLS_FILE: &str = "tools.json";
pub const PANDORA_TOOL_ID: &str = "pandora";
const PANDORA_API_LATEST: &str =
    "https://api.github.com/repos/Monitor221hz/Pandora-Behaviour-Engine-Plus/releases/latest";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ActiveRun {
    info: ToolRunInfo,
}

static RUNS: LazyLock<Mutex<Vec<ActiveRun>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn lock_runs() -> std::sync::MutexGuard<'static, Vec<ActiveRun>> {
    RUNS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_tools(dir: &Path) -> AppResult<Vec<Tool>> {
    let path = dir.join(TOOLS_FILE);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&path)
        .with_context(|| crate::tr!("无法读取 {}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&text).with_context(|| crate::tr!("无法解析 {}", path.display()))
}

fn write_tools(dir: &Path, tools: &[Tool]) -> AppResult<()> {
    write_text(
        &dir.join(TOOLS_FILE),
        &serde_json::to_string_pretty(tools)?,
    )
}

fn new_tool_id() -> String {
    let hex = uuid::Uuid::new_v4().simple().to_string();
    format!("t_{}", &hex[..12])
}

pub fn list_tools(store: &Store, instance_id: &str) -> AppResult<Vec<Tool>> {
    let _ = store.load_meta(instance_id)?;
    let dir = store.instance_dir(instance_id)?;
    read_tools(&dir)
}

pub fn save_tool(
    store: &Store,
    instance_id: &str,
    tool_id: Option<&str>,
    name: &str,
    exe: &str,
    args: Vec<String>,
    cwd: &str,
) -> AppResult<Vec<Tool>> {
    store.ensure_mutable(instance_id)?;
    let _ = store.load_meta(instance_id)?;
    let dir = store.instance_dir(instance_id)?;
    let name = name.trim();
    let exe = exe.trim();
    if name.is_empty() {
        return Err(AppError::msg(crate::tr!("工具名称不能为空")));
    }
    if exe.is_empty() {
        return Err(AppError::msg(crate::tr!("请填写可执行文件路径")));
    }
    if !Path::new(exe).is_file() {
        return Err(AppError::msg(crate::tr!("找不到可执行文件：{}", exe)));
    }
    if args
        .iter()
        .any(|arg| arg.chars().any(|c| matches!(c, '\t' | '\n' | '\r')))
    {
        return Err(AppError::msg(crate::tr!("参数中不能包含制表符或换行")));
    }
    let cwd = cwd.trim().to_string();
    if !cwd.is_empty() && !Path::new(&cwd).is_dir() {
        return Err(AppError::msg(crate::tr!("工作目录不存在：{}", cwd)));
    }

    let mut tools = read_tools(&dir)?;
    match tool_id {
        Some(id) => {
            let Some(tool) = tools.iter_mut().find(|item| item.id == id) else {
                return Err(AppError::msg(crate::tr!("工具不存在，可能已被删除")));
            };
            tool.name = name.to_string();
            tool.exe = exe.to_string();
            tool.args = args;
            tool.cwd = cwd;
        }
        None => tools.push(Tool {
            id: new_tool_id(),
            name: name.to_string(),
            exe: exe.to_string(),
            args,
            cwd,
            created_at: now_ms(),
            origin: String::new(),
            version: String::new(),
        }),
    }
    write_tools(&dir, &tools)?;
    Ok(tools)
}

pub fn delete_tool(store: &Store, instance_id: &str, tool_id: &str) -> AppResult<Vec<Tool>> {
    store.ensure_mutable(instance_id)?;
    let _ = store.load_meta(instance_id)?;
    let dir = store.instance_dir(instance_id)?;
    let mut tools = read_tools(&dir)?;
    let before = tools.len();
    tools.retain(|item| item.id != tool_id);
    if tools.len() == before {
        return Err(AppError::msg(crate::tr!("工具不存在，可能已被删除")));
    }
    write_tools(&dir, &tools)?;
    Ok(tools)
}

/// Substitutes the per-instance path placeholders an external tool's
/// arguments may contain.
pub fn expand_arg(arg: &str, instance_dir: &Path, base_root: &Path) -> String {
    arg.replace("{instance}", &instance_dir.to_string_lossy())
        .replace(
            "{overwrite}",
            &instance_dir.join("overwrite").join("data").to_string_lossy(),
        )
        .replace("{base}", &base_root.to_string_lossy())
}

pub fn has_active_run(instance_id: &str) -> bool {
    lock_runs()
        .iter()
        .any(|run| run.info.instance_id == instance_id && run.info.state == "running")
}

fn read_log_tail(path: &str) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if text.chars().count() > 8000 {
        let skip = text.chars().count() - 8000;
        text.chars().skip(skip).collect()
    } else {
        text
    }
}

pub fn list_tool_runs(instance_id: &str) -> Vec<ToolRunInfo> {
    let mut out: Vec<ToolRunInfo> = lock_runs()
        .iter()
        .filter(|run| run.info.instance_id == instance_id)
        .map(|run| run.info.clone())
        .collect();
    for run in &mut out {
        run.log_tail = read_log_tail(&run.log_path);
    }
    out.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    out.truncate(20);
    out
}

fn unique_tool_stem(dir: &Path) -> String {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let base = format!("tool-{stamp}");
    if !dir.join(format!("{base}.log")).exists() && !dir.join(format!("{base}.tsv")).exists() {
        return base;
    }
    for suffix in 2..1000 {
        let candidate = format!("tool-{stamp}-{suffix}");
        if !dir.join(format!("{candidate}.log")).exists()
            && !dir.join(format!("{candidate}.tsv")).exists()
        {
            return candidate;
        }
    }
    format!("tool-{stamp}-{}", now_ms())
}

pub fn run_tool(store: &Store, instance_id: &str, tool_id: &str) -> AppResult<ToolRunInfo> {
    if crate::runtime::is_instance_running(instance_id) {
        return Err(AppError::msg(crate::tr!("这个实例的游戏正在运行，请先停止游戏再运行工具")));
    }
    if has_active_run(instance_id) {
        return Err(AppError::msg(crate::tr!("这个实例已有工具正在运行，请等它结束")));
    }

    let meta = store.load_meta(instance_id)?;
    let dir = store.instance_dir(instance_id)?;
    let tools = read_tools(&dir)?;
    let tool = tools
        .iter()
        .find(|item| item.id == tool_id)
        .cloned()
        .ok_or_else(|| AppError::msg(crate::tr!("工具不存在，可能已被删除")))?;

    let exe = PathBuf::from(tool.exe.trim());
    if !exe.is_file() {
        return Err(AppError::msg(crate::tr!("找不到可执行文件：{}", tool.exe)));
    }
    let base_path = store
        .config_base_path()
        .ok_or_else(|| AppError::msg(crate::tr!("请先登记游戏本体")))?;
    let base = validate_base(&base_path);
    if !base.valid {
        return Err(AppError::msg(crate::tr!("游戏本体不可用：{}", base.errors.join("；"))));
    }
    let base_root = PathBuf::from(&base.path);

    let docs = documents_my_games_dir()
        .ok_or_else(|| AppError::msg(crate::tr!("无法定位系统的“文档”目录")))?;
    let local = local_appdata_game_dir()
        .ok_or_else(|| AppError::msg(crate::tr!("无法定位 LocalAppData 目录")))?;
    let save_virtual = docs.join("Saves").join(virtual_save_folder(instance_id));

    let runtime = ensure_runtime(store)?;
    let logs_dir = dir.join("logs").join("tools");
    fs::create_dir_all(&logs_dir)
        .with_context(|| crate::tr!("无法创建目录 {}", logs_dir.display()))?;
    let stem = unique_tool_stem(&logs_dir);
    let plan_path = logs_dir.join(format!("{stem}.tsv"));
    let log_path = logs_dir.join(format!("{stem}.log"));

    let cwd = if tool.cwd.trim().is_empty() {
        exe.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| base_root.clone())
    } else {
        PathBuf::from(tool.cwd.trim())
    };
    if !cwd.is_dir() {
        return Err(AppError::msg(crate::tr!("工作目录不存在：{}", cwd.display())));
    }

    for path in [
        exe.as_path(),
        cwd.as_path(),
        &base_root,
        &dir,
        &docs,
        &local,
        &runtime.dir,
        &logs_dir,
    ] {
        let text = path.to_string_lossy();
        if text.contains('\t') || text.contains('\n') || text.contains('\r') {
            return Err(AppError::msg(crate::tr!("相关路径中包含制表符或换行，无法生成启动映射")));
        }
    }

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("exe\t{}", usvfs_path(&exe)));
    for arg in &tool.args {
        let expanded = expand_arg(arg, &dir, &base_root);
        if expanded.chars().any(|c| matches!(c, '\t' | '\n' | '\r')) {
            return Err(AppError::msg(crate::tr!("参数中不能包含制表符或换行")));
        }
        lines.push(format!("arg\t{}", expanded));
    }
    lines.push(format!("cwd\t{}", usvfs_path(&cwd)));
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
        .with_context(|| crate::tr!("无法启动隔离助手 {}", runtime.helper.display()))?;

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut early: Option<std::process::ExitStatus> = None;
    loop {
        let spawned = fs::read_to_string(&log_path)
            .map(|text| text.contains("spawned loader pid="))
            .unwrap_or(false);
        if spawned {
            break;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                early = Some(status);
                break;
            }
            Err(error) => {
                return Err(AppError::msg(crate::tr!("无法检查启动助手状态：{}", error)));
            }
            Ok(None) => {}
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }

    if let Some(status) = early {
        let tail = read_log_tail(&log_path.to_string_lossy());
        if !status.success() {
            return Err(AppError::msg(crate::tr!(
                "工具启动助手提前退出（{}）。\n{}",
                status,
                tail
            )));
        }
        let info = ToolRunInfo {
            run_id: format!("r_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
            instance_id: instance_id.to_string(),
            tool_id: tool.id.clone(),
            tool_name: tool.name.clone(),
            log_path: log_path.to_string_lossy().to_string(),
            started_at: now_ms(),
            finished_at: Some(now_ms()),
            exit_code: status.code(),
            state: "exited".to_string(),
            log_tail: tail,
        };
        lock_runs().push(ActiveRun { info: info.clone() });
        return Ok(info);
    }

    let run_id = format!("r_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
    let info = ToolRunInfo {
        run_id: run_id.clone(),
        instance_id: instance_id.to_string(),
        tool_id: tool.id.clone(),
        tool_name: tool.name.clone(),
        log_path: log_path.to_string_lossy().to_string(),
        started_at: now_ms(),
        finished_at: None,
        exit_code: None,
        state: "running".to_string(),
        log_tail: read_log_tail(&log_path.to_string_lossy()),
    };
    {
        let mut runs = lock_runs();
        runs.push(ActiveRun { info: info.clone() });
        if runs.len() > 40 {
            let extra = runs.len() - 40;
            runs.drain(0..extra);
        }
    }
    thread::spawn(move || {
        let status = child.wait();
        let mut runs = lock_runs();
        if let Some(run) = runs.iter_mut().find(|run| run.info.run_id == run_id) {
            run.info.finished_at = Some(now_ms());
            run.info.exit_code = status.ok().and_then(|status| status.code());
            run.info.state = "exited".to_string();
            run.info.log_tail = read_log_tail(&run.info.log_path);
        }
    });
    Ok(info)
}

// ---------- Pandora one-click install ----------

#[derive(Debug, Clone)]
struct PandoraAsset {
    name: String,
    size: u64,
    url: String,
}

#[derive(Debug, Clone)]
struct PandoraRelease {
    version: String,
    asset: PandoraAsset,
}

fn select_pandora_asset(assets: &[PandoraAsset]) -> Option<PandoraAsset> {
    let zip = |name: &str| name.to_ascii_lowercase().ends_with(".zip");
    let narrow = |name: &str| {
        let lower = name.to_ascii_lowercase();
        lower.contains("arm64")
            || lower.contains("win-x86")
            || lower.contains("win-arm")
            || lower.contains("_net")
    };
    if let Some(asset) = assets
        .iter()
        .find(|asset| zip(&asset.name) && !narrow(&asset.name))
    {
        return Some(asset.clone());
    }
    if let Some(asset) = assets.iter().find(|asset| zip(&asset.name)) {
        return Some(asset.clone());
    }
    None
}

fn parse_pandora_release(value: &Value) -> Option<PandoraRelease> {
    let tag = value.get("tag_name")?.as_str()?.trim().to_string();
    if tag.is_empty() {
        return None;
    }
    let assets: Vec<PandoraAsset> = value
        .get("assets")?
        .as_array()?
        .iter()
        .filter_map(|item| {
            Some(PandoraAsset {
                name: item.get("name")?.as_str()?.to_string(),
                size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
                url: item.get("browser_download_url")?.as_str()?.to_string(),
            })
        })
        .collect();
    let asset = select_pandora_asset(&assets)?;
    Some(PandoraRelease {
        version: tag
            .trim_start_matches('v')
            .trim_start_matches('V')
            .to_string(),
        asset,
    })
}

fn fetch_pandora_release() -> AppResult<PandoraRelease> {
    let mut command = Command::new("curl.exe");
    command.args([
        "-sS",
        "-L",
        "--ssl-no-revoke",
        "--connect-timeout",
        "10",
        "--max-time",
        "25",
        "-H",
        "User-Agent: Hua-Skyrim-Launcher",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "X-GitHub-Api-Version: 2022-11-28",
        PANDORA_API_LATEST,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|error| {
            AppError::msg(crate::tr!(
                "无法启动系统组件 curl.exe 获取 Pandora 版本（{}）",
                error
            ))
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("unknown error");
        return Err(AppError::msg(crate::tr!("无法连接 GitHub 获取 Pandora 最新版本：{}", line)));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| AppError::msg(crate::tr!("GitHub 返回了无法解析的 Pandora 版本信息")))?;
    parse_pandora_release(&value)
        .ok_or_else(|| AppError::msg(crate::tr!("GitHub 返回的 Pandora Release 信息不完整")))
}

fn emit_progress(app: &AppHandle, phase: &str, downloaded: u64, total: u64) {
    let _ = app.emit(
        "pandora-install-progress",
        PandoraInstallProgress {
            phase: phase.to_string(),
            downloaded,
            total,
        },
    );
}

fn extract_zip_to(archive: &Path, dest: &Path) -> AppResult<u64> {
    let file = File::open(archive)
        .with_context(|| crate::tr!("无法打开 {}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| crate::tr!("无法读取 ZIP：{}", archive.display()))?;
    let mut total = 0u64;
    for index in 0..zip.len() {
        let mut entry = zip
            .by_index(index)
            .with_context(|| crate::tr!("ZIP 条目损坏（{}）", archive.display()))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry
            .name()
            .with_context(|| crate::tr!("ZIP 文件名无效（{}）", archive.display()))?
            .to_string();
        let mut path = dest.to_path_buf();
        for part in name.replace('\\', "/").split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." || part.contains(':') {
                return Err(AppError::msg(crate::tr!("压缩包包含不安全的路径：{}", name)));
            }
            path.push(part);
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = File::create(&path)
            .with_context(|| crate::tr!("无法写入 {}", path.display()))?;
        total += io::copy(&mut entry, &mut output)
            .with_context(|| crate::tr!("解压 {} 失败", path.display()))?;
    }
    Ok(total)
}

fn find_pandora_exe(root: &Path) -> Option<PathBuf> {
    let mut stack = vec![root.to_path_buf()];
    let mut candidates: Vec<PathBuf> = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for item in entries.flatten() {
            let path = item.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if name.ends_with(".exe") {
                candidates.push(path);
            }
        }
    }
    // The release zip also ships Pandora.Tests.exe and a test host; prefer the
    // actual engine executable (`Pandora Behaviour Engine+.exe`).
    candidates.sort_by_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name.contains("pandora") && name.contains("engine") && !name.contains("test") {
            0
        } else if name.contains("pandora") && !name.contains("test") {
            1
        } else if name.contains("pandora") {
            2
        } else if !name.contains("test") {
            3
        } else {
            4
        }
    });
    candidates.into_iter().next()
}

/// Downloads the latest Pandora Behaviour Engine release from GitHub into the
/// instance's `tools/pandora` folder and registers it as a ready-to-run tool
/// whose output goes to the instance overwrite layer.
pub fn install_pandora(app: &AppHandle, store: &Store, instance_id: &str) -> AppResult<Vec<Tool>> {
    store.ensure_mutable(instance_id)?;
    let _ = store.load_meta(instance_id)?;
    let dir = store.instance_dir(instance_id)?;
    let release = fetch_pandora_release()?;

    let tools_root = dir.join("tools");
    fs::create_dir_all(&tools_root)
        .with_context(|| crate::tr!("无法创建目录 {}", tools_root.display()))?;
    let part = tools_root.join("pandora.zip.part");
    let _ = fs::remove_file(&part);

    emit_progress(app, "downloading", 0, release.asset.size);
    let mut command = Command::new("curl.exe");
    command.args([
        "-L",
        "--fail",
        "--silent",
        "--show-error",
        "--ssl-no-revoke",
        "--retry",
        "2",
        "--retry-delay",
        "1",
        "--connect-timeout",
        "15",
        "--output",
        &part.to_string_lossy(),
        &release.asset.url,
    ]);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|error| AppError::msg(crate::tr!("无法启动下载（{}）", error)))?;
    let mut stderr_pipe = child.stderr.take();
    let mut last_emitted = 0u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let downloaded = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
                if downloaded != last_emitted {
                    last_emitted = downloaded;
                    emit_progress(app, "downloading", downloaded, release.asset.size);
                }
                thread::sleep(Duration::from_millis(120));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = fs::remove_file(&part);
                return Err(AppError::msg(crate::tr!("下载 Pandora 失败：{}", error)));
            }
        }
    };
    let mut stderr_text = String::new();
    if let Some(pipe) = stderr_pipe.as_mut() {
        let _ = pipe.read_to_string(&mut stderr_text);
    }
    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err(AppError::msg(crate::tr!("下载 Pandora 失败：{}", stderr_text.trim())));
    }
    let size = fs::metadata(&part)
        .map(|meta| meta.len())
        .with_context(|| crate::tr!("下载完成但找不到 Pandora 压缩包"))?;
    if size == 0 {
        let _ = fs::remove_file(&part);
        return Err(AppError::msg(crate::tr!("下载的 Pandora 压缩包为空，请稍后重试")));
    }
    if release.asset.size > 0 && size != release.asset.size {
        let _ = fs::remove_file(&part);
        return Err(AppError::msg(crate::tr!(
            "下载的 Pandora 压缩包大小不一致（预期 {} 字节，实际 {} 字节），请重试",
            release.asset.size,
            size
        )));
    }

    emit_progress(app, "extracting", size, size);
    let staging = tools_root.join("pandora.new");
    let final_dir = tools_root.join("pandora");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .with_context(|| crate::tr!("无法创建目录 {}", staging.display()))?;
    if let Err(error) = extract_zip_to(&part, &staging) {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&part);
        return Err(error);
    }
    let Some(stripped_exe) = find_pandora_exe(&staging) else {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&part);
        return Err(AppError::msg(crate::tr!("Pandora 压缩包里没有找到可执行文件")));
    };
    let rel = stripped_exe
        .strip_prefix(&staging)
        .unwrap_or(&stripped_exe)
        .to_path_buf();

    if final_dir.exists() {
        fs::remove_dir_all(&final_dir).with_context(|| {
            crate::tr!("无法替换旧的 Pandora 目录 {}", final_dir.display())
        })?;
    }
    fs::rename(&staging, &final_dir).with_context(|| {
        crate::tr!("无法保存 Pandora 到 {}", final_dir.display())
    })?;
    let _ = fs::remove_file(&part);

    let exe = final_dir.join(&rel);
    let cwd = exe
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| final_dir.clone());
    let entry = Tool {
        id: PANDORA_TOOL_ID.to_string(),
        name: "Pandora Behaviour Engine".to_string(),
        exe: usvfs_path(&exe),
        args: vec![
            "-o".to_string(),
            "{overwrite}".to_string(),
            "--tesv".to_string(),
            "{base}".to_string(),
        ],
        cwd: usvfs_path(&cwd),
        created_at: now_ms(),
        origin: "pandora".to_string(),
        version: release.version.clone(),
    };
    let mut tools = read_tools(&dir)?;
    if let Some(index) = tools.iter().position(|item| item.id == PANDORA_TOOL_ID) {
        tools[index] = entry;
    } else {
        tools.push(entry);
    }
    write_tools(&dir, &tools)?;
    emit_progress(app, "done", size, size);
    Ok(tools)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn tool_store_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let tools = vec![Tool {
            id: "t_1".to_string(),
            name: "测试工具".to_string(),
            exe: "C:\\tools\\x.exe".to_string(),
            args: vec!["-a".to_string()],
            cwd: String::new(),
            created_at: 1,
            origin: String::new(),
            version: String::new(),
        }];
        write_tools(dir.path(), &tools).unwrap();
        let loaded = read_tools(dir.path()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "测试工具");
        assert_eq!(loaded[0].args, vec!["-a".to_string()]);
    }

    #[test]
    fn expands_argument_placeholders() {
        let instance = Path::new("D:\\data\\instances\\i_1");
        let base = Path::new("D:\\game\\Skyrim");
        assert_eq!(
            expand_arg("-o", instance, base),
            "-o".to_string()
        );
        assert_eq!(
            expand_arg("{overwrite}", instance, base),
            "D:\\data\\instances\\i_1\\overwrite\\data".to_string()
        );
        assert_eq!(
            expand_arg("{base}\\Data", instance, base),
            "D:\\game\\Skyrim\\Data".to_string()
        );
        assert_eq!(
            expand_arg("{instance}", instance, base),
            "D:\\data\\instances\\i_1".to_string()
        );
    }

    #[test]
    fn prefers_self_contained_windows_pandora_asset() {
        let assets = vec![
            PandoraAsset {
                name: "Pandora_Behaviour_Engine_v5_arm64.zip".to_string(),
                size: 1,
                url: "a".to_string(),
            },
            PandoraAsset {
                name: "Pandora_Behaviour_Engine_v5_win-x64_net.zip".to_string(),
                size: 2,
                url: "b".to_string(),
            },
            PandoraAsset {
                name: "Pandora_Behaviour_Engine_v5.zip".to_string(),
                size: 3,
                url: "c".to_string(),
            },
        ];
        let selected = select_pandora_asset(&assets).unwrap();
        assert_eq!(selected.name, "Pandora_Behaviour_Engine_v5.zip");
        assert!(select_pandora_asset(&[]).is_none());
    }

    #[test]
    fn parses_pandora_release_json() {
        let value: Value = serde_json::from_str(
            r#"{"tag_name":"v5.0.0-beta","assets":[
                {"name":"Pandora_Behaviour_Engine_v5.0.0-beta.zip","size":217958168,"browser_download_url":"https://example.com/p.zip"}]}"#,
        )
        .unwrap();
        let release = parse_pandora_release(&value).unwrap();
        assert_eq!(release.version, "5.0.0-beta");
        assert_eq!(release.asset.size, 217958168);
        assert_eq!(release.asset.url, "https://example.com/p.zip");
    }

    #[test]
    fn extracts_pandora_zip_and_finds_exe() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("pandora.zip");
        let file = File::create(&archive).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("Pandora Behaviour Engine/Pandora Behaviour Engine.exe", options).unwrap();
        writer.write_all(b"exe").unwrap();
        writer.start_file("Pandora.Tests.exe", options).unwrap();
        writer.write_all(b"test").unwrap();
        writer.start_file("Pandora Behaviour Engine/data/readme.txt", options).unwrap();
        writer.write_all(b"hi").unwrap();
        writer.finish().unwrap();

        let dest = dir.path().join("out");
        fs::create_dir_all(&dest).unwrap();
        let total = extract_zip_to(&archive, &dest).unwrap();
        assert_eq!(total, 9);
        let exe = find_pandora_exe(&dest).unwrap();
        assert_eq!(exe.file_name().unwrap(), "Pandora Behaviour Engine.exe");
    }
}
