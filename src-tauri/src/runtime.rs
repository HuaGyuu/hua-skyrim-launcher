use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::model::{GameDialog, GameNotice, RunningGame, RuntimeStatus};
use crate::store::Store;
use crate::util::{now_ms, read_json, write_json, write_text};

const MAX_NOTICES: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionMarker {
    instance_id: String,
    helper_pid: u32,
    started_at: i64,
    log_path: String,
    last_seen_at: i64,
}

struct ActiveSession {
    instance_id: String,
    helper_pid: u32,
    started_at: i64,
    log_path: String,
    dialog: Option<GameDialog>,
}

struct RuntimeState {
    active: HashMap<String, ActiveSession>,
    notices: Vec<GameNotice>,
}

static RUNTIME: LazyLock<Mutex<RuntimeState>> = LazyLock::new(|| {
    Mutex::new(RuntimeState {
        active: HashMap::new(),
        notices: Vec::new(),
    })
});

fn lock() -> std::sync::MutexGuard<'static, RuntimeState> {
    RUNTIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn marker_dir(root: &Path) -> PathBuf {
    root.join("runtime").join("sessions")
}

fn marker_path(root: &Path, instance_id: &str) -> PathBuf {
    marker_dir(root).join(format!("{instance_id}.json"))
}

fn write_marker(root: &Path, session: &ActiveSession) {
    let marker = SessionMarker {
        instance_id: session.instance_id.clone(),
        helper_pid: session.helper_pid,
        started_at: session.started_at,
        log_path: session.log_path.clone(),
        last_seen_at: now_ms(),
    };
    let _ = write_json(&marker_path(root, &session.instance_id), &marker);
}

pub fn has_active_sessions() -> bool {
    !lock().active.is_empty()
}

pub fn is_instance_running(instance_id: &str) -> bool {
    lock().active.contains_key(instance_id)
}

pub fn status() -> RuntimeStatus {
    let now = now_ms();
    let state = lock();
    let mut running: Vec<RunningGame> = state
        .active
        .values()
        .map(|session| RunningGame {
            instance_id: session.instance_id.clone(),
            helper_pid: session.helper_pid,
            started_at: session.started_at,
            elapsed_ms: (now - session.started_at).max(0) as u64,
            dialog: session.dialog.clone(),
        })
        .collect();
    running.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    let mut notices = state.notices.clone();
    notices.sort_by(|a, b| b.detected_at.cmp(&a.detected_at));
    notices.truncate(MAX_NOTICES);
    RuntimeStatus { running, notices }
}

/// Registers a freshly launched game session and starts watching it.
pub fn register_session(
    instance_id: &str,
    helper_pid: u32,
    log_path: &Path,
    root: &Path,
    started_at: i64,
) -> AppResult<()> {
    {
        let mut state = lock();
        if state.active.contains_key(instance_id) {
            return Err(AppError::msg(crate::tr!("这个实例的游戏已经在运行中")));
        }
        let session = ActiveSession {
            instance_id: instance_id.to_string(),
            helper_pid,
            started_at,
            log_path: log_path.to_string_lossy().to_string(),
            dialog: None,
        };
        write_marker(root, &session);
        state.active.insert(instance_id.to_string(), session);
    }
    spawn_monitor(
        root.to_path_buf(),
        instance_id.to_string(),
        helper_pid,
        log_path.to_path_buf(),
        started_at,
    );
    Ok(())
}

