use std::fs;
use std::path::Path;

use crate::base::documents_my_games_dir;
use crate::error::{AppError, AppResult};
use crate::util::{read_text, write_bytes, write_text};

pub fn virtual_save_folder(instance_id: &str) -> String {
    format!("__HSL_{instance_id}__")
}

fn key_matches(line: &str, key: &str) -> bool {
    line.trim_start()
        .split('=')
        .next()
        .map(|k| k.trim().eq_ignore_ascii_case(key))
        .unwrap_or(false)
}

/// Makes sure the instance INI points the game's save folder at the virtual
/// per-instance directory while keeping every other INI setting intact.
pub fn ensure_save_path(ini_path: &Path, folder_name: &str) -> AppResult<()> {
    let mut lines: Vec<String> = if ini_path.is_file() {
        read_text(ini_path)?
            .lines()
            .map(|line| line.trim_end_matches('\r').to_string())
            .collect()
    } else {
        Vec::new()
    };

    let mut general_start: Option<usize> = None;
    let mut general_end = lines.len();
    for (index, line) in lines.iter().enumerate() {
        if line.trim().eq_ignore_ascii_case("[General]") {
            general_start = Some(index);
            for (next, candidate) in lines.iter().enumerate().skip(index + 1) {
                let trimmed = candidate.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    general_end = next;
                    break;
                }
            }
            break;
        }
    }

    let save_value = format!("sLocalSavePath=Saves\\{folder_name}\\");
    match general_start {
        Some(start) => {
            let mut save_index = None;
            let mut my_games_index = None;
            for (index, line) in lines
                .iter()
                .enumerate()
                .take(general_end)
                .skip(start + 1)
            {
                if key_matches(line, "sLocalSavePath") {
                    save_index = Some(index);
                } else if key_matches(line, "bUseMyGamesDirectory") {
                    my_games_index = Some(index);
                }
            }
            if let Some(index) = save_index {
                lines[index] = save_value;
            } else {
                lines.insert(general_end, save_value);
                general_end += 1;
            }
            if let Some(index) = my_games_index {
                lines[index] = "bUseMyGamesDirectory=1".to_string();
            } else {
                lines.insert(general_end, "bUseMyGamesDirectory=1".to_string());
            }
        }
        None => {
            if !lines.is_empty() && !lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[General]".to_string());
            lines.push("bUseMyGamesDirectory=1".to_string());
            lines.push(save_value);
        }
    }

    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    write_text(ini_path, &text)
}

/// Makes sure `[Archive] bInvalidateOlderFiles=1` is set in the instance INI.
///
/// Without archive invalidation the game may keep serving files packed in the
/// base BSAs instead of the loose files that USVFS maps into `Data` (translation
/// strings, `Interface\fontconfig.txt`, scripts, ...). The flag can be missing
/// or `0` when the INI was seeded from a user profile that never ran a mod
/// manager, so every launch enforces it while keeping every other setting.
pub fn ensure_loose_file_overrides(ini_path: &Path) -> AppResult<()> {
    if !ini_path.is_file() {
        return Ok(());
    }
    let mut lines: Vec<String> = read_text(ini_path)?
        .lines()
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    let mut section_start = None;
    for (index, line) in lines.iter().enumerate() {
        if line.trim().eq_ignore_ascii_case("[Archive]") {
            section_start = Some(index);
            break;
        }
    }
    let new_line = "bInvalidateOlderFiles=1".to_string();
    match section_start {
        Some(start) => {
            let mut end = lines.len();
            for (index, line) in lines.iter().enumerate().skip(start + 1) {
                let trimmed = line.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    end = index;
                    break;
                }
            }
            let mut key_index = None;
            for index in (start + 1)..end {
                if key_matches(&lines[index], "bInvalidateOlderFiles") {
                    key_index = Some(index);
                    break;
                }
            }
            if let Some(index) = key_index {
                lines[index] = new_line;
            } else {
                lines.insert(end, new_line);
            }
        }
        None => {
            if !lines.is_empty() && !lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[Archive]".to_string());
            lines.push(new_line);
        }
    }
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    write_text(ini_path, &text)
}

