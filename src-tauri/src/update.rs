use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{DownloadedUpdate, UpdateInfo, UpdateProgress};
use crate::util::now_ms;

const API_LATEST: &str =
    "https://api.github.com/repos/HuaGyuu/hua-skyrim-launcher/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/HuaGyuu/hua-skyrim-launcher/releases";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct AssetInfo {
    name: String,
    size: u64,
    url: String,
}

#[derive(Debug, Clone)]
struct Release {
    tag: String,
    name: String,
    notes: String,
    published_at: String,
    html_url: String,
    assets: Vec<AssetInfo>,
}

fn curl(args: &[&str]) -> Command {
    let mut command = Command::new("curl.exe");
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn clean_error(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("unknown error");
    line.chars().take(240).collect()
}

fn fetch_latest_json() -> AppResult<Value> {
    let output = curl(&[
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
        API_LATEST,
    ])
    .output()
    .map_err(|error| {
        AppError::msg(crate::i18n::tr(
            format!("无法启动系统组件 curl.exe 检查更新（{error}）"),
            format!("Failed to start the system component curl.exe to check for updates ({error})"),
        ))
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::msg(crate::i18n::tr(
            format!("无法连接 GitHub 检查更新：{}", clean_error(&stderr)),
            format!("Failed to reach GitHub to check for updates: {}", clean_error(&stderr)),
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value: Value = serde_json::from_str(&text).map_err(|_| {
        AppError::msg(crate::i18n::tr(
            "GitHub 返回了无法解析的更新信息",
            "GitHub returned update information that could not be parsed",
        ))
    })?;
    if value.get("tag_name").and_then(Value::as_str).is_none() {
        let message = value
            .get("message")
            .and_then(Value::as_str)
            .map(clean_error)
            .unwrap_or_else(|| {
                crate::i18n::tr(
                    "仓库还没有发布任何 Release",
                    "the repository has not published any release yet",
                )
            });
        return Err(AppError::msg(crate::i18n::tr(
            format!("GitHub 仓库暂无可用 Release：{message}"),
            format!("No usable release is available on GitHub: {message}"),
        )));
    }
    Ok(value)
}

fn parse_release(value: &Value) -> Option<Release> {
    let tag = value.get("tag_name")?.as_str()?.trim().to_string();
    if tag.is_empty() {
        return None;
    }
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let assets = value
        .get("assets")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(AssetInfo {
                        name: item.get("name")?.as_str()?.to_string(),
                        size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
                        url: item.get("browser_download_url")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Release {
        tag,
        name: text("name"),
        notes: text("body"),
        published_at: text("published_at"),
        html_url: text("html_url"),
        assets,
    })
}

/// Accepts tags like `v0.1.4`, `0.1.4`, `v0.1.4-beta.1` and returns the plain
/// version string (without a leading `v`).
pub fn normalize_tag(tag: &str) -> String {
    let trimmed = tag.trim();
    let trimmed = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    trimmed.split_whitespace().next().unwrap_or(trimmed).to_string()
}

fn numeric_parts(version: &str) -> Vec<u64> {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    core.split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().unwrap_or(0)
        })
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let latest = numeric_parts(&normalize_tag(latest));
    let current = numeric_parts(&normalize_tag(current));
    let len = latest.len().max(current.len()).max(3);
    for index in 0..len {
        let a = latest.get(index).copied().unwrap_or(0);
        let b = current.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

fn select_asset(assets: &[AssetInfo]) -> Option<&AssetInfo> {
    assets
        .iter()
        .find(|asset| asset.name.ends_with("_x64-setup.exe"))
        .or_else(|| {
            assets
                .iter()
                .find(|asset| asset.name.to_ascii_lowercase().ends_with(".exe"))
        })
}

pub fn check_update() -> AppResult<UpdateInfo> {
    let value = fetch_latest_json()?;
    let release = parse_release(&value).ok_or_else(|| {
        AppError::msg(crate::i18n::tr(
            "GitHub 返回的 Release 信息不完整",
            "The release information returned by GitHub is incomplete",
        ))
    })?;
    let current = env!("CARGO_PKG_VERSION").to_string();
    let latest = normalize_tag(&release.tag);
    let has_update = is_newer(&latest, &current);
    let asset = select_asset(&release.assets);
    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest,
        has_update,
        release_name: if release.name.trim().is_empty() {
            release.tag.clone()
        } else {
            release.name.clone()
        },
        release_notes: release.notes.clone(),
        published_at: release.published_at.clone(),
        html_url: if release.html_url.trim().is_empty() {
            RELEASES_PAGE.to_string()
        } else {
            release.html_url.clone()
        },
        asset_name: asset.map(|asset| asset.name.clone()),
        asset_size: asset.map(|asset| asset.size),
        download_url: asset.map(|asset| asset.url.clone()),
        checked_at: now_ms(),
    })
}

fn update_temp_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("hua-skyrim-launcher-update")
}

fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "hua-skyrim-launcher-setup.exe".to_string()
    } else {
        trimmed
    }
}

/// Downloads the installer of the latest GitHub release and reports progress
/// through the `update-download-progress` event.
pub fn download_update(app: &AppHandle, version: &str) -> AppResult<DownloadedUpdate> {
    download_update_inner(Some(app), version)
}

fn download_update_inner(app: Option<&AppHandle>, version: &str) -> AppResult<DownloadedUpdate> {
    let value = fetch_latest_json()?;
    let release = parse_release(&value).ok_or_else(|| {
        AppError::msg(crate::i18n::tr(
            "GitHub 返回的 Release 信息不完整",
            "The release information returned by GitHub is incomplete",
        ))
    })?;
    let latest = normalize_tag(&release.tag);
    if !version.trim().is_empty() && normalize_tag(version) != latest {
        return Err(AppError::msg(crate::i18n::tr(
            format!("GitHub 上的最新版本已变为 v{latest}，请重新检查更新后再下载"),
            format!("The latest version on GitHub is now v{latest}; check for updates again before downloading"),
        )));
    }
    let asset = select_asset(&release.assets).ok_or_else(|| {
        AppError::msg(crate::i18n::tr(
            "这个 Release 没有提供 Windows 安装包",
            "This release does not provide a Windows installer",
        ))
    })?;
    let dir = update_temp_dir();
    fs::create_dir_all(&dir).with_context(|| {
        crate::i18n::tr(
            format!("无法创建更新缓存目录 {}", dir.display()),
            format!("Failed to create the update cache directory {}", dir.display()),
        )
    })?;
    let file_name = safe_file_name(&asset.name);
    let final_path = dir.join(&file_name);
    let part_path = dir.join(format!("{file_name}.part"));
    let _ = fs::remove_file(&part_path);

    let total = asset.size;
    let mut last_emitted = 0u64;
    let emit = |downloaded: u64| {
        if let Some(app) = app {
            let _ = app.emit(
                "update-download-progress",
                UpdateProgress { downloaded, total },
            );
        }
    };
    emit(0);

    let mut child = curl(&[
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
        &part_path.to_string_lossy(),
        &asset.url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|error| {
        AppError::msg(crate::i18n::tr(
            format!("无法启动下载（{error}）"),
            format!("Failed to start the download ({error})"),
        ))
    })?;

    let mut stderr_pipe = child.stderr.take();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let downloaded = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                if downloaded != last_emitted {
                    last_emitted = downloaded;
                    emit(downloaded);
                }
                thread::sleep(Duration::from_millis(120));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = fs::remove_file(&part_path);
                return Err(AppError::msg(crate::i18n::tr(
                    format!("下载更新失败：{error}"),
                    format!("Failed to download the update: {error}"),
                )));
            }
        }
    };
    let mut stderr_text = String::new();
    if let Some(pipe) = stderr_pipe.as_mut() {
        let _ = pipe.read_to_string(&mut stderr_text);
    }
    if !status.success() {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::msg(crate::i18n::tr(
            format!("下载更新失败：{}", clean_error(&stderr_text)),
            format!("Failed to download the update: {}", clean_error(&stderr_text)),
        )));
    }
    let size = fs::metadata(&part_path)
        .map(|m| m.len())
        .with_context(|| {
            crate::i18n::tr(
                "下载完成但找不到安装包",
                "The download finished but the installer could not be found",
            )
        })?;
    if size == 0 {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::msg(crate::i18n::tr(
            "下载的更新包为空，请稍后重试",
            "The downloaded update package is empty; try again later",
        )));
    }
    if total > 0 && size != total {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::msg(crate::i18n::tr(
            format!("下载的更新包大小不一致（预期 {total} 字节，实际 {size} 字节），请重试"),
            format!("The downloaded update package size does not match (expected {total} bytes, got {size} bytes); try again"),
        )));
    }
    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path)
        .with_context(|| {
            crate::i18n::tr(
                format!("无法保存更新包 {}", final_path.display()),
                format!("Failed to save the update package {}", final_path.display()),
            )
        })?;
    emit(total.max(size));
    Ok(DownloadedUpdate {
        path: final_path.to_string_lossy().to_string(),
        file_name,
        size_bytes: size,
    })
}

