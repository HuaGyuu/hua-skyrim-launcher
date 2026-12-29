use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};
use crate::http;
use crate::model::{InstallModMeta, ModInstallProgress};
use crate::nexus::{self, DownloadLinkResult, NexusFileVersion};
use crate::store::Store;
use crate::util::{new_id, now_ms};

pub const NXM_PORT: u16 = 47632;
const AUTH_TIMEOUT: Duration = Duration::from_secs(600);
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn default_download_dir() -> String {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default()
}

static TASKS: LazyLock<Mutex<HashMap<String, NexusDownloadTask>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static INITIAL_NXM: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));
/// Port the listener in this process actually bound. A previous launcher
/// version may still hold the preferred port; in that case a random port is
/// chosen and handed to the nxm command line (see `register_nxm`).
static NXM_ACTIVE_PORT: AtomicU16 = AtomicU16::new(0);

pub fn nxm_active_port() -> u16 {
    NXM_ACTIVE_PORT.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusDownloadItem {
    pub id: String,
    pub role: String,
    pub file: NexusFileVersion,
    pub install_enabled: bool,
    pub state: String,
    pub message: String,
    pub archive_path: Option<String>,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub installed_mod_id: Option<String>,
    pub installed_mod_name: Option<String>,
    pub browser_url: String,
    #[serde(skip)]
    pub auth_key: Option<String>,
    #[serde(skip)]
    pub auth_expires: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusDownloadTask {
    pub id: String,
    pub instance_id: Option<String>,
    pub instance_name: Option<String>,
    pub download_dir: String,
    pub auto_enable: bool,
    pub state: String,
    pub items: Vec<NexusDownloadItem>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(skip)]
    pub cancel_requested: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusTaskItemInput {
    pub role: String,
    pub file: NexusFileVersion,
    pub install_enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusTaskRequest {
    pub instance_id: Option<String>,
    pub download_dir: String,
    pub auto_enable: bool,
    pub items: Vec<NexusTaskItemInput>,
}

#[derive(Debug, Clone)]
pub struct NxmLink {
    pub game: String,
    pub mod_id: String,
    pub file_id: String,
    pub key: String,
    pub expires: String,
}

fn emit_task(app: &AppHandle, task: &NexusDownloadTask) {
    let _ = app.emit("nexus-task-updated", task);
}

fn with_task<F: FnOnce(&mut NexusDownloadTask)>(
    app: Option<&AppHandle>,
    task_id: &str,
    action: F,
) -> Option<NexusDownloadTask> {
    let snapshot = {
        let mut map = TASKS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let task = map.get_mut(task_id)?;
        action(task);
        task.updated_at = now_ms();
        task.clone()
    };
    if let Some(app) = app {
        emit_task(app, &snapshot);
    }
    Some(snapshot)
}

fn is_cancelled(task_id: &str) -> bool {
    TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(task_id)
        .map(|task| task.cancel_requested)
        .unwrap_or(true)
}

fn sanitize_filename(input: &str) -> String {
    let mut cleaned: String = input
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.chars().count() > 120 {
        cleaned = cleaned.chars().take(120).collect();
    }
    if cleaned.is_empty() {
        "nexus-download.zip".to_string()
    } else {
        cleaned
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn archive_extension(candidate: &str) -> Option<&'static str> {
    let lower = candidate.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        Some(".zip")
    } else if lower.ends_with(".7z") {
        Some(".7z")
    } else if lower.ends_with(".rar") {
        Some(".rar")
    } else {
        None
    }
}

fn download_filename(file: &NexusFileVersion, link: &nexus::NexusDownloadLink) -> String {
    let url_name = link
        .url
        .split('?')
        .next()
        .unwrap_or(&link.url)
        .rsplit('/')
        .next()
        .map(percent_decode)
        .unwrap_or_default();
    let candidates = [
        link.name.as_str(),
        link.short_name.as_str(),
        url_name.as_str(),
        file.file_name.as_str(),
        file.version_name.as_str(),
        file.mod_name.as_str(),
    ];
    let mut extension = ".zip";
    for candidate in candidates {
        if let Some(found) = archive_extension(candidate) {
            extension = found;
            let base = candidate
                .trim_end_matches(found)
                .trim_end_matches(&found.to_ascii_uppercase())
                .trim();
            if !base.is_empty() {
                return sanitize_filename(&format!("{base}{found}"));
            }
        }
    }
    let base = if !file.version_name.trim().is_empty() {
        file.version_name.trim()
    } else if !file.file_name.trim().is_empty() {
        file.file_name.trim()
    } else {
        file.mod_name.trim()
    };
    sanitize_filename(&format!("{base}{extension}"))
}

fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    let path = dir.join(filename);
    if !path.exists() {
        return path;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("download");
    let extension = Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .unwrap_or_default();
    for index in 2..1000 {
        let candidate = dir.join(format!("{stem} ({index}){extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    path
}

fn emit_progress(app: &AppHandle, task_id: &str, item_id: &str, downloaded: u64, total: u64) {
    let snapshot = with_task(Some(app), task_id, |task| {
        if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
            item.downloaded_bytes = downloaded;
            if total > 0 {
                item.total_bytes = total;
            }
        }
    });
    let _ = snapshot;
}

fn item_dest_dir(task: &NexusDownloadTask) -> PathBuf {
    PathBuf::from(&task.download_dir)
}

fn task_has_failed(task: &NexusDownloadTask) -> bool {
    task.items.iter().any(|item| item.state == "failed")
}

fn update_item<F: FnOnce(&mut NexusDownloadItem)>(
    app: &AppHandle,
    task_id: &str,
    item_id: &str,
    action: F,
) {
    let _ = with_task(Some(app), task_id, |task| {
        if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
            action(item);
        }
    });
}

pub fn start_download(app: AppHandle, root: PathBuf, request: NexusTaskRequest) -> AppResult<NexusDownloadTask> {
    if request.items.is_empty() {
        return Err(AppError::msg(crate::tr!("没有要下载的文件")));
    }
    if nexus::nexus_key(&root).is_none() {
        return Err(AppError::msg(crate::tr!(
            "请先在「Mod 浏览 → 设置」中填写 Nexus API Key"
        )));
    }
    let store = Store::new(root.clone());
    let instance_name = if let Some(instance_id) = request.instance_id.as_deref() {
        let meta = store.load_meta(instance_id)?;
        Some(meta.name)
    } else {
        None
    };
    let task_id = new_id("nt");
    let download_dir = if request.instance_id.is_some() {
        let dir = root.join("downloads-tmp").join(&task_id);
        fs::create_dir_all(&dir)?;
        dir.to_string_lossy().to_string()
    } else {
        let raw = request.download_dir.trim().to_string();
        let raw = if raw.is_empty() {
            store
                .mod_browser_config()
                .ok()
                .and_then(|config| config.download_dir)
                .filter(|dir| !dir.trim().is_empty())
                .unwrap_or_else(default_download_dir)
        } else {
            raw
        };
        if raw.is_empty() {
            return Err(AppError::msg(crate::tr!(
                "请先在「Mod 浏览 → 设置」中选择无实例时的下载位置"
            )));
        }
        let dir = PathBuf::from(&raw);
        fs::create_dir_all(&dir)?;
        dir.to_string_lossy().to_string()
    };
    let now = now_ms();
    let items: Vec<NexusDownloadItem> = request
        .items
        .into_iter()
        .map(|input| NexusDownloadItem {
            id: new_id("ni"),
            role: input.role,
            browser_url: input.file.browser_url(),
            total_bytes: input.file.size_bytes,
            file: input.file,
            install_enabled: input.install_enabled,
            state: "pending".to_string(),
            message: String::new(),
            archive_path: None,
            downloaded_bytes: 0,
            installed_mod_id: None,
            installed_mod_name: None,
            auth_key: None,
            auth_expires: None,
        })
        .collect();
    let task = NexusDownloadTask {
        id: task_id.clone(),
        instance_id: request.instance_id,
        instance_name,
        download_dir,
        auto_enable: request.auto_enable,
        state: "running".to_string(),
        items,
        error: None,
        created_at: now,
        updated_at: now,
        cancel_requested: false,
    };
    TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(task_id.clone(), task.clone());
    emit_task(&app, &task);
    let worker_app = app.clone();
    let worker_task = task_id.clone();
    std::thread::spawn(move || run_task(worker_app, root, worker_task, false));
    Ok(task)
}

pub fn list_tasks() -> Vec<NexusDownloadTask> {
    let mut tasks: Vec<NexusDownloadTask> = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .values()
        .cloned()
        .collect();
    tasks.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    tasks
}

pub fn cancel_task(app: &AppHandle, task_id: &str) -> AppResult<()> {
    let updated = with_task(Some(app), task_id, |task| {
        task.cancel_requested = true;
        if task.state != "done" {
            task.state = "cancelled".to_string();
        }
        for item in &mut task.items {
            if matches!(
                item.state.as_str(),
                "pending" | "waiting_auth" | "downloading" | "downloaded" | "installing" | "needs_choice"
            ) {
                item.state = "cancelled".to_string();
                item.message = crate::tr!("已取消");
                item.auth_key = None;
                item.auth_expires = None;
            }
        }
    });
    updated
        .map(|_| ())
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这个下载任务")))
}

/// Removes a task from the queue. Removing an active task also stops its
/// worker (a missing task counts as cancelled) and clears its temp folder.
pub fn remove_task(app: &AppHandle, task_id: &str) -> AppResult<()> {
    let removed = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(task_id);
    let Some(task) = removed else {
        return Err(AppError::msg(crate::tr!("找不到这个下载任务")));
    };
    if task.instance_id.is_some() {
        let _ = fs::remove_dir_all(Path::new(&task.download_dir));
    }
    let _ = app.emit("nexus-task-removed", task_id.to_string());
    Ok(())
}

fn run_task(app: AppHandle, root: PathBuf, task_id: String, install_only: bool) {
    let store = Store::new(root.clone());
    if !install_only {
        let item_ids: Vec<String> = TASKS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&task_id)
            .map(|task| {
                task.items
                    .iter()
                    .filter(|item| item.state == "pending")
                    .map(|item| item.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        for item_id in item_ids {
            if is_cancelled(&task_id) {
                return;
            }
            let Some((file, dest_dir)) = TASKS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&task_id)
                .and_then(|task| {
                    task.items
                        .iter()
                        .find(|item| item.id == item_id)
                        .map(|item| (item.file.clone(), item_dest_dir(task)))
                })
            else {
                continue;
            };
            let mut auth: Option<(String, String)> = None;
            let mut wait_started: Option<Instant> = None;
            let mut downloaded = false;
            loop {
                if is_cancelled(&task_id) {
                    return;
                }
                let link_result = match nexus::get_download_link(
                    &root,
                    &file,
                    auth.as_ref().map(|(key, expires)| (key.as_str(), expires.as_str())),
                ) {
                    Ok(result) => result,
                    Err(error) => {
                        update_item(&app, &task_id, &item_id, |item| {
                            item.state = "failed".to_string();
                            item.message = error.to_string();
                        });
                        break;
                    }
                };
                match link_result {
                    DownloadLinkResult::Links(links) => {
                        let Some(link) = links.into_iter().next() else {
                            update_item(&app, &task_id, &item_id, |item| {
                                item.state = "failed".to_string();
                                item.message = crate::tr!("Nexus 没有返回可用的下载链接");
                            });
                            break;
                        };
                        let filename = download_filename(&file, &link);
                        let dest = unique_path(&dest_dir, &filename);
                        let _ = with_task(Some(&app), &task_id, |task| {
                            task.state = "running".to_string();
                            task.error = None;
                            if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
                                item.state = "downloading".to_string();
                                item.message = crate::tr!("正在下载…");
                                item.archive_path = Some(dest.to_string_lossy().to_string());
                                item.auth_key = None;
                                item.auth_expires = None;
                            }
                        });
                        let progress_app = app.clone();
                        let progress_task = task_id.clone();
                        let progress_item = item_id.clone();
                        let cancel_task_id = task_id.clone();
                        let result = http::download_file(
                            &link.url,
                            &dest,
                            &[],
                            file.size_bytes,
                            &|| is_cancelled(&cancel_task_id),
                            |done, total| {
                                emit_progress(&progress_app, &progress_task, &progress_item, done, total);
                            },
                        );
                        match result {
                            Ok(size) => {
                                update_item(&app, &task_id, &item_id, |item| {
                                    item.state = "downloaded".to_string();
                                    item.message = crate::tr!("下载完成");
                                    item.downloaded_bytes = size;
                                    item.total_bytes = size.max(item.total_bytes);
                                    item.archive_path = Some(dest.to_string_lossy().to_string());
                                });
                                downloaded = true;
                            }
                            Err(error) => {
                                if is_cancelled(&task_id) {
                                    return;
                                }
                                update_item(&app, &task_id, &item_id, |item| {
                                    item.state = "failed".to_string();
                                    item.message = error.to_string();
                                    item.archive_path = None;
                                });
                            }
                        }
                        break;
                    }
                    result @ (DownloadLinkResult::NeedsAuth | DownloadLinkResult::Expired) => {
                        let expired = matches!(result, DownloadLinkResult::Expired);
                        if auth.is_some() && !expired {
                            update_item(&app, &task_id, &item_id, |item| {
                                item.state = "failed".to_string();
                                item.message = crate::tr!("这个文件当前不能通过 Mod 管理器下载");
                            });
                            break;
                        }
                        let now = Instant::now();
                        let started = *wait_started.get_or_insert(now);
                        let _ = with_task(Some(&app), &task_id, |task| {
                            let position = task
                                .items
                                .iter()
                                .position(|entry| entry.id == item_id)
                                .map(|index| index + 1)
                                .unwrap_or(1);
                            let total = task.items.len();
                            task.state = "waiting_auth".to_string();
                            if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
                                item.state = "waiting_auth".to_string();
                                item.message = if expired {
                                    crate::tr!("授权已过期：请重新在网页顶部 Download 区点「Vortex」按钮（不要点 Slow download）")
                                } else {
                                    crate::tr!(
                                        "等待浏览器授权（第 {}/{} 个文件）：请到网页顶部 Download 区点「Vortex」按钮（不要点 Slow download）",
                                        position,
                                        total
                                    )
                                };
                                item.auth_key = None;
                                item.auth_expires = None;
                            }
                        });
                        // Free-account downloads need the browser. Open the
                        // exact file page automatically; the task row still
                        // offers a button to reopen it if the user closes it.
                        let _ = http::open_url(&file.browser_url());
                        let mut received = false;
                        while started.elapsed() < AUTH_TIMEOUT {
                            if is_cancelled(&task_id) {
                                return;
                            }
                            let next_auth = TASKS
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .get(&task_id)
                                .and_then(|task| task.items.iter().find(|item| item.id == item_id))
                                .and_then(|item| {
                                    item.auth_key
                                        .clone()
                                        .zip(item.auth_expires.clone())
                                });
                            if let Some(pair) = next_auth {
                                auth = Some(pair);
                                received = true;
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(180));
                        }
                        if !received {
                            update_item(&app, &task_id, &item_id, |item| {
                                item.state = "failed".to_string();
                                item.message = crate::tr!("等待浏览器授权超时，请重试（注意：不要点 Slow download）");
                            });
                            break;
                        }
                    }
                    DownloadLinkResult::Unauthorized => {
                        let _ = with_task(Some(&app), &task_id, |task| {
                            task.state = "failed".to_string();
                            task.error = Some(crate::tr!(
                                "Nexus API Key 无效，请到「Mod 浏览 → 设置」检查"
                            ));
                        });
                        return;
                    }
                    DownloadLinkResult::Forbidden(message) => {
                        update_item(&app, &task_id, &item_id, |item| {
                            item.state = "failed".to_string();
                            item.message = message;
                        });
                        break;
                    }
                }
            }
            if downloaded {
                continue;
            }
        }
    }
    // Phase 2: install into the selected instance (no-op for download-only tasks).
    let instance_id = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&task_id)
        .and_then(|task| task.instance_id.clone());
    let Some(instance_id) = instance_id else {
        let final_state = TASKS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&task_id)
            .map(|task| {
                if task.cancel_requested {
                    "cancelled".to_string()
                } else if task_has_failed(task) {
                    "failed".to_string()
                } else {
                    "done".to_string()
                }
            })
            .unwrap_or_else(|| "done".to_string());
        let _ = with_task(Some(&app), &task_id, |task| {
            task.state = final_state;
        });
        return;
    };
    loop {
        if is_cancelled(&task_id) {
            return;
        }
        let next = TASKS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&task_id)
            .and_then(|task| {
                task.items
                    .iter()
                    .find(|item| item.state == "downloaded")
                    .map(|item| (item.id.clone(), item.archive_path.clone(), item.file.clone(), item.install_enabled))
            });
        let Some((item_id, archive_path, file, install_enabled)) = next else {
            break;
        };
        let Some(archive_path) = archive_path.map(PathBuf::from) else {
            update_item(&app, &task_id, &item_id, |item| {
                item.state = "failed".to_string();
                item.message = crate::tr!("下载文件路径丢失");
            });
            continue;
        };
        let preview = match crate::archive::scan_archive(&archive_path) {
            Ok(preview) => preview,
            Err(error) => {
                update_item(&app, &task_id, &item_id, |item| {
                    item.state = "failed".to_string();
                    item.message = error.to_string();
                });
                continue;
            }
        };
        let has_fomod_steps = preview
            .fomod
            .as_ref()
            .map(|config| !config.steps.is_empty())
            .unwrap_or(false);
        if has_fomod_steps {
            let _ = with_task(Some(&app), &task_id, |task| {
                task.state = "paused_wizard".to_string();
                if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
                    item.state = "needs_choice".to_string();
                    item.message = crate::tr!("这个压缩包是 FOMOD 安装包，请选择要安装的选项");
                }
            });
            return;
        }
        let _ = with_task(Some(&app), &task_id, |task| {
            task.state = "installing".to_string();
            if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
                item.state = "installing".to_string();
                item.message = crate::tr!("正在导入实例…");
            }
        });
        let meta = install_meta(&file, install_enabled);
        let progress_app = app.clone();
        let progress_path = archive_path.to_string_lossy().to_string();
        let last = std::cell::Cell::new(0i64);
        let progress = move |done: u64, total: u64, done_files: usize, total_files: usize| {
            let now = now_ms();
            if done < total && now.saturating_sub(last.get()) < 120 {
                return;
            }
            last.set(now);
            let _ = progress_app.emit(
                "mod-install-progress",
                ModInstallProgress {
                    archive_path: progress_path.clone(),
                    done_bytes: done,
                    total_bytes: total,
                    done_files,
                    total_files,
                },
            );
        };
        let result = if preview.fomod.is_some() {
            store
                .install_mod_download(&instance_id, &archive_path, &meta, Some(&[]), &[], Some(&progress))
                .or_else(|_| {
                    store.install_mod_download(&instance_id, &archive_path, &meta, None, &[], Some(&progress))
                })
        } else {
            store.install_mod_download(&instance_id, &archive_path, &meta, None, &[], Some(&progress))
        };
        match result {
            Ok((_detail, mod_id)) => {
                let _ = fs::remove_file(&archive_path);
                update_item(&app, &task_id, &item_id, |item| {
                    item.state = "installed".to_string();
                    item.message = if item.install_enabled {
                        crate::tr!("已导入并启用")
                    } else {
                        crate::tr!("已导入（未启用）")
                    };
                    item.installed_mod_id = Some(mod_id.clone());
                    item.installed_mod_name = Some(item.file.mod_name.clone());
                    item.archive_path = None;
                });
                let _ = app.emit("nexus-instance-updated", instance_id.clone());
            }
            Err(error) => {
                update_item(&app, &task_id, &item_id, |item| {
                    item.state = "failed".to_string();
                    item.message = error.to_string();
                });
            }
        }
    }
    let final_state = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&task_id)
        .map(|task| {
            if task.cancel_requested {
                "cancelled".to_string()
            } else if task_has_failed(task) {
                "failed".to_string()
            } else {
                "done".to_string()
            }
        })
        .unwrap_or_else(|| "done".to_string());
    let _ = with_task(Some(&app), &task_id, |task| {
        task.state = final_state;
    });
    // Remove the temp folder when everything was installed successfully.
    let cleanup = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&task_id)
        .filter(|task| task.state == "done" && task.instance_id.is_some())
        .map(|task| task.download_dir.clone());
    if let Some(dir) = cleanup {
        let _ = fs::remove_dir_all(dir);
    }
}