/// Seeds per-instance Skyrim.ini / SkyrimPrefs.ini from the user's current
/// configuration (or the base game defaults) and forces the isolated save path.
pub fn seed_config_files(instance_dir: &Path, base_root: &Path, instance_id: &str) -> AppResult<()> {
    let config_dir = instance_dir.join("config");
    fs::create_dir_all(&config_dir)?;
    let real_my_games = documents_my_games_dir();

    let ini_path = config_dir.join("Skyrim.ini");
    if !ini_path.is_file() {
        let mut content: Option<Vec<u8>> = None;
        if let Some(real) = &real_my_games {
            let candidate = real.join("Skyrim.ini");
            if candidate.is_file() {
                content = fs::read(candidate).ok();
            }
        }
        if content.is_none() {
            let fallback = base_root.join("Skyrim_Default.ini");
            if fallback.is_file() {
                content = fs::read(fallback).ok();
            }
        }
        write_bytes(&ini_path, content.as_deref().unwrap_or_default())?;
    }
    ensure_save_path(&ini_path, &virtual_save_folder(instance_id))?;
    ensure_loose_file_overrides(&ini_path)?;

    let prefs_path = config_dir.join("SkyrimPrefs.ini");
    if !prefs_path.is_file() {
        let mut content: Option<Vec<u8>> = None;
        if let Some(real) = &real_my_games {
            let candidate = real.join("SkyrimPrefs.ini");
            if candidate.is_file() {
                content = fs::read(candidate).ok();
            }
        }
        if content.is_none() {
            let fallback = base_root.join("High.ini");
            if fallback.is_file() {
                content = fs::read(fallback).ok();
            }
        }
        write_bytes(&prefs_path, content.as_deref().unwrap_or_default())?;
    }
    Ok(())
}

/// Returns whether `[Papyrus] bEnableLogging=1` is set in an INI file.
pub fn papyrus_logging_enabled(ini_path: &Path) -> bool {
    let Ok(text) = read_text(ini_path) else {
        return false;
    };
    let mut in_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_section = trimmed.eq_ignore_ascii_case("[Papyrus]");
            continue;
        }
        if in_section && key_matches(trimmed, "bEnableLogging") {
            return trimmed
                .split_once('=')
                .map(|(_, value)| {
                    let value = value.trim();
                    value == "1" || value.eq_ignore_ascii_case("true")
                })
                .unwrap_or(false);
        }
    }
    false
}

