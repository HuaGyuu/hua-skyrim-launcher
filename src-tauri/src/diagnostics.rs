use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::base::documents_my_games_dir;
use crate::error::AppResult;
use crate::i18n::tr;
use crate::inifile::papyrus_logging_enabled;
use crate::model::{
    CompatibilityIssue, DiagnosticFinding, DiagnosticLogFile, ErrorCenterReport, InstanceMeta,
    PreflightReport,
};
use crate::store::Store;
use crate::util::now_ms;

const MAX_LOG_CHARS: usize = 30_000;
const MAX_FINDINGS_PER_LOG: usize = 30;
const MAX_SNAPSHOTS: usize = 12;

const SKSE_PATTERNS: &[&str] = &[
    "failed",
    "couldn't",
    "could not",
    "unable to",
    "not loaded",
    "error",
];
const SKSE_EXCLUDES: &[&str] = &["0 errors"];
const SKEE_PATTERNS: &[&str] = &["error", "failed", "couldn't", "could not", "mismatch", "unable to"];
const SKEE_EXCLUDES: &[&str] = &[
    "vertex mismatch",
    "could not bind default morphs",
    "binding default morphs",
    "slider maps",
];
const LOADER_PATTERNS: &[&str] = &["error", "failed", "couldn't", "unable to", "not found"];
const LAUNCH_PATTERNS: &[&str] = &["error:", "fatal:", "failed", "error "];
const LAUNCH_EXCLUDES: &[&str] = &["0 errors"];
const PAPYRUS_PATTERNS: &[&str] = &[
    "error:",
    " error ",
    "failed",
    "cannot",
    "could not",
    "stack trace",
    "unable to",
];
const PAPYRUS_EXCLUDES: &[&str] = &["benablelogging"];

#[derive(Debug, Clone, Default)]
struct ModSnapshot {
    id: String,
    name: String,
    root_files: Vec<String>,
    script_files: Vec<String>,
    plugin_files: Vec<String>,
}

fn list_file_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        if entry.file_type().map(|ty| ty.is_file()).unwrap_or(false) {
            names.push(entry.file_name().to_string_lossy().to_ascii_lowercase());
        }
    }
    names
}

fn walk_files(dir: &Path, prefix: &str, out: &mut Vec<String>, depth: usize) {
    if depth > 4 || out.len() > 6000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ty) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if ty.is_dir() {
            walk_files(&entry.path(), &format!("{prefix}{name}/"), out, depth + 1);
        } else if ty.is_file() {
            out.push(format!("{prefix}{name}"));
        }
    }
}

fn collect_mods(store: &Store, id: &str, meta: &InstanceMeta) -> Vec<ModSnapshot> {
    let mods_dir = store
        .instance_dir(id)
        .map(|dir| dir.join("mods"))
        .unwrap_or_default();
    meta.mods
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| {
            let dir = mods_dir.join(&entry.id);
            let mut script_files = Vec::new();
            walk_files(&dir.join("data").join("Scripts"), "", &mut script_files, 0);
            ModSnapshot {
                id: entry.id.clone(),
                name: entry.name.clone(),
                root_files: list_file_names(&dir.join("root")),
                script_files,
                plugin_files: list_file_names(&dir.join("data").join("SKSE").join("Plugins")),
            }
        })
        .collect()
}

fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', ' '])
        .map(|part| {
            part.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

fn same_version(a: &str, b: &str) -> bool {
    let a = version_parts(a);
    let b = version_parts(b);
    let len = a.len().max(b.len());
    (0..len).all(|index| {
        a.get(index).copied().unwrap_or(0) == b.get(index).copied().unwrap_or(0)
    })
}

/// `skse64_1_5_97.dll` -> `1.5.97`, `skse64_1_7_104.dll` -> `1.7.104`.
fn skse_dll_game_version(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let rest = lower.strip_prefix("skse64_")?.strip_suffix(".dll")?;
    let parts: Vec<&str> = rest.split('_').collect();
    if parts.len() < 2
        || !parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some(parts.join("."))
}

fn looks_like_skse_scripts(files: &[String]) -> bool {
    let pex: Vec<&String> = files.iter().filter(|file| file.ends_with(".pex")).collect();
    if pex.len() < 40 {
        return false;
    }
    let markers = [
        "actor.pex",
        "game.pex",
        "utility.pex",
        "objectreference.pex",
        "form.pex",
        "skse.pex",
        "debug.pex",
    ];
    let found = markers
        .iter()
        .filter(|marker| {
            pex.iter()
                .any(|file| file.rsplit('/').next() == Some(**marker))
        })
        .count();
    found >= 2
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    }
}

fn analyze_mods(
    game_version: Option<&str>,
    mods: &[ModSnapshot],
    base_plugin_files: &[String],
) -> Vec<CompatibilityIssue> {
    let mut issues: Vec<CompatibilityIssue> = Vec::new();
    let is_old_game = game_version.is_some_and(|version| version.starts_with("1.5"));
    let is_new_game = game_version
        .is_some_and(|version| version.starts_with("1.6") || version.starts_with("1.7"));

    // RaceMenu editions.
    let mut racemenu_se: Vec<&ModSnapshot> = Vec::new();
    let mut racemenu_ae: Vec<&ModSnapshot> = Vec::new();
    for entry in mods {
        let lower = entry.name.to_ascii_lowercase();
        if !lower.contains("racemenu") {
            continue;
        }
        let is_ae = lower.contains("anniversary")
            || lower.contains("racemenu ae")
            || lower.contains("racemenu_ae")
            || lower.contains("racemenu-ae")
            || lower.contains("0-5-0");
        let is_se = lower.contains("special edition")
            || lower.contains("racemenu se")
            || lower.contains("racemenu_se")
            || lower.contains("racemenu-se")
            || lower.contains("0-4-");
        if is_ae {
            racemenu_ae.push(entry);
        } else if is_se {
            racemenu_se.push(entry);
        }
    }
    if let Some(game_version) = game_version {
        if is_old_game {
            for entry in &racemenu_ae {
                issues.push(CompatibilityIssue {
                    id: format!("racemenu-ae-{}", entry.id),
                    severity: "error".to_string(),
                    title: tr(
                        "启用了周年年版 RaceMenu（AE），与 1.5.97 本体不兼容",
                        "RaceMenu Anniversary Edition (AE) is enabled but the game base is 1.5.97",
                    ),
                    detail: tr(
                        format!(
                            "Mod「{}」是 RaceMenu Anniversary Edition，面向 1.6.x 周年版；当前游戏本体为 {}。它通常要求 AE 版 SKSE 与脚本，混用会导致游戏内报错。",
                            entry.name, game_version
                        ),
                        format!(
                            "Mod \"{}\" is RaceMenu Anniversary Edition, built for 1.6.x; the current game base is {}. It usually requires the AE SKSE runtime and scripts, and mixing versions causes in-game errors.",
                            entry.name, game_version
                        ),
                    ),
                    suggestion: tr(
                        "在 Mod 页停用该 Mod，改用 RaceMenu Special Edition（例如 0.4.16）。",
                        "Disable this mod on the Mods page and use RaceMenu Special Edition instead (for example 0.4.16).",
                    ),
                    mod_name: Some(entry.name.clone()),
                });
            }
        }
        if is_new_game {
            for entry in &racemenu_se {
                issues.push(CompatibilityIssue {
                    id: format!("racemenu-se-{}", entry.id),
                    severity: "warning".to_string(),
                    title: tr(
                        "启用了 Special Edition 版 RaceMenu，但本体是 1.6.x / 1.7.x",
                        "RaceMenu Special Edition is enabled but the game base is 1.6.x / 1.7.x",
                    ),
                    detail: tr(
                        format!(
                            "Mod「{}」是 RaceMenu Special Edition（面向 1.5.97）；当前游戏本体为 {}，通常需要 RaceMenu Anniversary Edition。",
                            entry.name, game_version
                        ),
                        format!(
                            "Mod \"{}\" is RaceMenu Special Edition (built for 1.5.97); the current game base is {}, which usually requires RaceMenu Anniversary Edition.",
                            entry.name, game_version
                        ),
                    ),
                    suggestion: tr(
                        "停用 SE 版 RaceMenu，改用与本体匹配的 Anniversary Edition。",
                        "Disable the SE RaceMenu and use the Anniversary Edition that matches the game base.",
                    ),
                    mod_name: Some(entry.name.clone()),
                });
            }
        }
    }
    if !racemenu_ae.is_empty() && !racemenu_se.is_empty() {
        issues.push(CompatibilityIssue {
            id: "racemenu-both".to_string(),
            severity: "warning".to_string(),
            title: tr(
                "同时启用了 RaceMenu 的 SE 与 AE 两个版本",
                "Both the SE and AE versions of RaceMenu are enabled",
            ),
            detail: tr(
                "两个版本都会提供 skee64.dll / 脚本，按 Mod 优先级只会有一个生效，但很容易出现版本混用。",
                "Both versions ship skee64.dll and scripts; only one wins by mod priority, but mixing versions is easy to get wrong.",
            ),
            suggestion: tr(
                "只保留与游戏本体版本匹配的那一个 RaceMenu，停用另一个。",
                "Keep only the RaceMenu that matches the game base version and disable the other one.",
            ),
            mod_name: None,
        });
    }

    // SKSE runtime DLLs in enabled mods' root layers.
    let mut mismatched_skse_mods: HashSet<String> = HashSet::new();
    if let Some(game_version) = game_version {
        for entry in mods {
            for dll in &entry.root_files {
                let Some(dll_version) = skse_dll_game_version(dll) else {
                    continue;
                };
                if same_version(&dll_version, game_version) {
                    continue;
                }
                mismatched_skse_mods.insert(entry.id.clone());
                issues.push(CompatibilityIssue {
                    id: format!("skse-runtime-{}", entry.id),
                    severity: "error".to_string(),
                    title: tr(
                        format!("SKSE 运行时与游戏本体不匹配（{dll}）"),
                        format!("SKSE runtime does not match the game base ({dll})"),
                    ),
                    detail: tr(
                        format!(
                            "Mod「{}」在根目录层提供了 {}（对应游戏 {}），而当前游戏本体是 {}。不同版本的 SKSE 自带不同的 Papyrus 脚本；它覆盖本体脚本后，SE 版插件（如 RaceMenu Special Edition）会在游戏内报 \"SKSE script version mismatch\"。",
                            entry.name, dll, dll_version, game_version
                        ),
                        format!(
                            "Mod \"{}\" provides {} in its root layer (targeting game {}), but the current game base is {}. SKSE versions ship different Papyrus scripts; once it overrides the base scripts, SE-only plugins such as RaceMenu Special Edition report \"SKSE script version mismatch\" in game.",
                            entry.name, dll, dll_version, game_version
                        ),
                    ),
                    suggestion: tr(
                        format!(
                            "在 Mod 页停用「{}」，改用与本体 {} 匹配的 SKSE（1.5.97 对应 SKSE 2.0.20；根目录已有 skse64_1_5_97.dll 即可）。",
                            entry.name, game_version
                        ),
                        format!(
                            "Disable \"{}\" on the Mods page and use the SKSE build that matches base {} (1.5.97 uses SKSE 2.0.20; having skse64_1_5_97.dll in the game root is enough).",
                            entry.name, game_version
                        ),
                    ),
                    mod_name: Some(entry.name.clone()),
                });
            }
        }
    }

    // Bulk SKSE scripts overriding the base scripts.
    let racemenu_se_enabled = !racemenu_se.is_empty();
    for entry in mods {
        if !looks_like_skse_scripts(&entry.script_files) {
            continue;
        }
        let pex_count = entry
            .script_files
            .iter()
            .filter(|file| file.ends_with(".pex"))
            .count();
        let mismatched_runtime = mismatched_skse_mods.contains(&entry.id);
        let lower_name = entry.name.to_ascii_lowercase();
        let skse_named = lower_name.contains("skse") || lower_name.contains("script extender");
        let severity = if mismatched_runtime || (skse_named && is_old_game) {
            "error"
        } else {
            "warning"
        };
        let detail = if mismatched_runtime {
            let race_hint = if racemenu_se_enabled {
                tr(
                    "当前同时启用了 RaceMenu Special Edition（期望 SKSE 脚本版本 65），游戏内会出现 \"RaceMenu Error(s): SKSE script version mismatch detected (75) expected (65)\"。",
                    "RaceMenu Special Edition is also enabled (it expects SKSE script version 65), so the game shows \"RaceMenu Error(s): SKSE script version mismatch detected (75) expected (65)\".",
                )
            } else {
                tr(
                    "启用 SE 版 RaceMenu 等插件时，游戏内会出现 \"SKSE script version mismatch\" 提示。",
                    "With SE-only plugins such as RaceMenu enabled, the game reports \"SKSE script version mismatch\".",
                )
            };
            tr(
                format!(
                    "Mod「{}」的 Data\\Scripts 含 {} 个 .pex，会覆盖本体的 SKSE 脚本；而同一 Mod 携带的 SKSE 运行时与本体不匹配（见上一条）。{}",
                    entry.name, pex_count, race_hint
                ),
                format!(
                    "Data\\Scripts in mod \"{}\" contains {} .pex files that override the base SKSE scripts, and the SKSE runtime shipped with the same mod does not match the base (see the issue above). {}",
                    entry.name, pex_count, race_hint
                ),
            )
        } else {
            tr(
                format!(
                    "Mod「{}」的 Data\\Scripts 含 {} 个 .pex，疑似 SKSE 脚本包，会覆盖本体的 Data\\Scripts。若脚本版本与当前 SKSE 不一致，RaceMenu 等插件会在游戏内报 \"SKSE script version mismatch\"。",
                    entry.name, pex_count
                ),
                format!(
                    "Data\\Scripts in mod \"{}\" contains {} .pex files and looks like an SKSE script pack that overrides the base Data\\Scripts. If the script version does not match the current SKSE, plugins such as RaceMenu report \"SKSE script version mismatch\" in game.",
                    entry.name, pex_count
                ),
            )
        };
        issues.push(CompatibilityIssue {
            id: format!("scripts-pack-{}", entry.id),
            severity: severity.to_string(),
            title: tr(
                format!("Mod「{}」覆盖了 Data\\Scripts（{} 个脚本）", entry.name, pex_count),
                format!(
                    "Mod \"{}\" overrides Data\\Scripts ({} scripts)",
                    entry.name, pex_count
                ),
            ),
            detail,
            suggestion: tr(
                "在 Mod 页停用该 Mod，或确保与本体匹配的 SKSE 版本（1.5.97 对应 SKSE 2.0.20）提供的脚本位于更高优先级。",
                "Disable this mod on the Mods page, or make sure the scripts shipped with the SKSE build that matches the base (1.5.97 uses SKSE 2.0.20) have higher priority.",
            ),
            mod_name: Some(entry.name.clone()),
        });
    }

    // Address Library bins.
    let bins: Vec<String> = mods
        .iter()
        .flat_map(|entry| entry.plugin_files.iter().cloned())
        .chain(base_plugin_files.iter().cloned())
        .filter(|name| {
            (name.starts_with("version-") || name.starts_with("versionlib-"))
                && name.ends_with(".bin")
        })
        .collect();
    if let Some(game_version) = game_version {
        if !bins.is_empty() {
            let parts = version_parts(game_version);
            let token = if parts.len() >= 3 {
                format!("{}-{}-{}", parts[0], parts[1], parts[2])
            } else if parts.len() == 2 {
                format!("{}-{}", parts[0], parts[1])
            } else {
                game_version.to_string()
            };
            let matched = bins.iter().any(|bin| bin.contains(&token));
            if !matched {
                let sample: Vec<String> = bins.iter().take(4).cloned().collect();
                issues.push(CompatibilityIssue {
                    id: "address-library-mismatch".to_string(),
                    severity: "warning".to_string(),
                    title: tr(
                        format!("Address Library 没有提供与本体 {} 匹配的数据库", game_version),
                        format!(
                            "Address Library has no database matching game base {}",
                            game_version
                        ),
                    ),
                    detail: tr(
                        format!(
                            "已检测到 Address Library 文件：{}；其中没有匹配本体 {} 的数据库（{}）。依赖 Address Library 的 SKSE 插件可能报 \"failed to open address library file\"。",
                            sample.join("、"),
                            game_version,
                            token
                        ),
                        format!(
                            "Address Library files were found: {}; none of them has a database matching base {} ({}). SKSE plugins that depend on Address Library may report \"failed to open address library file\".",
                            sample.join(", "),
                            game_version,
                            token
                        ),
                    ),
                    suggestion: tr(
                        format!(
                            "启用包含 {} 的 Address Library（如 Address Library for SKSE Plugins 或 All in One），并确保它的优先级高于其它版本。",
                            token
                        ),
                        format!(
                            "Enable an Address Library that contains {} (such as Address Library for SKSE Plugins or All in One) and make sure it has higher priority than other versions.",
                            token
                        ),
                    ),
                    mod_name: None,
                });
            }
        }
    }

    issues.sort_by(|a, b| {
        severity_rank(&a.severity)
            .cmp(&severity_rank(&b.severity))
            .then_with(|| a.id.cmp(&b.id))
    });
    issues
}

pub fn preflight(store: &Store, id: &str) -> AppResult<PreflightReport> {
    let meta = store.load_meta(id)?;
    let base = store.base_info();
    let game_version = base.as_ref().and_then(|info| info.game_version.clone());
    let mut issues: Vec<CompatibilityIssue> = Vec::new();
    match &base {
        None => issues.push(CompatibilityIssue {
            id: "base-missing".to_string(),
            severity: "error".to_string(),
            title: tr("尚未登记游戏本体", "No shared game base registered"),
            detail: tr(
                "启动器还没有登记 Skyrim Special Edition 游戏本体，无法启动游戏。",
                "The launcher has no registered Skyrim Special Edition game base, so the game cannot be launched.",
            ),
            suggestion: tr(
                "到设置页登记或自动扫描游戏本体。",
                "Register the game base on the settings page, or scan for it automatically.",
            ),
            mod_name: None,
        }),
        Some(info) if !info.valid => issues.push(CompatibilityIssue {
            id: "base-invalid".to_string(),
            severity: "error".to_string(),
            title: tr("游戏本体不可用", "The shared game base is unavailable"),
            detail: info.errors.join(tr("；", "; ").as_str()),
            suggestion: tr(
                "到设置页重新登记有效的游戏本体目录。",
                "Register a valid game base directory again on the settings page.",
            ),
            mod_name: None,
        }),
        Some(info) if !info.skse_present => issues.push(CompatibilityIssue {
            id: "skse-missing".to_string(),
            severity: "error".to_string(),
            title: tr("未找到 SKSE", "SKSE was not found"),
            detail: tr(
                "游戏本体目录中未找到 skse64_loader.exe，无法通过 SKSE 启动。",
                "skse64_loader.exe was not found in the game base directory, so the game cannot launch through SKSE.",
            ),
            suggestion: tr(
                "为游戏安装与本体版本匹配的 SKSE（1.5.97 对应 SKSE 2.0.20）。",
                "Install the SKSE build that matches the game base (1.5.97 uses SKSE 2.0.20).",
            ),
            mod_name: None,
        }),
        _ => {}
    }
    let mods = collect_mods(store, id, &meta);
    let base_plugins = base
        .as_ref()
        .map(|info| {
            list_file_names(
                &Path::new(&info.path)
                    .join("Data")
                    .join("SKSE")
                    .join("Plugins"),
            )
        })
        .unwrap_or_default();
    issues.extend(analyze_mods(game_version.as_deref(), &mods, &base_plugins));
    let error_count = issues.iter().filter(|issue| issue.severity == "error").count();
    let warning_count = issues.iter().filter(|issue| issue.severity == "warning").count();
    Ok(PreflightReport {
        instance_id: id.to_string(),
        game_version,
        checked_at: now_ms(),
        issues,
        error_count,
        warning_count,
        ok: error_count == 0 && warning_count == 0,
    })
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let skip = text.chars().count() - max_chars;
    text.chars().skip(skip).collect()
}

fn modified_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn read_log(path: &Path) -> Option<(String, u64, i64)> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Some((tail_chars(&text, MAX_LOG_CHARS), metadata.len(), modified_ms(path)))
}