fn install_meta(file: &NexusFileVersion, enabled: bool) -> InstallModMeta {
    let display_name = if file.mod_name.trim().is_empty() {
        file.version_name.clone()
    } else if file.version.trim().is_empty() {
        file.mod_name.clone()
    } else {
        format!("{} {}", file.mod_name.trim(), file.version.trim())
    };
    InstallModMeta {
        name: Some(display_name),
        enabled,
        nexus_mod_id: Some(file.mod_id.clone()),
        nexus_mod_name: Some(file.mod_name.clone()),
        nexus_file_version_id: Some(file.version_uid.clone()),
        nexus_version: Some(if file.version.trim().is_empty() {
            file.version_name.clone()
        } else {
            file.version.clone()
        }),
        nexus_url: Some(file.mod_url.clone()),
    }
}

/// Installs a paused FOMOD item with the user's selection, then resumes the
/// task's remaining installs on a fresh worker thread.
pub fn install_fomod_item(
    app: AppHandle,
    root: PathBuf,
    task_id: &str,
    item_id: &str,
    selected: Vec<String>,
) -> AppResult<NexusDownloadTask> {
    let Some((instance_id, archive_path, file, install_enabled)) = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(task_id)
        .and_then(|task| {
            task.items
                .iter()
                .find(|item| item.id == item_id && item.state == "needs_choice")
                .and_then(|item| {
                    Some((
                        task.instance_id.clone()?,
                        PathBuf::from(item.archive_path.clone()?),
                        item.file.clone(),
                        item.install_enabled,
                    ))
                })
        })
    else {
        return Err(AppError::msg(crate::tr!("这个安装项不需要选择 FOMOD 选项")));
    };
    let store = Store::new(root.clone());
    let meta = install_meta(&file, install_enabled);
    let (detail, mod_id) = store.install_mod_download(
        &instance_id,
        &archive_path,
        &meta,
        Some(&selected),
        &[],
        None,
    )?;
    let _ = fs::remove_file(&archive_path);
    let _ = detail;
    let _ = with_task(Some(&app), task_id, |task| {
        task.state = "running".to_string();
        if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
            item.state = "installed".to_string();
            item.message = if item.install_enabled {
                crate::tr!("已导入并启用")
            } else {
                crate::tr!("已导入（未启用）")
            };
            item.installed_mod_id = Some(mod_id);
            item.installed_mod_name = Some(item.file.mod_name.clone());
            item.archive_path = None;
        }
    });
    let _ = app.emit("nexus-instance-updated", instance_id.clone());
    let resume_app = app.clone();
    let resume_task = task_id.to_string();
    std::thread::spawn(move || run_task(resume_app, root, resume_task, true));
    TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(task_id)
        .cloned()
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这个下载任务")))
}

