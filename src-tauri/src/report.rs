use std::fs;
use std::path::Path;

use chrono::Local;

use crate::base::documents_my_games_dir;
use crate::i18n::tr;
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
        out.push_str(&tr("（空）\n", "(empty)\n"));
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
    out.push_str(&tr(
        "Hua Skyrim Launcher 错误报告\n",
        "Hua Skyrim Launcher error report\n",
    ));
    out.push_str(&tr(
        format!(
            "生成时间：{}\n",
            Local::now().format("%Y-%m-%d %H:%M:%S")
        ),
        format!(
            "Generated at: {}\n",
            Local::now().format("%Y-%m-%d %H:%M:%S")
        ),
    ));
    out.push_str(&tr(
        format!("启动器版本：{}\n", env!("CARGO_PKG_VERSION")),
        format!("Launcher version: {}\n", env!("CARGO_PKG_VERSION")),
    ));
    out.push_str(&tr(
        format!("错误标题：{}\n", title.trim()),
        format!("Error title: {}\n", title.trim()),
    ));
    out.push_str(&tr(
        "\n===== 错误信息 =====\n",
        "\n===== Error message =====\n",
    ));
    out.push_str(message.trim());
    out.push_str("\n\n");

    let mut handled_instance = false;
    if let Some(id) = instance_id {
        match store.instance_detail(id) {
            Ok(detail) => {
                handled_instance = true;
                out.push_str(&tr(
                    "===== 实例信息 =====\n",
                    "===== Instance information =====\n",
                ));
                out.push_str(&tr(
                    format!(
                        "实例：{}（{}）\n",
                        detail.summary.name, detail.summary.id
                    ),
                    format!(
                        "Instance: {} ({})\n",
                        detail.summary.name, detail.summary.id
                    ),
                ));
                if let Some(base) = &detail.base {
                    out.push_str(&tr(
                        format!("游戏本体：{}\n", base.path),
                        format!("Game base: {}\n", base.path),
                    ));
                    out.push_str(&tr(
                        format!(
                            "本体版本：{}\n",
                            base.game_version.as_deref().unwrap_or("未知")
                        ),
                        format!(
                            "Base version: {}\n",
                            base.game_version.as_deref().unwrap_or("unknown")
                        ),
                    ));
                    out.push_str(&tr(
                        format!(
                            "SKSE：{}\n",
                            if base.skse_present { "已安装" } else { "未找到" }
                        ),
                        format!(
                            "SKSE: {}\n",
                            if base.skse_present {
                                "installed"
                            } else {
                                "not found"
                            }
                        ),
                    ));
                    for warning in &base.warnings {
                        out.push_str(&tr(
                            format!("本体警告：{warning}\n"),
                            format!("Base warning: {warning}\n"),
                        ));
                    }
                    for error in &base.errors {
                        out.push_str(&tr(
                            format!("本体错误：{error}\n"),
                            format!("Base error: {error}\n"),
                        ));
                    }
                } else {
                    out.push_str(&tr("游戏本体：未登记\n", "Game base: not registered\n"));
                }
                out.push_str(&tr(
                    format!(
                        "Mod 数量：{}，启用：{}\n",
                        detail.summary.mod_count, detail.summary.enabled_mod_count
                    ),
                    format!(
                        "Mod count: {}, enabled: {}\n",
                        detail.summary.mod_count, detail.summary.enabled_mod_count
                    ),
                ));
                out.push_str(&tr(
                    "Mod 列表（从高优先级到低优先级）：\n",
                    "Mod list (highest to lowest priority):\n",
                ));
                for (index, entry) in detail.mods.iter().enumerate() {
                    let status = tr("启用", "enabled");
                    let status_off = tr("停用", "disabled");
                    let plugins = if entry.plugins.is_empty() {
                        tr("无", "none")
                    } else {
                        entry.plugins.join(", ")
                    };
                    out.push_str(&tr(
                        format!(
                            "  {:02}. [{}] {}（{} 个文件，{} 字节，插件：{}）\n",
                            index + 1,
                            if entry.enabled {
                                status.as_str()
                            } else {
                                status_off.as_str()
                            },
                            entry.name,
                            entry.file_count,
                            entry.size_bytes,
                            plugins
                        ),
                        format!(
                            "  {:02}. [{}] {} ({} files, {} bytes, plugins: {})\n",
                            index + 1,
                            if entry.enabled {
                                status.as_str()
                            } else {
                                status_off.as_str()
                            },
                            entry.name,
                            entry.file_count,
                            entry.size_bytes,
                            plugins
                        ),
                    ));
                }
                out.push_str(&tr(
                    "激活插件（加载顺序）：\n",
                    "Active plugins (load order):\n",
                ));
                for name in &detail.active_plugins {
                    out.push_str(&format!("  {name}\n"));
                }
                if detail.missing_masters.is_empty() {
                    out.push_str(&tr("缺失前置：无\n", "Missing masters: none\n"));
                } else {
                    out.push_str(&tr("缺失前置：\n", "Missing masters:\n"));
                    for missing in &detail.missing_masters {
                        let mod_name = missing.mod_name.as_deref().unwrap_or("本体");
                        let mod_name_en = missing.mod_name.as_deref().unwrap_or("game base");
                        out.push_str(&tr(
                            format!(
                                "  {} 需要 {}（来自 Mod：{}）\n",
                                missing.plugin, missing.master, mod_name
                            ),
                            format!(
                                "  {} requires {} (from mod: {})\n",
                                missing.plugin, missing.master, mod_name_en
                            ),
                        ));
                    }
                }
                out.push_str(&tr(
                    format!("实例目录：{}\n", detail.paths.root),
                    format!("Instance directory: {}\n", detail.paths.root),
                ));
                match store.latest_log(id) {
                    Ok(Some(log)) => push_log(
                        &mut out,
                        &tr("最近启动日志内容", "Latest launch log content"),
                        &log,
                        24000,
                    ),
                    Ok(None) => out.push_str(&tr("\n（尚无启动日志）\n", "\n(no launch log yet)\n")),
                    Err(error) => out.push_str(&tr(
                        format!("\n读取启动日志失败：{error}\n"),
                        format!("\nFailed to read the launch log: {error}\n"),
                    )),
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
                                let name = path
                                    .file_name()
                                    .map(|name| name.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                let label = tr(
                                    format!("最近游戏内错误弹窗（{name}）"),
                                    format!("Latest in-game error dialog ({name})"),
                                );
                                push_log(&mut out, &label, &text, 12000);
                            }
                        }
                    }
                }
            }
            Err(error) => out.push_str(&tr(
                format!("\n读取实例信息失败：{error}\n"),
                format!("\nFailed to read instance information: {error}\n"),
            )),
        }
    }

    if !handled_instance {
        if let Ok(dashboard) = store.dashboard() {
            out.push_str(&tr(
                "===== 启动器信息 =====\n",
                "===== Launcher information =====\n",
            ));
            out.push_str(&tr(
                format!("数据目录：{}\n", dashboard.data_root),
                format!("Data directory: {}\n", dashboard.data_root),
            ));
            if let Some(base) = &dashboard.base {
                out.push_str(&tr(
                    format!("游戏本体：{}\n", base.path),
                    format!("Game base: {}\n", base.path),
                ));
                out.push_str(&tr(
                    format!(
                        "本体版本：{}\n",
                        base.game_version.as_deref().unwrap_or("未知")
                    ),
                    format!(
                        "Base version: {}\n",
                        base.game_version.as_deref().unwrap_or("unknown")
                    ),
                ));
                for warning in &base.warnings {
                    out.push_str(&tr(
                        format!("本体警告：{warning}\n"),
                        format!("Base warning: {warning}\n"),
                    ));
                }
                for error in &base.errors {
                    out.push_str(&tr(
                        format!("本体错误：{error}\n"),
                        format!("Base error: {error}\n"),
                    ));
                }
            } else {
                out.push_str(&tr("游戏本体：未登记\n", "Game base: not registered\n"));
            }
        }
    }

    if let Some(docs) = documents_my_games_dir() {
        let skse_dir = docs.join("SKSE");
        let labels = [
            (
                tr("SKSE 日志（skse64.log）", "SKSE log (skse64.log)"),
                "skse64.log",
            ),
            (
                tr(
                    "SKSE 插件日志（skee64.log）",
                    "SKSE plugin log (skee64.log)",
                ),
                "skee64.log",
            ),
            (
                tr("CrashLogger 日志", "CrashLogger log"),
                "CrashLogger.log",
            ),
        ];
        for (label, name) in labels {
            let path = skse_dir.join(name);
            if let Ok(text) = fs::read(&path) {
                let text = String::from_utf8_lossy(&text);
                push_log(&mut out, &label, &text, 16000);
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
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default();
                    let label = tr(
                        format!("最近崩溃日志（{name}）"),
                        format!("Latest crash log ({name})"),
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