fn scan_log(
    source: &str,
    content: &str,
    patterns: &[&str],
    excludes: &[&str],
    severity: &str,
    findings: &mut Vec<DiagnosticFinding>,
    notes: &mut Vec<String>,
) {
    let mut listed = 0usize;
    let mut total = 0usize;
    for (index, line) in content.lines().enumerate() {
        let lower = line.to_ascii_lowercase();
        if lower.trim().is_empty() {
            continue;
        }
        if excludes.iter().any(|exclude| lower.contains(exclude)) {
            continue;
        }
        if !patterns.iter().any(|pattern| lower.contains(pattern)) {
            continue;
        }
        total += 1;
        if listed < MAX_FINDINGS_PER_LOG {
            let message: String = line.trim().chars().take(400).collect();
            findings.push(DiagnosticFinding {
                source: source.to_string(),
                severity: severity.to_string(),
                message,
                line: Some(index + 1),
            });
            listed += 1;
        }
    }
    if total > listed {
        notes.push(tr(
            format!(
                "{source} 中还有 {} 条错误行未列出（仅显示前 {} 条）",
                total - listed,
                MAX_FINDINGS_PER_LOG
            ),
            format!(
                "{source} has {} more error lines that are not listed (only the first {} are shown)",
                total - listed,
                MAX_FINDINGS_PER_LOG
            ),
        ));
    }
}