pub fn parse_nxm(url: &str) -> AppResult<NxmLink> {
    let rest = url
        .strip_prefix("nxm://")
        .ok_or_else(|| AppError::msg(crate::tr!("不是有效的 nxm 链接")))?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    if parts.len() < 5 || parts[1] != "mods" || parts[3] != "files" {
        return Err(AppError::msg(crate::tr!("无法识别这个 nxm 链接")));
    }
    let mut key = String::new();
    let mut expires = String::new();
    for pair in query.split('&') {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        let value = percent_decode(value);
        match name {
            "key" => key = value,
            "expires" => expires = value,
            _ => {}
        }
    }
    if key.is_empty() || expires.is_empty() {
        return Err(AppError::msg(crate::tr!("nxm 链接缺少下载授权信息")));
    }
    Ok(NxmLink {
        game: parts[0].to_string(),
        mod_id: parts[2].to_string(),
        file_id: parts[4].to_string(),
        key,
        expires,
    })
}

/// Called by the localhost listener when the browser hands an nxm:// link to
/// the running launcher. Attaches the free-user key to the waiting task item.
pub fn handle_nxm(app: &AppHandle, url: &str) -> AppResult<()> {
    let link = parse_nxm(url)?;
    if link.game != nexus::GAME_DOMAIN {
        return Err(AppError::msg(crate::tr!("这个 nxm 链接不是《天际特别版》的")));
    }
    let mut matched: Option<(String, String)> = None;
    {
        let mut map = TASKS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for task in map.values_mut() {
            if task.cancel_requested {
                continue;
            }
            for item in &mut task.items {
                if item.state != "waiting_auth" {
                    continue;
                }
                if item.file.mod_id != link.mod_id {
                    continue;
                }
                if item.file.nxm_ids().contains(&link.file_id.as_str()) {
                    item.auth_key = Some(link.key.clone());
                    item.auth_expires = Some(link.expires.clone());
                    matched = Some((task.id.clone(), item.id.clone()));
                    break;
                }
            }
            if matched.is_some() {
                break;
            }
        }
    }
    let Some((task_id, item_id)) = matched else {
        let _ = app.emit(
            "nexus-nxm-unmatched",
            serde_json::json!({"modId": link.mod_id, "fileId": link.file_id}),
        );
        return Err(AppError::msg(crate::tr!(
            "收到 nxm 链接，但当前没有等待授权的对应文件"
        )));
    };
    let snapshot = with_task(Some(app), &task_id, |task| {
        if let Some(item) = task.items.iter_mut().find(|item| item.id == item_id) {
            item.message = crate::tr!("已收到浏览器授权，正在获取下载链接…");
        }
    });
    if let Some(snapshot) = snapshot {
        emit_task(app, &snapshot);
    }
    Ok(())
}

