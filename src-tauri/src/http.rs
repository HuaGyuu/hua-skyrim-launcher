use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::error::{AppError, AppResult, ResultExt};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const USER_AGENT: &str = "Hua-Skyrim-Launcher/0.3.3";

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
}

fn base_curl() -> Command {
    let mut command = Command::new("curl.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("unknown error")
        .chars()
        .take(240)
        .collect()
}

/// Small JSON/text HTTP helper built on the system curl.exe (already used by
/// the updater and Pandora installer, so no extra TLS stack is bundled).
pub fn request(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> AppResult<HttpResponse> {
    let mut command = base_curl();
    command.args([
        "-sS",
        "-L",
        "--ssl-no-revoke",
        "--connect-timeout",
        "12",
        "--max-time",
        &timeout_secs.to_string(),
        "-X",
        method,
        "-w",
        "\n%{http_code}",
        "-H",
        &format!("User-Agent: {USER_AGENT}"),
    ]);
    for (name, value) in headers {
        command.arg("-H").arg(format!("{name}: {value}"));
    }
    let mut temp_body: Option<std::path::PathBuf> = None;
    if let Some(bytes) = body {
        let path = std::env::temp_dir().join(format!("hsl-http-{}.bin", uuid::Uuid::new_v4()));
        let mut file = fs::File::create(&path)?;
        file.write_all(bytes)?;
        drop(file);
        command.arg("--data-binary").arg(format!("@{}", path.display()));
        temp_body = Some(path);
    }
    command.arg(url).stdin(Stdio::null());
    let output = command
        .output()
        .map_err(|error| AppError::msg(crate::tr!("无法启动系统组件 curl.exe（{}）", error)))?;
    if let Some(path) = temp_body {
        let _ = fs::remove_file(path);
    }
    if !output.status.success() {
        return Err(AppError::msg(crate::tr!(
            "网络请求失败：{}",
            first_line(&String::from_utf8_lossy(&output.stderr))
        )));
    }
    let mut stdout = output.stdout;
    while stdout.last().is_some_and(|byte| *byte == b'\n' || *byte == b'\r') {
        stdout.pop();
    }
    let Some(newline) = stdout.iter().rposition(|byte| *byte == b'\n') else {
        return Err(AppError::msg(crate::tr!("网络返回格式异常")));
    };
    let status_text = String::from_utf8_lossy(&stdout[newline + 1..]).trim().to_string();
    let status = status_text
        .parse::<u16>()
        .map_err(|_| AppError::msg(crate::tr!("无法解析网络响应状态码")))?;
    stdout.truncate(newline);
    if stdout.last() == Some(&b'\r') {
        stdout.pop();
    }
    Ok(HttpResponse {
        status,
        body: stdout,
    })
}

/// Streams an HTTP response body line by line for SSE endpoints. Headers are
/// captured from curl's `-D -` output so redirects still resolve to the final
/// status code. `on_line` receives each body line as soon as it arrives.
pub fn stream_sse(
    url: &str,
    headers: &[(String, String)],
    body: &[u8],
    timeout_secs: u64,
    mut on_line: impl FnMut(&str),
) -> AppResult<()> {
    let mut command = base_curl();
    command.args([
        "-sS",
        "-N",
        "-L",
        "--ssl-no-revoke",
        "--connect-timeout",
        "12",
        "--max-time",
        &timeout_secs.to_string(),
        "-X",
        "POST",
        "-D",
        "-",
        "-H",
        &format!("User-Agent: {USER_AGENT}"),
    ]);
    for (name, value) in headers {
        command.arg("-H").arg(format!("{name}: {value}"));
    }
    let path = std::env::temp_dir().join(format!("hsl-http-{}.bin", uuid::Uuid::new_v4()));
    {
        let mut file = fs::File::create(&path)?;
        file.write_all(body)?;
    }
    command
        .arg("--data-binary")
        .arg(format!("@{}", path.display()))
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| AppError::msg(crate::tr!("无法启动系统组件 curl.exe（{}）", error)))?;
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let mut status: u16 = 0;
    let mut in_headers = true;
    let mut raw = String::new();
    loop {
        line.clear();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.starts_with("HTTP/") {
            if let Some(code) = trimmed.split_whitespace().nth(1).and_then(|value| value.parse::<u16>().ok()) {
                status = code;
            }
            in_headers = true;
            continue;
        }
        if in_headers {
            if trimmed.is_empty() {
                in_headers = false;
            }
            continue;
        }
        raw.push_str(trimmed);
        raw.push('\n');
        on_line(trimmed);
    }
    let output = child.wait_with_output()?;
    let _ = fs::remove_file(&path);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = if raw.trim().is_empty() {
            first_line(&stderr)
        } else {
            crate::ai::error_excerpt(&raw)
        };
        return Err(AppError::msg(crate::tr!("AI 请求失败：{}", message)));
    }
    if status != 0 && !(200..300).contains(&status) {
        return Err(AppError::msg(crate::tr!(
            "AI 请求失败（{}）：{}",
            status,
            crate::ai::error_excerpt(&raw)
        )));
    }
    Ok(())
}