fn newest_skse_snapshot(instance_dir: &Path) -> Option<PathBuf> {
    let logs_dir = instance_dir.join("logs");
    let entries = fs::read_dir(&logs_dir).ok()?;
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|ty| ty.is_dir()).unwrap_or(false))
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().starts_with("skse-"))
                .unwrap_or(false)
        })
        .collect();
    dirs.sort();
    dirs.pop()
}

fn newest_crash_log(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut logs: Vec<(i64, PathBuf)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("crash-") && name.ends_with(".log")
        })
        .map(|entry| {
            let path = entry.path();
            (modified_ms(&path), path)
        })
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0));
    logs.into_iter().next().map(|(_, path)| path)
}

fn newest_launch_log(instance_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(instance_dir.join("logs")).ok()?;
    let mut logs: Vec<(i64, PathBuf)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("launch-") && name.ends_with(".log")
        })
        .map(|entry| {
            let path = entry.path();
            (modified_ms(&path), path)
        })
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0));
    logs.into_iter().next().map(|(_, path)| path)
}

fn game_error_logs(instance_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(instance_dir.join("logs")) else {
        return Vec::new();
    };
    let mut logs: Vec<(i64, PathBuf)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("game-error-") && name.ends_with(".log")
        })
        .map(|entry| {
            let path = entry.path();
            (modified_ms(&path), path)
        })
        .collect();
    logs.sort_by(|a, b| b.0.cmp(&a.0));
    logs.into_iter().map(|(_, path)| path).collect()
}