/// Forwards an nxm URL to the already running launcher. Returns true when a
/// listener accepted it.
pub fn forward_nxm(port: u16, url: &str) -> bool {
    use std::net::SocketAddr;
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    stream.write_all(url.as_bytes()).is_ok() && stream.write_all(b"\n").is_ok()
}

/// Stores nxm URLs passed on the command line at startup (used by setup()).
pub fn push_initial_nxm(url: &str) {
    INITIAL_NXM
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(url.to_string());
}

pub fn take_initial_nxm() -> Vec<String> {
    std::mem::take(&mut *INITIAL_NXM.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

pub fn start_nxm_listener(app: AppHandle) {
    std::thread::spawn(move || {
        let preferred = format!("127.0.0.1:{NXM_PORT}");
        // A launcher of an older version (or another copy) may still be
        // listening on the default port. Fall back to an ephemeral port; the
        // registry command line carries `--nxm-port` so browser hand-offs
        // still reach this process.
        let listener = match TcpListener::bind(&preferred) {
            Ok(listener) => listener,
            Err(_) => match TcpListener::bind("127.0.0.1:0") {
                Ok(listener) => listener,
                Err(_) => return,
            },
        };
        let port = listener
            .local_addr()
            .map(|addr| addr.port())
            .unwrap_or(NXM_PORT);
        NXM_ACTIVE_PORT.store(port, Ordering::SeqCst);
        ensure_nxm_registration(port);
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            std::thread::spawn(move || {
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_ok() {
                    let url = line.trim();
                    if url.starts_with("nxm://") {
                        let _ = handle_nxm(&app, url);
                    }
                }
            });
        }
    });
}

fn reg_command(args: &[&str]) -> AppResult<std::process::Output> {
    let mut command = Command::new("reg.exe");
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .output()
        .map_err(|error| AppError::msg(crate::tr!("无法调用注册表工具：{}", error)))
}

pub fn nxm_registered() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe = exe.to_string_lossy().to_ascii_lowercase();
    let Ok(output) = reg_command(&[
        "query",
        r"HKCU\Software\Classes\nxm\shell\open\command",
        "/ve",
    ]) else {
        return false;
    };
    let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    output.status.success() && text.contains(&exe) && text.contains("%1")
}