/// Starts the downloaded NSIS installer in update mode and closes the
/// launcher so the installer can replace its files.
pub fn install_update(app: &AppHandle, path: &str) -> AppResult<()> {
    let dir = fs::canonicalize(update_temp_dir()).map_err(|_| {
        AppError::msg(crate::i18n::tr(
            "还没有下载更新，请先下载",
            "No update has been downloaded yet; download it first",
        ))
    })?;
    let file = fs::canonicalize(Path::new(path)).map_err(|_| {
        AppError::msg(crate::i18n::tr(
            "找不到已下载的更新包，请重新下载",
            "The downloaded update package could not be found; download it again",
        ))
    })?;
    if !file.starts_with(&dir) {
        return Err(AppError::msg(crate::i18n::tr(
            "只能安装通过本应用下载的更新包",
            "Only update packages downloaded through this application can be installed",
        )));
    }
    let is_exe = file
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("exe"))
        .unwrap_or(false);
    if !is_exe || !file.is_file() {
        return Err(AppError::msg(crate::i18n::tr(
            "更新包格式不正确，请重新下载",
            "The update package format is invalid; download it again",
        )));
    }
    let mut command = Command::new(&file);
    command
        .arg("/UPDATE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .with_context(|| {
            crate::i18n::tr(
                "无法启动更新安装程序",
                "Failed to start the update installer",
            )
        })?;
    let handle = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1200));
        handle.exit(0);
    });
    Ok(())
}