fn spawn_monitor(
    root: PathBuf,
    instance_id: String,
    helper_pid: u32,
    log_path: PathBuf,
    started_at: i64,
) {
    thread::spawn(move || {
        let marker = marker_path(&root, &instance_id);
        let mut last_marker_write = now_ms();
        let mut last_periodic_backup = now_ms();
        let mut ticks: u32 = 0;
        // The USVFS helper outlives the game while other injected processes
        // (for example NVIDIA's nvngx_update.exe) are still alive. Once the
        // real SkyrimSE.exe has been seen, its exit means the session is over
        // even if the helper is still waiting for those leftovers.
        let mut saw_game = false;
        loop {
            if !process_alive(helper_pid) {
                break;
            }
            ticks = ticks.wrapping_add(1);
            if ticks % 3 == 0 {
                if game_process_alive(helper_pid, &log_path) {
                    saw_game = true;
                } else if saw_game {
                    break;
                }
            }
            // Periodic save backup while the game is running.
            if ticks % 20 == 0 {
                let now = now_ms();
                let store = Store::new(root.clone());
                if let Ok(meta) = store.load_meta(&instance_id) {
                    let policy = &meta.save_backup;
                    let interval = (policy.interval_minutes.clamp(5, 720) as i64) * 60_000;
                    if policy.auto_enabled
                        && policy.during_game
                        && now - last_periodic_backup >= interval
                    {
                        if let Ok(dir) = store.instance_dir(&instance_id) {
                            let keep = policy.keep_auto.clamp(1, 100) as usize;
                            let _ = crate::saves::backup_saves(&dir, "auto", keep);
                        }
                        last_periodic_backup = now;
                    }
                }
            }
            let needs_dialog = lock()
                .active
                .get(&instance_id)
                .map(|session| session.dialog.is_none())
                .unwrap_or(false);
            if needs_dialog && ticks % 3 == 0 {
                if let Some((title, message)) = detect_game_dialog(helper_pid, &log_path) {
                    let detected_at = now_ms();
                    let dialog_log =
                        write_game_error_log(&root, &instance_id, &title, &message, &log_path, detected_at);
                    let dialog = GameDialog {
                        title,
                        message,
                        detected_at,
                        log_path: dialog_log,
                    };
                    let mut state = lock();
                    if let Some(session) = state.active.get_mut(&instance_id) {
                        if session.dialog.is_none() {
                            session.dialog = Some(dialog);
                        }
                    }
                    drop(state);
                }
            }
            let now = now_ms();
            if now - last_marker_write >= 3000 {
                let snapshot = lock()
                    .active
                    .get(&instance_id)
                    .map(|session| SessionMarker {
                        instance_id: session.instance_id.clone(),
                        helper_pid: session.helper_pid,
                        started_at: session.started_at,
                        log_path: session.log_path.clone(),
                        last_seen_at: now,
                    });
                if let Some(marker_value) = snapshot {
                    let _ = write_json(&marker, &marker_value);
                }
                last_marker_write = now;
            }
            thread::sleep(Duration::from_millis(350));
        }
        finalize_session(&root, &instance_id, started_at);
        let _ = fs::remove_file(&marker);
    });
}

fn finalize_session(root: &Path, instance_id: &str, started_at: i64) {
    let ended_at = now_ms();
    let duration_ms = (ended_at - started_at).max(0) as u64;
    let dialog = {
        let mut state = lock();
        state.active.remove(instance_id).and_then(|session| session.dialog)
    };
    let store = Store::new(root.to_path_buf());
    if let Ok(mut meta) = store.load_meta(instance_id) {
        meta.play_time_ms = meta.play_time_ms.saturating_add(duration_ms);
        let policy = meta.save_backup.clone();
        let _ = store.save_meta(&meta);
        if let Ok(dir) = store.instance_dir(instance_id) {
            crate::playstats::record_session(&dir, started_at, ended_at);
        }
        // Final save snapshot after the game exits, when enabled.
        if policy.auto_enabled && policy.on_exit {
            if let Ok(dir) = store.instance_dir(instance_id) {
                let keep = policy.keep_auto.clamp(1, 100) as usize;
                let _ = crate::saves::backup_saves(&dir, "auto", keep);
            }
        }
        // Mirror save mode pushes the saves made in this session to the folder
        // Steam Cloud uploads from.
        if meta.effective_save_mode() == "mirror" {
            if let Ok(dir) = store.instance_dir(instance_id) {
                let _ = crate::saves::mirror_with_steam(&dir);
            }
        }
    }
    if let Some(dialog) = dialog {
        let notice = GameNotice {
            id: format!("{instance_id}-{started_at}"),
            instance_id: instance_id.to_string(),
            kind: "dialog".to_string(),
            title: dialog.title,
            message: dialog.message,
            detected_at: dialog.detected_at,
            ended_at,
            duration_ms,
            log_path: dialog.log_path,
        };
        let mut state = lock();
        state.notices.push(notice);
        if state.notices.len() > MAX_NOTICES {
            let overflow = state.notices.len() - MAX_NOTICES;
            state.notices.drain(0..overflow);
        }
    }
    // Keep a per-instance copy of the shared SKSE / Papyrus / crash logs so the
    // error center can show what happened in this instance's session.
    crate::diagnostics::snapshot_game_logs(root, instance_id, ended_at);

    // CrashLogger leaves a crash-*.log for a crash without any dialog capturing
    // it. Surface that report as a notice too, so the user sees what happened
    // and can export the diagnostic report.
    if let Some((crash_path, summary)) = crate::diagnostics::crash_log_since(started_at) {
        let mut message = summary;
        message.push_str("\n\n");
        message.push_str(&crate::tr!("完整崩溃日志：{}", crash_path));
        let notice = GameNotice {
            id: format!("{instance_id}-{started_at}-crash"),
            instance_id: instance_id.to_string(),
            kind: "crash".to_string(),
            title: crate::tr!("游戏崩溃（CrashLogger）"),
            message,
            detected_at: ended_at,
            ended_at,
            duration_ms,
            log_path: Some(crash_path),
        };
        let mut state = lock();
        state.notices.push(notice);
        if state.notices.len() > MAX_NOTICES {
            let overflow = state.notices.len() - MAX_NOTICES;
            state.notices.drain(0..overflow);
        }
    }
}

