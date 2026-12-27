use std::fs;
use std::path::Path;

use crate::base::documents_my_games_dir;
use crate::error::AppResult;
use crate::util::{read_text, write_bytes, write_text};

pub fn virtual_save_folder(instance_id: &str) -> String {
    format!("__HUA_{instance_id}__")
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
        ensure_save_path(&ini, "__HUA_i_test__").unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("sLocalSavePath=Saves\\__HUA_i_test__\\"));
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
        ensure_save_path(&ini, "__HUA_i_test__").unwrap();
        let text = read_text(&ini).unwrap();
        assert!(text.contains("[General]\r\nbUseMyGamesDirectory=1\r\nsLocalSavePath=Saves\\__HUA_i_test__\\"));
    }
}