pub fn open_release_page() -> AppResult<()> {
    let mut command = Command::new("cmd.exe");
    command
        .args(["/C", "start", "", RELEASES_PAGE])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .with_context(|| crate::i18n::tr("无法打开浏览器", "Failed to open the browser"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> AssetInfo {
        AssetInfo {
            name: name.to_string(),
            size: 123,
            url: format!("https://example.com/{name}"),
        }
    }

    #[test]
    fn compares_versions_with_optional_v_prefix() {
        assert!(is_newer("v0.1.4", "0.1.3"));
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.1.3", "0.1.3"));
        assert!(!is_newer("0.1.2", "0.1.3"));
        assert!(is_newer("v0.1.4-beta.1", "0.1.3"));
    }

    #[test]
    fn normalizes_tags() {
        assert_eq!(normalize_tag(" v0.1.4 "), "0.1.4");
        assert_eq!(normalize_tag("V0.1.4"), "0.1.4");
        assert_eq!(normalize_tag("0.1.4"), "0.1.4");
    }

    #[test]
    fn prefers_the_nsis_setup_asset() {
        let assets = vec![
            asset("HuaSkyrimLauncher_0.1.4_x64_en-US.msi"),
            asset("Hua Skyrim Launcher_0.1.4_x64-setup.exe"),
            asset("Hua Skyrim Launcher_0.1.4_x64-setup.exe.sig"),
        ];
        assert_eq!(
            select_asset(&assets).map(|a| a.name.as_str()),
            Some("Hua Skyrim Launcher_0.1.4_x64-setup.exe")
        );
        let only_sig = vec![asset("foo.exe.sig")];
        assert!(select_asset(&only_sig).is_none());
    }

    #[test]
    fn sanitizes_download_file_names() {
        assert_eq!(
            safe_file_name("Hua Skyrim Launcher_0.1.4_x64-setup.exe"),
            "Hua Skyrim Launcher_0.1.4_x64-setup.exe"
        );
        assert_eq!(safe_file_name("../evil.exe"), "_evil.exe");
    }

    #[test]
    fn parses_release_payload() {
        let value: Value = serde_json::from_str(
            r#"{
                "tag_name": "v0.1.4",
                "name": "v0.1.4 迭代",
                "body": "更新说明",
                "published_at": "2026-12-28T00:00:00Z",
                "html_url": "https://github.com/HuaGyuu/hua-skyrim-launcher/releases/tag/v0.1.4",
                "assets": [{
                    "name": "Hua Skyrim Launcher_0.1.4_x64-setup.exe",
                    "size": 3000000,
                    "browser_download_url": "https://example.com/setup.exe"
                }]
            }"#,
        )
        .unwrap();
        let release = parse_release(&value).unwrap();
        assert_eq!(release.tag, "v0.1.4");
        assert_eq!(release.assets.len(), 1);
        assert_eq!(release.assets[0].size, 3_000_000);
        assert_eq!(normalize_tag(&release.tag), "0.1.4");
    }

    #[test]
    fn live_check_update_when_requested() {
        if std::env::var("HSL_TEST_LIVE_UPDATE").ok().as_deref() != Some("1") {
            return;
        }
        let info = check_update().expect("check_update should reach GitHub");
        assert!(!info.latest_version.is_empty());
        assert!(info.asset_name.is_some(), "latest release should carry the setup exe");
        assert!(info.download_url.is_some());
        assert!(info.asset_size.unwrap_or(0) > 1_000_000);
    }

    #[test]
    fn live_download_update_when_requested() {
        if std::env::var("HSL_TEST_LIVE_UPDATE").ok().as_deref() != Some("1") {
            return;
        }
        let info = check_update().expect("check_update should reach GitHub");
        let downloaded = download_update_inner(None, &info.latest_version)
            .expect("download_update should succeed");
        assert!(downloaded.size_bytes > 1_000_000);
        assert!(Path::new(&downloaded.path).is_file());
        assert_eq!(
            fs::metadata(&downloaded.path).unwrap().len(),
            downloaded.size_bytes
        );
    }
}