/// Stops the whole process tree belonging to an instance (game, loader and the
/// USVFS helper). The monitor thread then records the play session.
pub fn stop_game(instance_id: &str) -> AppResult<()> {
    let (helper_pid, log_path) = {
        let state = lock();
        match state.active.get(instance_id) {
            Some(session) => (session.helper_pid, session.log_path.clone()),
            None => {
                return Err(AppError::msg(crate::tr!("这个实例的游戏当前没有运行")));
            }
        }
    };
    let mut roots = vec![helper_pid];
    roots.extend(pid_list_from_log(Path::new(&log_path)));
    let tree = descendant_pids(&roots);
    // Stop the game and loader first, then the helper itself.
    let mut others: Vec<u32> = tree.iter().copied().filter(|pid| *pid != helper_pid).collect();
    others.sort_unstable();
    others.reverse();
    for pid in others {
        terminate_pid(pid);
    }
    terminate_pid(helper_pid);
    // Give the monitor thread a moment to notice the exit and finalize the
    // session, so the UI can immediately switch the button back afterwards.
    for _ in 0..25 {
        if !is_instance_running(instance_id) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// On startup, re-attach to game sessions that are still alive (e.g. the
/// launcher was closed while playing) and finalize sessions that ended while
/// the launcher was not running.
pub fn recover_sessions(root: &Path) {
    let dir = marker_dir(root);
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Ok(marker) = read_json::<SessionMarker>(&path) else {
            let _ = fs::remove_file(&path);
            continue;
        };
        if process_alive(marker.helper_pid) {
            {
                let mut state = lock();
                if state.active.contains_key(&marker.instance_id) {
                    continue;
                }
                state.active.insert(
                    marker.instance_id.clone(),
                    ActiveSession {
                        instance_id: marker.instance_id.clone(),
                        helper_pid: marker.helper_pid,
                        started_at: marker.started_at,
                        log_path: marker.log_path.clone(),
                        dialog: None,
                    },
                );
            }
            spawn_monitor(
                root.to_path_buf(),
                marker.instance_id,
                marker.helper_pid,
                PathBuf::from(marker.log_path),
                marker.started_at,
            );
        } else {
            let ended = marker.last_seen_at.max(marker.started_at);
            let duration_ms = (ended - marker.started_at).max(0) as u64;
            let store = Store::new(root.to_path_buf());
            if let Ok(mut meta) = store.load_meta(&marker.instance_id) {
                meta.play_time_ms = meta.play_time_ms.saturating_add(duration_ms);
                let _ = store.save_meta(&meta);
                if let Ok(dir) = store.instance_dir(&marker.instance_id) {
                    crate::playstats::record_session(&dir, marker.started_at, ended);
                }
            }
            let _ = fs::remove_file(&path);
        }
    }
}

fn pid_list_from_log(log_path: &Path) -> Vec<u32> {
    let Ok(text) = fs::read_to_string(log_path) else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for line in text.lines() {
        if let Some(index) = line.find("spawned loader pid=") {
            let digits: String = line[index + "spawned loader pid=".len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(pid) = digits.parse::<u32>() {
                pids.push(pid);
            }
        }
        if line.contains("VFS processes detected:") || line.contains("VFS processes changed:") {
            if let Some((_, rest)) = line.split_once(':') {
                for part in rest.split(',') {
                    if let Ok(pid) = part.trim().parse::<u32>() {
                        pids.push(pid);
                    }
                }
            }
        }
    }
    pids
}

fn write_game_error_log(
    root: &Path,
    instance_id: &str,
    title: &str,
    message: &str,
    launch_log: &Path,
    detected_at: i64,
) -> Option<String> {
    let dir = root.join("instances").join(instance_id).join("logs");
    fs::create_dir_all(&dir).ok()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let path = dir.join(format!("game-error-{stamp}.log"));
    let detected = chrono::DateTime::from_timestamp_millis(detected_at)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default();
    let content = if crate::i18n::is_english() {
        format!(
            "Hua Skyrim Launcher - in-game error dialog record\r\n\
             Detected at: {detected}\r\n\
             Instance: {instance_id}\r\n\
             Window title: {title}\r\n\
             Error message:\r\n{message}\r\n\r\n\
             Launch log: {}\r\n\
             Note: this usually means a mod / SKSE plugin does not match the game version, or a required file (such as Address Library) is missing.\r\n",
            launch_log.display()
        )
    } else {
        format!(
            "Hua Skyrim Launcher - 游戏内错误弹窗记录\r\n\
             检测时间：{detected}\r\n\
             实例：{instance_id}\r\n\
             窗口标题：{title}\r\n\
             错误信息：\r\n{message}\r\n\r\n\
             启动日志：{}\r\n\
             提示：这通常表示 Mod / SKSE 插件与游戏版本不匹配，或缺少前置文件（例如 Address Library）。\r\n",
            launch_log.display()
        )
    };
    write_text(&path, &content).ok()?;
    Some(path.to_string_lossy().to_string())
}

fn filter_dialog_texts(texts: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for text in texts {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "确定" | "ok" | "好" | "关闭" | "close" | "取消" | "cancel" | "是" | "否" | "yes" | "no"
        ) {
            continue;
        }
        if seen.insert(trimmed.to_string()) {
            result.push(trimmed.to_string());
        }
    }
    result
}

#[cfg(windows)]
#[allow(unsafe_op_in_unsafe_fn)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::Foundation::{
        CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GetClassNameW, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsWindowVisible,
    };

    const SYNCHRONIZE: u32 = 0x0010_0000;

    pub fn process_alive(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        unsafe {
            let handle = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let wait = windows_sys::Win32::System::Threading::WaitForSingleObject(handle, 0);
            CloseHandle(handle);
            wait != WAIT_OBJECT_0
        }
    }

    pub fn terminate_pid(pid: u32) {
        if pid == 0 {
            return;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !handle.is_null() {
                TerminateProcess(handle, 1);
                CloseHandle(handle);
            }
        }
    }

    pub fn descendant_pids(roots: &[u32]) -> HashSet<u32> {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
                return roots.iter().copied().collect();
            }
            let mut entry: PROCESSENTRY32W = zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry) != 0 {
                loop {
                    children
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
        let mut result = HashSet::new();
        let mut stack: Vec<u32> = roots.to_vec();
        while let Some(pid) = stack.pop() {
            if pid == 0 || !result.insert(pid) {
                continue;
            }
            if let Some(list) = children.get(&pid) {
                stack.extend(list.iter().copied());
            }
        }
        result
    }

    /// Whether the actual game process (`SkyrimSE.exe`) of this session is
    /// still alive. The helper stays alive until *every* injected process
    /// exits, so it is not a reliable signal: NVIDIA's `nvngx_update.exe`
    /// helpers can linger for minutes after the game window has closed.
    pub fn game_process_alive(helper_pid: u32, log_path: &Path) -> bool {
        let mut roots = vec![helper_pid];
        roots.extend(pid_list_from_log(log_path));
        let pids = descendant_pids(&roots);
        if pids.is_empty() {
            return false;
        }
        let mut alive = false;
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
                // Cannot enumerate processes; keep trusting the helper.
                return true;
            }
            let mut entry: PROCESSENTRY32W = zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snapshot, &mut entry) != 0 {
                loop {
                    if pids.contains(&entry.th32ProcessID) {
                        let name = String::from_utf16_lossy(&entry.szExeFile);
                        if name.trim_matches('\0').eq_ignore_ascii_case("SkyrimSE.exe") {
                            alive = true;
                            break;
                        }
                    }
                    if Process32NextW(snapshot, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snapshot);
        }
        alive
    }

    unsafe fn window_text(hwnd: HWND) -> String {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; (len + 1) as usize];
        let written = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        if written <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..written as usize])
            .trim()
            .to_string()
    }

    unsafe fn class_name(hwnd: HWND) -> String {
        let mut buffer = [0u16; 64];
        let len = GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..len as usize])
    }

    unsafe extern "system" fn collect_child(hwnd: HWND, lparam: LPARAM) -> i32 {
        let texts = &mut *(lparam as *mut Vec<String>);
        if class_name(hwnd) == "Static" {
            let text = window_text(hwnd);
            if !text.is_empty() {
                texts.push(text);
            }
        }
        1
    }

    struct SearchContext {
        pids: HashSet<u32>,
        found: Option<(String, String)>,
    }

    unsafe extern "system" fn inspect_window(hwnd: HWND, lparam: LPARAM) -> i32 {
        let context = &mut *(lparam as *mut SearchContext);
        if context.found.is_some() {
            return 0;
        }
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || !context.pids.contains(&pid) {
            return 1;
        }
        if class_name(hwnd) != "#32770" {
            return 1;
        }
        let title = window_text(hwnd);
        if title.is_empty() {
            return 1;
        }
        let mut texts: Vec<String> = Vec::new();
        EnumChildWindows(
            hwnd,
            Some(collect_child),
            (&mut texts as *mut Vec<String>) as *mut c_void as LPARAM,
        );
        let texts = filter_dialog_texts(texts);
        if texts.is_empty() {
            return 1;
        }
        context.found = Some((title, texts.join("\n")));
        0
    }

    pub fn detect_game_dialog(helper_pid: u32, log_path: &Path) -> Option<(String, String)> {
        let mut roots = vec![helper_pid];
        roots.extend(pid_list_from_log(log_path));
        let pids = descendant_pids(&roots);
        if pids.is_empty() {
            return None;
        }
        let mut context = SearchContext {
            pids,
            found: None,
        };
        unsafe {
            EnumWindows(
                Some(inspect_window),
                (&mut context as *mut SearchContext) as *mut c_void as LPARAM,
            );
        }
        context.found
    }
}