fn parse_game_error(content: &str) -> (String, String) {
    let mut title = String::new();
    let mut message: Vec<String> = Vec::new();
    let mut in_message = false;
    for line in content.lines() {
        let trimmed = line.trim();
        let title_rest = trimmed
            .strip_prefix("窗口标题：")
            .or_else(|| trimmed.strip_prefix("Window title:"));
        if let Some(rest) = title_rest {
            title = rest.trim().to_string();
            in_message = false;
        } else if trimmed.starts_with("错误信息：") || trimmed.starts_with("Error message:") {
            in_message = true;
        } else if in_message {
            if trimmed.is_empty()
                || trimmed.starts_with("启动日志：")
                || trimmed.starts_with("提示：")
                || trimmed.starts_with("Launch log:")
                || trimmed.starts_with("Note:")
            {
                in_message = false;
            } else {
                message.push(trimmed.to_string());
            }
        }
    }
    (title, message.join(" "))
}

pub fn error_center(store: &Store, id: &str) -> AppResult<ErrorCenterReport> {
    let _meta = store.load_meta(id)?;
    let dir = store.instance_dir(id)?;
    let preflight = preflight(store, id)?;
    let mut findings: Vec<DiagnosticFinding> = Vec::new();
    let mut logs: Vec<DiagnosticLogFile> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    let ini_path = dir.join("config").join("Skyrim.ini");
    let papyrus_enabled = papyrus_logging_enabled(&ini_path);

    // Prefer the newest per-instance snapshot captured when a game session ends.
    let snapshot = newest_skse_snapshot(&dir);
    let (skse_dir, papyrus_path, using_live) = if let Some(snap) = &snapshot {
        let papyrus = snap.join("Papyrus.0.log");
        (
            Some(snap.clone()),
            if papyrus.is_file() { Some(papyrus) } else { None },
            false,
        )
    } else {
        let live_skse = documents_my_games_dir().map(|docs| docs.join("SKSE"));
        let live_papyrus = documents_my_games_dir()
            .map(|docs| docs.join("Logs").join("Script").join("Papyrus.0.log"));
        (live_skse, live_papyrus, true)
    };
    if using_live && skse_dir.as_ref().is_some_and(|path| path.is_dir()) {
        notes.push(tr(
            "当前显示的是共享文档目录中的实时 SKSE 日志（可能来自最近一次运行）；游戏会话结束后会按实例保存日志快照。",
            "Showing the live SKSE logs from the shared Documents folder (possibly from the most recent run); a per-instance log snapshot is saved when the game session ends.",
        ));
    }

    if let Some(skse_dir) = &skse_dir {
        let specs: [(&str, String, &str, &[&str], &[&str]); 4] = [
            (
                "skse64",
                tr("SKSE 日志（skse64.log）", "SKSE log (skse64.log)"),
                "skse64.log",
                SKSE_PATTERNS,
                SKSE_EXCLUDES,
            ),
            (
                "skee64",
                tr("RaceMenu 日志（skee64.log）", "RaceMenu log (skee64.log)"),
                "skee64.log",
                SKEE_PATTERNS,
                SKEE_EXCLUDES,
            ),
            (
                "skse-loader",
                tr(
                    "SKSE 加载日志（skse64_loader.log）",
                    "SKSE loader log (skse64_loader.log)",
                ),
                "skse64_loader.log",
                LOADER_PATTERNS,
                &[],
            ),
            (
                "skse-steam-loader",
                tr(
                    "SKSE Steam 加载日志（skse64_steam_loader.log）",
                    "SKSE Steam loader log (skse64_steam_loader.log)",
                ),
                "skse64_steam_loader.log",
                LOADER_PATTERNS,
                &[],
            ),
        ];
        for (key, label, file_name, patterns, excludes) in specs {
            let path = skse_dir.join(file_name);
            let Some((content, size, modified_at)) = read_log(&path) else {
                continue;
            };
            scan_log(
                file_name,
                &content,
                patterns,
                excludes,
                "error",
                &mut findings,
                &mut notes,
            );
            logs.push(DiagnosticLogFile {
                key: key.to_string(),
                label,
                path: path.to_string_lossy().to_string(),
                modified_at,
                size_bytes: size,
                content,
            });
        }
        if let Some(crash_path) = newest_crash_log(skse_dir) {
            if let Some((content, size, modified_at)) = read_log(&crash_path) {
                let name = crash_path
                    .file_name()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_else(|| "crash.log".to_string());
                findings.push(DiagnosticFinding {
                    source: "CrashLogger".to_string(),
                    severity: "error".to_string(),
                    message: tr(
                        format!("检测到游戏崩溃日志：{name}"),
                        format!("Game crash log detected: {name}"),
                    ),
                    line: None,
                });
                logs.push(DiagnosticLogFile {
                    key: "crash".to_string(),
                    label: tr(
                        format!("最近崩溃日志（{name}）"),
                        format!("Latest crash log ({name})"),
                    ),
                    path: crash_path.to_string_lossy().to_string(),
                    modified_at,
                    size_bytes: size,
                    content,
                });
            }
        }
    }

    if let Some(path) = &papyrus_path {
        if let Some((content, size, modified_at)) = read_log(path) {
            scan_log(
                "Papyrus.0.log",
                &content,
                PAPYRUS_PATTERNS,
                PAPYRUS_EXCLUDES,
                "error",
                &mut findings,
                &mut notes,
            );
            logs.push(DiagnosticLogFile {
                key: "papyrus".to_string(),
                label: tr(
                    "Papyrus 脚本日志（Papyrus.0.log）",
                    "Papyrus script log (Papyrus.0.log)",
                ),
                path: path.to_string_lossy().to_string(),
                modified_at,
                size_bytes: size,
                content,
            });
        }
    }
    if !papyrus_enabled {
        notes.push(tr(
            "Papyrus 日志未启用（实例 Skyrim.ini 中 [Papyrus] bEnableLogging=0）；可在错误中心开启后，下次运行游戏时记录脚本报错。",
            "Papyrus logging is disabled ([Papyrus] bEnableLogging=0 in the instance Skyrim.ini); enable it in the error center to record script errors on the next game run.",
        ));
    } else if papyrus_path.is_none() {
        notes.push(tr(
            "已启用 Papyrus 日志，但还没有找到 Papyrus.0.log（需要运行一次游戏后才会生成）。",
            "Papyrus logging is enabled, but Papyrus.0.log was not found yet (it is created after running the game once).",
        ));
    }

    if let Some(launch_path) = newest_launch_log(&dir) {
        if let Some((content, size, modified_at)) = read_log(&launch_path) {
            let name = launch_path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| "launch.log".to_string());
            scan_log(
                &name,
                &content,
                LAUNCH_PATTERNS,
                LAUNCH_EXCLUDES,
                "error",
                &mut findings,
                &mut notes,
            );
            logs.push(DiagnosticLogFile {
                key: "launch".to_string(),
                label: tr(
                    format!("最近启动日志（{name}）"),
                    format!("Latest launch log ({name})"),
                ),
                path: launch_path.to_string_lossy().to_string(),
                modified_at,
                size_bytes: size,
                content,
            });
        }
    }

    for (index, path) in game_error_logs(&dir).into_iter().take(3).enumerate() {
        let Some((content, size, modified_at)) = read_log(&path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "game-error.log".to_string());
        let (title, message) = parse_game_error(&content);
        let summary = if title.is_empty() && message.is_empty() {
            tr(
                "游戏运行期间检测到系统错误对话框（详见日志）",
                "A system error dialog was detected while the game was running (see the log for details)",
            )
        } else if message.is_empty() {
            title
        } else if title.is_empty() {
            message
        } else {
            format!("{title} — {message}")
        };
        findings.push(DiagnosticFinding {
            source: tr("系统弹窗", "System dialog"),
            severity: "error".to_string(),
            message: summary,
            line: None,
        });
        logs.push(DiagnosticLogFile {
            key: format!("game-error-{index}"),
            label: tr(
                format!("系统弹窗记录（{name}）"),
                format!("System dialog record ({name})"),
            ),
            path: path.to_string_lossy().to_string(),
            modified_at,
            size_bytes: size,
            content,
        });
    }

    // Show the most relevant findings first: system dialogs and crashes, then
    // SKSE/RaceMenu errors, then Papyrus script spam.
    let source_rank = |source: &str| match source {
        // Localized labels are matched in both languages so the ordering never
        // depends on the current interface language.
        "系统弹窗" | "System dialog" => 0,
        "CrashLogger" => 1,
        "skse64.log" => 2,
        "skee64.log" => 3,
        "Papyrus.0.log" => 5,
        _ => 4,
    };
    findings.sort_by_key(|finding| source_rank(&finding.source));

    Ok(ErrorCenterReport {
        instance_id: id.to_string(),
        generated_at: now_ms(),
        preflight,
        findings,
        logs,
        papyrus_enabled,
        notes,
    })
}