/// Turns Papyrus script logging on or off in an instance's Skyrim.ini while
/// keeping every other setting (including the isolated save path) intact.
pub fn set_papyrus_logging(ini_path: &Path, enabled: bool) -> AppResult<()> {
    if !ini_path.is_file() {
        return Err(AppError::msg(crate::tr!("找不到实例的 Skyrim.ini，请先启动一次游戏或重新打开实例")));
    }
    let mut lines: Vec<String> = read_text(ini_path)?
        .lines()
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    let new_line = format!("bEnableLogging={}", if enabled { 1 } else { 0 });
    let mut section_start = None;
    for (index, line) in lines.iter().enumerate() {
        if line.trim().eq_ignore_ascii_case("[Papyrus]") {
            section_start = Some(index);
            break;
        }
    }
    match section_start {
        Some(start) => {
            let mut end = lines.len();
            for (index, line) in lines.iter().enumerate().skip(start + 1) {
                let trimmed = line.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    end = index;
                    break;
                }
            }
            let mut key_index = None;
            for index in (start + 1)..end {
                if key_matches(&lines[index], "bEnableLogging") {
                    key_index = Some(index);
                    break;
                }
            }
            if let Some(index) = key_index {
                lines[index] = new_line;
            } else {
                lines.insert(end, new_line);
            }
        }
        None => {
            if !lines.is_empty() && !lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[Papyrus]".to_string());
            lines.push(new_line);
        }
    }
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    write_text(ini_path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_existing_general_section() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(
            &ini,
            "[Display]\r\nbFull Screen=1\r\n[General]\r\nsLanguage=ENGLISH\r\nsLocalSavePath=Saves\\\r\nbUseMyGamesDirectory=0\r\n[Audio]\r\nfMusicVolume=0.5\r\n",
        )
        .unwrap();
        ensure_save_path(&ini, "__HSL_i_test__").unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("sLocalSavePath=Saves\\__HSL_i_test__\\"));
        assert!(text.contains("bUseMyGamesDirectory=1"));
        assert!(!text.contains("bUseMyGamesDirectory=0"));
        assert!(text.contains("[Audio]\r\nfMusicVolume=0.5"));
        assert_eq!(text.matches("sLocalSavePath").count(), 1);
    }

    #[test]
    fn adds_general_section_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(&ini, "[Display]\r\nbFull Screen=1\r\n").unwrap();
        ensure_save_path(&ini, "__HSL_i_test__").unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("[General]\r\nbUseMyGamesDirectory=1\r\nsLocalSavePath=Saves\\__HSL_i_test__\\"));
    }

    #[test]
    fn toggles_papyrus_logging_and_keeps_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(
            &ini,
            "[General]\r\nsLocalSavePath=Saves\\__HSL_i_test__\\\r\n[Papyrus]\r\nbEnableLogging=0\r\nbEnableTrace=0\r\nfPostLoadUpdateTimeMS=500.0\r\n[Audio]\r\nfMusicVolume=0.5\r\n",
        )
        .unwrap();
        assert!(!papyrus_logging_enabled(&ini));
        set_papyrus_logging(&ini, true).unwrap();
        assert!(papyrus_logging_enabled(&ini));
        let text = read_text(&ini).unwrap();
        assert!(text.contains("bEnableLogging=1"));
        assert!(text.contains("sLocalSavePath=Saves\\__HSL_i_test__\\"));
        assert!(text.contains("fMusicVolume=0.5"));
        assert_eq!(text.matches("bEnableLogging").count(), 1);
        set_papyrus_logging(&ini, false).unwrap();
        assert!(!papyrus_logging_enabled(&ini));
    }

    #[test]
    fn adds_papyrus_section_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(&ini, "[Display]\r\nbFull Screen=1\r\n").unwrap();
        set_papyrus_logging(&ini, true).unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("[Papyrus]\r\nbEnableLogging=1"));
        assert!(papyrus_logging_enabled(&ini));
    }

    #[test]
    fn enables_loose_file_overrides_inside_existing_archive_section() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(
            &ini,
            "[General]\r\nsLanguage=ENGLISH\r\n[Archive]\r\nsResourceArchiveList=Skyrim - Interface.bsa\r\nbInvalidateOlderFiles=0\r\n[Audio]\r\nfMusicVolume=0.5\r\n",
        )
        .unwrap();
        ensure_loose_file_overrides(&ini).unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("[Archive]\r\nsResourceArchiveList=Skyrim - Interface.bsa\r\nbInvalidateOlderFiles=1\r\n[Audio]"));
        assert_eq!(text.matches("bInvalidateOlderFiles").count(), 1);
        assert!(!text.contains("bInvalidateOlderFiles=0"));
        assert!(text.contains("fMusicVolume=0.5"));
    }

    #[test]
    fn appends_loose_file_override_to_archive_section_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(
            &ini,
            "[Archive]\r\nsResourceArchiveList=Skyrim - Interface.bsa\r\n[Audio]\r\nfMusicVolume=0.5\r\n",
        )
        .unwrap();
        ensure_loose_file_overrides(&ini).unwrap();
        ensure_loose_file_overrides(&ini).unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("sResourceArchiveList=Skyrim - Interface.bsa\r\nbInvalidateOlderFiles=1\r\n[Audio]"));
        assert_eq!(text.matches("bInvalidateOlderFiles").count(), 1);
    }

    #[test]
    fn adds_archive_section_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let ini = dir.path().join("Skyrim.ini");
        write_text(&ini, "[General]\r\nsLocalSavePath=Saves\\__HSL_i_test__\\\r\n").unwrap();
        ensure_loose_file_overrides(&ini).unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("[Archive]\r\nbInvalidateOlderFiles=1"));
        assert!(text.contains("sLocalSavePath=Saves\\__HSL_i_test__\\"));
    }
}