pub fn register_nxm() -> AppResult<()> {
    let exe = std::env::current_exe()
        .map_err(|error| AppError::msg(crate::tr!("无法确定启动器路径：{}", error)))?;
    let exe = exe.to_string_lossy().to_string();
    let port = nxm_active_port();
    let command_value = if port == 0 {
        format!("\"{exe}\" \"%1\"")
    } else {
        format!("\"{exe}\" --nxm-port {port} \"%1\"")
    };
    let outputs = [
        reg_command(&[
            "add",
            r"HKCU\Software\Classes\nxm",
            "/ve",
            "/d",
            "URL:NXM Protocol",
            "/f",
        ])?,
        reg_command(&[
            "add",
            r"HKCU\Software\Classes\nxm",
            "/v",
            "URL Protocol",
            "/d",
            "",
            "/f",
        ])?,
        reg_command(&[
            "add",
            r"HKCU\Software\Classes\nxm\shell\open\command",
            "/ve",
            "/d",
            &command_value,
            "/f",
        ])?,
    ];
    if let Some(failed) = outputs.iter().find(|output| !output.status.success()) {
        return Err(AppError::msg(crate::tr!(
            "注册 nxm 协议失败：{}",
            String::from_utf8_lossy(&failed.stderr).trim()
        )));
    }
    Ok(())
}