/// Copies the shared SKSE / Papyrus / crash logs into the instance directory
/// when a game session ends, so each instance keeps its own error history.
pub fn snapshot_game_logs(root: &Path, instance_id: &str, ended_at: i64) {
    let Some(docs) = documents_my_games_dir() else {
        return;
    };
    let skse_dir = docs.join("SKSE");
    if !skse_dir.is_dir() {
        return;
    }
    let logs_dir = root.join("instances").join(instance_id).join("logs");
    let stamp = chrono::DateTime::from_timestamp_millis(ended_at)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y%m%d-%H%M%S")
                .to_string()
        })
        .unwrap_or_else(|| ended_at.to_string());
    let dest = logs_dir.join(format!("skse-{stamp}"));
    if fs::create_dir_all(&dest).is_err() {
        return;
    }
    let mut copied = 0usize;
    for name in [
        "skse64.log",
        "skee64.log",
        "skse64_loader.log",
        "skse64_steam_loader.log",
    ] {
        let from = skse_dir.join(name);
        if from.is_file() && fs::copy(&from, dest.join(name)).is_ok() {
            copied += 1;
        }
    }
    if let Some(crash) = newest_crash_log(&skse_dir) {
        if let Some(name) = crash.file_name() {
            if fs::copy(&crash, dest.join(name)).is_ok() {
                copied += 1;
            }
        }
    }
    let papyrus = docs
        .join("Logs")
        .join("Script")
        .join("Papyrus.0.log");
    if papyrus.is_file() && fs::copy(&papyrus, dest.join("Papyrus.0.log")).is_ok() {
        copied += 1;
    }
    if copied == 0 {
        let _ = fs::remove_dir(&dest);
    }
    // Keep only the newest snapshots.
    if let Ok(entries) = fs::read_dir(&logs_dir) {
        let mut snapshots: Vec<PathBuf> = entries
            .flatten()
            .filter(|entry| entry.file_type().map(|ty| ty.is_dir()).unwrap_or(false))
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().starts_with("skse-"))
                    .unwrap_or(false)
            })
            .collect();
        snapshots.sort();
        if snapshots.len() > MAX_SNAPSHOTS {
            let overflow = snapshots.len() - MAX_SNAPSHOTS;
            for old in snapshots.into_iter().take(overflow) {
                let _ = fs::remove_dir_all(old);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skse_script_files() -> Vec<String> {
        let mut files = vec![
            "actor.pex".to_string(),
            "game.pex".to_string(),
            "utility.pex".to_string(),
            "objectreference.pex".to_string(),
            "form.pex".to_string(),
            "skse.pex".to_string(),
            "debug.pex".to_string(),
        ];
        for index in 0..50 {
            files.push(format!("script{index}.pex"));
        }
        files
    }

    #[test]
    fn flags_ae_skse_runtime_and_scripts_on_old_game() {
        let mods = vec![
            ModSnapshot {
                id: "m_rm".to_string(),
                name: "RaceMenu Special Edition v0-4-16-19080".to_string(),
                root_files: vec![],
                script_files: vec![],
                plugin_files: vec![],
            },
            ModSnapshot {
                id: "m_skse".to_string(),
                name: "Skyrim Script Extender (SKSE64) 2.3.1".to_string(),
                root_files: vec![
                    "skse64_loader.exe".to_string(),
                    "skse64_1_7_104.dll".to_string(),
                ],
                script_files: skse_script_files(),
                plugin_files: vec![],
            },
        ];
        let issues = analyze_mods(Some("1.5.97"), &mods, &[]);
        let runtime = issues
            .iter()
            .find(|issue| issue.id == "skse-runtime-m_skse")
            .expect("AE SKSE runtime mismatch should be flagged");
        assert_eq!(runtime.severity, "error");
        let scripts = issues
            .iter()
            .find(|issue| issue.id == "scripts-pack-m_skse")
            .expect("SKSE scripts pack should be flagged");
        assert_eq!(scripts.severity, "error");
        assert!(scripts.detail.contains("RaceMenu"));
        assert!(scripts.detail.contains("65"));
        // No false positives on the matching SE RaceMenu.
        assert!(!issues.iter().any(|issue| issue.id.contains("racemenu-ae")));
    }

    #[test]
    fn clean_setup_has_no_issues() {
        let mods = vec![ModSnapshot {
            id: "m_rm".to_string(),
            name: "RaceMenu Special Edition v0-4-16-19080".to_string(),
            root_files: vec![],
            script_files: vec![],
            plugin_files: vec![],
        }];
        let base_plugins = vec!["version-1-5-97-0.bin".to_string()];
        let issues = analyze_mods(Some("1.5.97"), &mods, &base_plugins);
        assert!(issues.is_empty(), "unexpected issues: {issues:?}");
    }

    #[test]
    fn flags_racemenu_ae_on_old_game_and_se_on_new_game() {
        let ae = vec![ModSnapshot {
            id: "m_ae".to_string(),
            name: "RaceMenu Anniversary Edition v0-5-0-0".to_string(),
            ..Default::default()
        }];
        let issues = analyze_mods(Some("1.5.97"), &ae, &[]);
        assert!(issues.iter().any(|issue| issue.id == "racemenu-ae-m_ae"));
        assert!(analyze_mods(Some("1.6.1170"), &ae, &[]).is_empty());

        let se = vec![ModSnapshot {
            id: "m_se".to_string(),
            name: "RaceMenu Special Edition v0-4-16-19080".to_string(),
            ..Default::default()
        }];
        let issues = analyze_mods(Some("1.6.1170"), &se, &[]);
        assert!(issues.iter().any(|issue| issue.id == "racemenu-se-m_se"));
    }

    #[test]
    fn warns_when_address_library_does_not_match_game_version() {
        let issues = analyze_mods(
            Some("1.5.97"),
            &[],
            &["versionlib-1-6-1170-0.bin".to_string()],
        );
        assert!(issues.iter().any(|issue| issue.id == "address-library-mismatch"));
        let ok = analyze_mods(
            Some("1.5.97"),
            &[],
            &[
                "versionlib-1-6-1170-0.bin".to_string(),
                "version-1-5-97-0.bin".to_string(),
            ],
        );
        assert!(!ok.iter().any(|issue| issue.id == "address-library-mismatch"));
    }

    #[test]
    fn scans_logs_and_ignores_known_noise() {
        let mut findings = Vec::new();
        let mut notes = Vec::new();
        let content = "RacePartDefaultGen::Accept - Could not bind default morphs ... Vertex mismatch\nplugin foo.dll failed to load\nall good\n";
        scan_log(
            "skee64.log",
            content,
            SKEE_PATTERNS,
            SKEE_EXCLUDES,
            "error",
            &mut findings,
            &mut notes,
        );
        assert_eq!(findings.len(), 1);
        assert!(findings[0].message.contains("failed to load"));
        assert_eq!(findings[0].line, Some(2));
    }

    #[test]
    fn parses_captured_dialog_logs() {
        let content = "Hua Skyrim Launcher - 游戏内错误弹窗记录\r\n检测时间：2026-12-28 10:25:00\r\n实例：i_x\r\n窗口标题：skee64.dll\r\n错误信息：\r\nREL/IDDB.h(157): failed to open address library file\r\n\r\n启动日志：launch.log\r\n提示：...\r\n";
        let (title, message) = parse_game_error(content);
        assert_eq!(title, "skee64.dll");
        assert_eq!(message, "REL/IDDB.h(157): failed to open address library file");
    }

    #[test]
    fn real_instance_preflight_and_error_center_when_requested() {
        let Ok(root) = std::env::var("HSL_TEST_REAL_ROOT") else {
            return;
        };
        let Ok(instance) = std::env::var("HSL_TEST_REAL_INSTANCE") else {
            return;
        };
        let store = Store::new(PathBuf::from(root));
        let report = preflight(&store, &instance).expect("preflight should succeed");
        println!(
            "PREFLIGHT game={:?} errors={} warnings={} issues={:?}",
            report.game_version,
            report.error_count,
            report.warning_count,
            report
                .issues
                .iter()
                .map(|issue| (&issue.id, &issue.severity, &issue.title))
                .collect::<Vec<_>>()
        );
        // The real instance is user data and may be fixed between runs, so
        // only require a coherent report instead of a specific issue.
        assert_eq!(report.instance_id, instance);
        assert_eq!(
            report.error_count + report.warning_count,
            report.issues.len()
        );
        let center = error_center(&store, &instance).expect("error center should succeed");
        println!(
            "CENTER findings={} logs={} papyrus_enabled={} notes={:?}",
            center.findings.len(),
            center.logs.len(),
            center.papyrus_enabled,
            center.notes
        );
        assert!(!center.logs.is_empty(), "logs should be listed");
        assert!(center
            .logs
            .iter()
            .any(|log| log.key == "skse64" || log.key == "launch"));
    }
}