/// Streams a signed CDN URL into `dest` with progress polling and cancellation.
pub fn download_file(
    url: &str,
    dest: &Path,
    headers: &[(String, String)],
    expected_total: u64,
    cancelled: &dyn Fn() -> bool,
    mut on_progress: impl FnMut(u64, u64),
) -> AppResult<u64> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let part = dest.with_extension(format!(
        "{}.part",
        dest.extension().and_then(|value| value.to_str()).unwrap_or("download")
    ));
    let _ = fs::remove_file(&part);
    let mut command = base_curl();
    command.args([
        "-sS",
        "-L",
        "--fail",
        "--ssl-no-revoke",
        "--connect-timeout",
        "15",
        "--retry",
        "2",
        "--retry-delay",
        "1",
        "--output",
        &part.to_string_lossy(),
        "-H",
        &format!("User-Agent: {USER_AGENT}"),
    ]);
    for (name, value) in headers {
        command.arg("-H").arg(format!("{name}: {value}"));
    }
    command.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| AppError::msg(crate::tr!("无法启动系统组件 curl.exe（{}）", error)))?;
    let started = Instant::now();
    let mut last_report = Instant::now() - Duration::from_secs(1);
    let mut last_size = 0u64;
    loop {
        if cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return Err(AppError::msg(crate::tr!("下载已取消")));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(&part);
                    let mut stderr = String::new();
                    if let Some(mut pipe) = child.stderr.take() {
                        use std::io::Read;
                        let _ = pipe.read_to_string(&mut stderr);
                    }
                    return Err(AppError::msg(crate::tr!(
                        "下载失败：{}",
                        first_line(&stderr)
                    )));
                }
                break;
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = fs::remove_file(&part);
                return Err(AppError::msg(crate::tr!("下载进程异常：{}", error)));
            }
        }
        if last_report.elapsed() >= Duration::from_millis(180) {
            let size = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
            let total = if expected_total > 0 {
                expected_total
            } else {
                size.max(last_size)
            };
            on_progress(size, total);
            last_size = size;
            last_report = Instant::now();
        }
        if started.elapsed() > Duration::from_secs(60 * 30) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return Err(AppError::msg(crate::tr!("下载超时")));
        }
        std::thread::sleep(Duration::from_millis(120));
    }
    let size = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    fs::rename(&part, dest)
        .with_context(|| crate::tr!("无法保存下载文件 {}", dest.display()))?;
    on_progress(size, if expected_total > 0 { expected_total } else { size });
    Ok(size)
}

/// Opens an http(s) URL in the user's default browser.
pub fn open_url(url: &str) -> AppResult<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(AppError::msg(crate::tr!("只能打开 http 或 https 链接")));
    }
    let mut command = Command::new("cmd.exe");
    command
        .args(["/C", "start", ""])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
        // `cmd /C start` treats an unquoted `&` in the URL as a command
        // separator (e.g. `...?tab=files&file_id=851754` loses `file_id`).
        // Pass the quoted URL as a raw argument so cmd keeps it intact.
        command.raw_arg(format!("\"{url}\""));
    }
    command
        .spawn()
        .with_context(|| crate::tr!("无法打开浏览器"))?;
    Ok(())
}