fn nxm_command_text() -> Option<String> {
    let output = reg_command(&[
        "query",
        r"HKCU\Software\Classes\nxm\shell\open\command",
        "/ve",
    ])
    .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_ascii_lowercase())
}

/// Upgrade migration: if the nxm protocol was registered by this launcher (a
/// previous version or a copy at another path), repoint it at the running
/// executable and its actual port. Never touch another manager's registration
/// (e.g. Vortex).
fn ensure_nxm_registration(port: u16) {
    let Some(text) = nxm_command_text() else {
        return;
    };
    if !text.contains("hua-skyrim-launcher") {
        return;
    }
    let exe = std::env::current_exe()
        .map(|path| path.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if text.contains(&exe) && text.contains(&format!("--nxm-port {port}")) {
        return;
    }
    let _ = register_nxm();
}

pub fn open_task_page(app: &AppHandle, task_id: &str, item_id: &str) -> AppResult<()> {
    let url = TASKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(task_id)
        .and_then(|task| task.items.iter().find(|item| item.id == item_id))
        .map(|item| item.browser_url.clone())
        .ok_or_else(|| AppError::msg(crate::tr!("找不到这个下载项")))?;
    let _ = app;
    http::open_url(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nxm_links_and_requires_key() {
        let link = parse_nxm(
            "nxm://skyrimspecialedition/mods/12604/files/851754?key=abc%2B123&expires=1790000000&user_id=1",
        )
        .unwrap();
        assert_eq!(link.game, "skyrimspecialedition");
        assert_eq!(link.mod_id, "12604");
        assert_eq!(link.file_id, "851754");
        assert_eq!(link.key, "abc+123");
        assert_eq!(link.expires, "1790000000");
        assert!(parse_nxm("nxm://skyrimspecialedition/mods/12604/files/851754").is_err());
        assert!(parse_nxm("https://example.com").is_err());
    }

    #[test]
    fn sanitizes_download_names() {
        assert_eq!(sanitize_filename("a/b:c*d?.zip"), "a_b_c_d_.zip");
        let file = NexusFileVersion {
            mod_name: "SkyUI".into(),
            version_name: "SkyUI".into(),
            file_name: "SkyUI".into(),
            ..Default::default()
        };
        let link = nexus::NexusDownloadLink {
            name: "SkyUI-6.12.zip".into(),
            short_name: String::new(),
            url: "https://example.com/SkyUI-6.12.zip".into(),
        };
        assert_eq!(download_filename(&file, &link), "SkyUI-6.12.zip");
    }
}
