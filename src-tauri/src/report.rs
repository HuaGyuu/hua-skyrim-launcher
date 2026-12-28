use std::fs;
use std::path::Path;

use chrono::Local;

use crate::base::documents_my_games_dir;
use crate::store::Store;

fn tail_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    text.chars().skip(count - max_chars).collect()
}

fn push_log(out: &mut String, title: &str, text: &str, max_chars: usize) {
    out.push_str(&format!("\n===== {title} =====\n"));
    let trimmed = text.trim();
    if trimmed.is_empty() {
        out.push_str("（空）\n");
    } else {
        out.push_str(&tail_chars(trimmed, max_chars));
        out.push('\n');
    }
}

/// Builds a plain-text diagnostic report that users can attach to a bug report.
/// It contains the launcher error, instance configuration, load order and the
/// most recent launcher / SKSE / crash logs.
pub fn build_error_report(
    store: &Store,
    instance_id: Option<&str>,
    title: &str,
    message: &str,
) -> String {
    let mut out = String::new();
    out.push_str("Hua Skyrim Launcher 错误报告\n");
    out.push_str(&format!(
        "生成时间：{}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S")
    ));
    out.push_str(&format!("启动器版本：{}\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!("错误标题：{}\n", title.trim()));
    out.push_str("\n===== 错误信息 =====\n");
    out.push_str(message.trim());
    out.push_str("\n\n");

    let mut handled_instance = false;
    if let Some(id) = instance_id {
        match store.instance_detail(id) {
            Ok(detail) => {
                handled_instance = true;
                out.push_str("===== 实例信息 =====\n");
                out.push_str(&format!(
                    "实例：{}（{}）\n",
                    detail.summary.name, detail.summary.id
                ));
                if let Some(base) = &detail.base {
                    out.push_str(&format!("游戏本体：{}\n", base.path));
                    out.push_str(&format!(
                        "本体版本：{}\n",
                        base.game_version.as_deref().unwrap_or("未知")
                    ));
                    out.push_str(&format!(
                        "SKSE：{}\n",
                        if base.skse_present {
                            "已安装"
                        } else {
                            "未找到"
                        }
                    ));
                    for warning in &base.warnings {
                        out.push_str(&format!("本体警告：{warning}\n"));
                    }
                    for error in &base.errors {
                        out.push_str(&format!("本体错误：{error}\n"));
                    }
                } else {
                    out.push_str("游戏本体：未登记\n");
                }
                out.push_str(&format!(
                    "Mod 数量：{}，启用：{}\n",
                    detail.summary.mod_count, detail.summary.enabled_mod_count
                ));
                out.push_str("Mod 列表（从高优先级到低优先级）：\n");
                for (index, entry) in detail.mods.iter().enumerate() {
                    out.push_str(&format!(
                        "  {:02}. [{}] {}（{} 个文件，{} 字节，插件：{}）\n",
                        index + 1,
                        if entry.enabled { "启用" } else { "停用" },
                        entry.name,
                        entry.file_count,
                        entry.size_bytes,
                        if entry.plugins.is_empty() {
                            "无".to_string()
                        } else {
                            entry.plugins.join(", ")
                        }
                    ));
                }
                out.push_str("激活插件（加载顺序）：\n");
                for name in &detail.active_plugins {
                    out.push_str(&format!("  {name}\n"));
                }
                if detail.missing_masters.is_empty() {
                    out.push_str("缺失前置：无\n");
                } else {
                    out.push_str("缺失前置：\n");
                    for missing in &detail.missing_masters {
                        out.push_str(&format!(
                            "  {} 需要 {}（来自 Mod：{}）\n",
                            missing.plugin,
                            missing.master,
                            missing.mod_name.as_deref().unwrap_or("本体")
                        ));
                    }
                }
                out.push_str(&format!("实例目录：{}\n", detail.paths.root));
                match store.latest_log(id) {
                    Ok(Some(log)) => push_log(&mut out, "最近启动日志内容", &log, 24000),
                    Ok(None) => out.push_str("\n（尚无启动日志）\n"),
                    Err(error) => out.push_str(&format!("\n读取启动日志失败：{error}\n")),
                }
                // Latest error dialog captured from the running game process.
                if let Ok(dir) = store.instance_dir(id) {
                    if let Ok(entries) = fs::read_dir(dir.join("logs")) {
                        let mut error_logs: Vec<_> = entries
                            .flatten()
                            .filter(|entry| {
                                let name = entry.file_name().to_string_lossy().to_string();
                                name.starts_with("game-error-") && name.ends_with(".log")
                            })
                            .filter_map(|entry| {
                                let modified = entry.metadata().ok()?.modified().ok()?;
                                Some((modified, entry.path()))
                            })
                            .collect();
                        error_logs.sort_by(|a, b| b.0.cmp(&a.0));
                        if let Some((_, path)) = error_logs.into_iter().next() {
                            if let Ok(text) = fs::read(&path) {
                                let text = String::from_utf8_lossy(&text);
                                let label = format!(
                                    "最近游戏内错误弹窗（{}）",
                                    path.file_name()
                                        .map(|name| name.to_string_lossy().to_string())
                                        .unwrap_or_default()
                                );
                                push_log(&mut out, &label, &text, 12000);
                            }
                        }
                    }
                }
            }
            Err(error) => out.push_str(&format!("\n读取实例信息失败：{error}\n")),
        }
    }

    if !handled_instance {
        if let Ok(dashboard) = store.dashboard() {
            out.push_str("===== 启动器信息 =====\n");
            out.push_str(&format!("数据目录：{}\n", dashboard.data_root));
            if let Some(base) = &dashboard.base {
                out.push_str(&format!("游戏本体：{}\n", base.path));
                out.push_str(&format!(
                    "本体版本：{}\n",
                    base.game_version.as_deref().unwrap_or("未知")
                ));
                for warning in &base.warnings {
                    out.push_str(&format!("本体警告：{warning}\n"));
                }
                for error in &base.errors {
                    out.push_str(&format!("本体错误：{error}\n"));
                }
            } else {
                out.push_str("游戏本体：未登记\n");
            }
        }
    }

    if let Some(docs) = documents_my_games_dir() {
        let skse_dir = docs.join("SKSE");
        for (label, name) in [
            ("SKSE 日志（skse64.log）", "skse64.log"),
            ("SKSE 插件日志（skee64.log）", "skee64.log"),
            ("CrashLogger 日志", "CrashLogger.log"),
        ] {
            let path = skse_dir.join(name);
            if let Ok(text) = fs::read(&path) {
                let text = String::from_utf8_lossy(&text);
                push_log(&mut out, label, &text, 16000);
            }
        }
        // Latest crash log, if CrashLogger wrote one.
        if let Ok(entries) = fs::read_dir(&skse_dir) {
            let mut crash_logs: Vec<_> = entries
                .flatten()
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    name.starts_with("crash-") && name.ends_with(".log")
                })
                .filter_map(|entry| {
                    let modified = entry.metadata().ok()?.modified().ok()?;
                    Some((modified, entry.path()))
                })
                .collect();
            crash_logs.sort_by(|a, b| b.0.cmp(&a.0));
            if let Some((_, path)) = crash_logs.into_iter().next() {
                if let Ok(text) = fs::read(&path) {
                    let text = String::from_utf8_lossy(&text);
                    let label = format!(
                        "最近崩溃日志（{}）",
                        path.file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_default()
                    );
                    push_log(&mut out, &label, &text, 24000);
                }
            }
        }
    }
    out
}

pub fn default_error_file_name() -> String {
    format!("hsl-error-{}.txt", Local::now().format("%Y%m%d-%H%M%S"))
}

pub fn write_report(path: &Path, report: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, report)
}