#[cfg(windows)]
use platform::{descendant_pids, detect_game_dialog, game_process_alive, process_alive, terminate_pid};

#[cfg(not(windows))]
fn process_alive(_pid: u32) -> bool {
    false
}

#[cfg(not(windows))]
fn terminate_pid(_pid: u32) {}

#[cfg(not(windows))]
fn game_process_alive(_helper_pid: u32, _log_path: &Path) -> bool {
    false
}

#[cfg(not(windows))]
fn descendant_pids(roots: &[u32]) -> HashSet<u32> {
    roots.iter().copied().collect()
}

#[cfg(not(windows))]
fn detect_game_dialog(_helper_pid: u32, _log_path: &Path) -> Option<(String, String)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pids_from_helper_log() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("launch.log");
        fs::write(
            &log,
            "map something\nspawned loader pid=4242\nVFS processes detected: 4242,5001\nVFS processes changed: 5001\nall VFS processes finished\n",
        )
        .unwrap();
        let pids = pid_list_from_log(&log);
        assert!(pids.contains(&4242));
        assert!(pids.contains(&5001));
        assert!(!pids.contains(&9999));
    }

    #[test]
    fn filters_dialog_button_texts() {
        let texts = vec![
            "确定".to_string(),
            "REL/IDDB.h(157): failed to open address library file".to_string(),
            "OK".to_string(),
            "REL/IDDB.h(157): failed to open address library file".to_string(),
        ];
        let filtered = filter_dialog_texts(texts);
        assert_eq!(
            filtered,
            vec!["REL/IDDB.h(157): failed to open address library file".to_string()]
        );
    }

    #[test]
    fn records_game_error_log_inside_instance() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let log = write_game_error_log(
            root,
            "m-demo",
            "skee64.dll",
            "failed to open address library file",
            Path::new("launch.log"),
            1_700_000_000_000,
        )
        .unwrap();
        let path = PathBuf::from(log);
        assert!(path.is_file());
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains("skee64.dll"));
        assert!(text.contains("failed to open address library file"));
    }

    #[cfg(windows)]
    #[test]
    fn detects_standard_dialog_window_when_requested() {
        if std::env::var("HSL_TEST_RUNTIME").ok().as_deref() != Some("1") {
            return;
        }
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        fn wide(text: &str) -> Vec<u16> {
            text.encode_utf16().chain(std::iter::once(0)).collect()
        }
        let class = wide("#32770");
        let title = wide("skee64.dll");
        let text = wide("REL/IDDB.h(157): failed to open address library file");
        let static_class = wide("Static");
        unsafe {
            // Placed far off-screen so the test never disrupts the desktop.
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                -4000,
                -4000,
                360,
                160,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                panic!("cannot create #32770 test window: {}", GetLastError());
            }
            let _child = CreateWindowExW(
                0,
                static_class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE,
                12,
                12,
                320,
                40,
                hwnd,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            let found = detect_game_dialog(std::process::id(), Path::new("nonexistent.log"));
            let _ = DestroyWindow(hwnd);
            let (found_title, found_message) =
                found.expect("the #32770 test dialog should be detected");
            assert_eq!(found_title, "skee64.dll");
            assert!(found_message.contains("failed to open address library file"));
        }
    }

    #[cfg(windows)]
    #[test]
    fn game_process_alive_follows_a_skyrim_named_process() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("SkyrimSE.exe");
        let source = Path::new(&std::env::var("SystemRoot").unwrap())
            .join("System32")
            .join("ping.exe");
        fs::copy(&source, &fake).unwrap();
        assert!(!game_process_alive(std::process::id(), Path::new("missing.log")));
        let mut child = std::process::Command::new(&fake)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !game_process_alive(std::process::id(), Path::new("missing.log"))
            && std::time::Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(game_process_alive(std::process::id(), Path::new("missing.log")));
        let _ = child.kill();
        let _ = child.wait();
        assert!(!game_process_alive(std::process::id(), Path::new("missing.log")));
    }

    #[cfg(windows)]
    #[test]
    fn stops_registered_process_tree_when_requested() {
        if std::env::var("HSL_TEST_RUNTIME").ok().as_deref() != Some("1") {
            return;
        }
        use std::process::{Command, Stdio};
        use std::time::Instant;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let instance_id = "i_test";
        let instance_dir = root.join("instances").join(instance_id);
        fs::create_dir_all(&instance_dir).unwrap();
        let meta = crate::model::InstanceMeta {
            id: instance_id.to_string(),
            name: "测试实例".to_string(),
            accent: "frost".to_string(),
            created_at: now_ms(),
            last_played_at: None,
            steam_saves: false,
            save_mode: "new".to_string(),
            mods: Vec::new(),
            plugin_order: Vec::new(),
            disabled_plugins: Vec::new(),
            play_time_ms: 1000,
            save_backup: Default::default(),
            auto_snapshot_keep: None,
        };
        write_json(&instance_dir.join("instance.json"), &meta).unwrap();
        let mut child = Command::new("ping.exe")
            .args(["-n", "120", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        register_session(instance_id, pid, &root.join("launch.log"), &root, now_ms()).unwrap();
        assert!(is_instance_running(instance_id));
        assert_eq!(status().running.len(), 1);
        stop_game(instance_id).unwrap();
        let _ = child.wait();
        assert!(!is_instance_running(instance_id));
        let deadline = Instant::now() + Duration::from_secs(5);
        while process_alive(pid) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        assert!(!process_alive(pid), "the tracked process should be terminated");
        assert!(!marker_path(&root, instance_id).exists());
        // The session duration is finalized into the instance metadata.
        let updated = read_json::<crate::model::InstanceMeta>(&instance_dir.join("instance.json")).unwrap();
        assert!(updated.play_time_ms > 1000, "play time should be accumulated");
    }
}
