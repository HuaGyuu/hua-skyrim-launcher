use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::collections::HashSet;

use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ResultExt};
use crate::model::{
    BackupEntry, SaveDetail, SaveEntry, SaveGameDate, SaveMiscStat, SavePluginComparison,
};
use crate::util::{file_modified_ms, now_ms};

/// Metadata file written inside every backup folder. It carries the user
/// facing name and is never counted as a save file.
const BACKUP_META_FILE: &str = ".hsl-backup.json";
const BACKUP_NAME_MAX: usize = 80;
const SAVE_MAGIC: &[u8; 13] = b"TESV_SAVEGAME";
const SAVE_COVER_MAX_SIDE: u32 = 1024;
const SAVE_HEADER_MAX: usize = 64 * 1024;
const SAVE_BODY_MAX: usize = 256 * 1024 * 1024;
const SAVE_STRING_MAX: usize = 2048;

pub fn saves_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("saves")
}

fn checked_save_path(instance_dir: &Path, file_name: &str) -> AppResult<PathBuf> {
    let path = Path::new(file_name);
    let mut components = path.components();
    let single_normal = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none();
    let is_ess = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("ess"))
        .unwrap_or(false);
    if !single_normal
        || !is_ess
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name == "."
        || file_name == ".."
    {
        return Err(AppError::msg(crate::tr!("无效的存档文件名")));
    }
    let target = saves_dir(instance_dir).join(file_name);
    if !target.is_file() {
        return Err(AppError::msg(crate::tr!("存档不存在，可能已经被删除或移动")));
    }
    Ok(target)
}

/// Checks that the named save exists and can safely be deleted. Only a bare
/// `.ess` file name inside this instance's saves folder is accepted.
pub fn validate_save_for_delete(instance_dir: &Path, file_name: &str) -> AppResult<()> {
    checked_save_path(instance_dir, file_name).map(|_| ())
}

/// Deletes one `.ess` save together with its optional `.skse` co-save.
pub fn delete_save(instance_dir: &Path, file_name: &str) -> AppResult<()> {
    let target = checked_save_path(instance_dir, file_name)?;
    fs::remove_file(&target).with_context(|| {
        crate::tr!("无法删除存档 {}", target.display())
    })?;
    let co_save = target.with_extension("skse");
    if co_save.is_file() {
        fs::remove_file(&co_save).with_context(|| {
            crate::tr!("无法删除存档共存档 {}", co_save.display())
        })?;
    }
    Ok(())
}

fn missing_cover() -> AppError {
    AppError::msg(crate::tr!("这个存档没有可用的封面图"))
}

fn rgba_to_rgb(pixels: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((pixels.len() / 4) * 3);
    for chunk in pixels.chunks_exact(4) {
        rgb.extend_from_slice(&chunk[..3]);
    }
    rgb
}

/// 游戏读档界面会把存档截图提亮后再显示（实测约为 `0.85 × 原值 + 12.6`）。
/// 直接展示存档里的原始像素会显得偏暗，这里按同样的曲线校正，让启动器与游戏内观感一致。
fn match_ingame_cover_tone(rgb: &mut [u8]) {
    for value in rgb {
        *value = (f32::from(*value) * 0.85 + 12.6).round().clamp(0.0, 255.0) as u8;
    }
}

fn encode_cover_png(width: u32, height: u32, rgb: &[u8]) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    {
        let mut writer = encoder
            .write_header()
            .map_err(|_| AppError::msg(crate::tr!("无法生成存档封面")))?;
        writer
            .write_image_data(rgb)
            .map_err(|_| AppError::msg(crate::tr!("无法生成存档封面")))?;
        writer
            .finish()
            .map_err(|_| AppError::msg(crate::tr!("无法生成存档封面")))?;
    }
    Ok(out)
}

/// Reads the screenshot embedded in a Skyrim `.ess` save header (raw RGBA
/// pixels, usually 320x192) and re-encodes it as PNG bytes.
pub fn read_save_cover(instance_dir: &Path, file_name: &str) -> AppResult<Vec<u8>> {
    let path = checked_save_path(instance_dir, file_name)?;
    let mut file = fs::File::open(&path)
        .with_context(|| crate::tr!("无法读取存档 {}", path.display()))?;
    let file_len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let mut magic = [0u8; 13];
    file.read_exact(&mut magic).map_err(|_| missing_cover())?;
    if &magic != SAVE_MAGIC {
        return Err(missing_cover());
    }
    let mut size_buf = [0u8; 4];
    file.read_exact(&mut size_buf).map_err(|_| missing_cover())?;
    let header_size = u64::from(u32::from_le_bytes(size_buf));
    // Layout: 13-byte magic, 4-byte header size, header, then screenshot
    // width, height and type (the final 10 bytes of the header).
    let Some(meta_offset) = 17u64
        .checked_add(header_size)
        .and_then(|end| end.checked_sub(10))
    else {
        return Err(missing_cover());
    };
    if meta_offset.saturating_add(10) > file_len {
        return Err(missing_cover());
    }
    file.seek(SeekFrom::Start(meta_offset))
        .map_err(|_| missing_cover())?;
    let mut meta = [0u8; 10];
    file.read_exact(&mut meta).map_err(|_| missing_cover())?;
    let width = u32::from_le_bytes([meta[0], meta[1], meta[2], meta[3]]);
    let height = u32::from_le_bytes([meta[4], meta[5], meta[6], meta[7]]);
    if width == 0 || height == 0 || width > SAVE_COVER_MAX_SIDE || height > SAVE_COVER_MAX_SIDE {
        return Err(missing_cover());
    }
    let pixel_len = width as usize * height as usize * 4;
    let mut pixels = vec![0u8; pixel_len];
    file.read_exact(&mut pixels).map_err(|_| missing_cover())?;
    let mut rgb = rgba_to_rgb(&pixels);
    match_ingame_cover_tone(&mut rgb);
    encode_cover_png(width, height, &rgb)
}

fn save_parse_error() -> AppError {
    AppError::msg(crate::tr!("无法解析这个存档"))
}

struct SaveReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> SaveReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, len: usize) -> AppResult<&'a [u8]> {
        let end = self.pos.checked_add(len).ok_or_else(save_parse_error)?;
        let slice = self.bytes.get(self.pos..end).ok_or_else(save_parse_error)?;
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self) -> AppResult<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> AppResult<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> AppResult<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> AppResult<i32> {
        Ok(self.u32()? as i32)
    }

    fn f32(&mut self) -> AppResult<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    /// Bethesda's variable-size integer: the low two bits of the first byte
    /// select 1–4 total bytes, and the remaining bits hold the value.
    fn vsval(&mut self) -> AppResult<u32> {
        let first = self.u8()?;
        let mut value = u32::from(first >> 2);
        match first & 0x03 {
            0 => {}
            1 => value |= u32::from(self.u8()?) << 6,
            2 => {
                let second = self.u8()?;
                let third = self.u8()?;
                value |= u32::from(second) << 6 | u32::from(third) << 14;
            }
            _ => {
                let second = self.u8()?;
                let third = self.u8()?;
                let fourth = self.u8()?;
                value |= u32::from(second) << 6
                    | u32::from(third) << 14
                    | u32::from(fourth) << 22;
            }
        }
        Ok(value)
    }

    /// Length-prefixed (u16) UTF-8 string.
    fn wstring(&mut self) -> AppResult<String> {
        let len = self.u16()? as usize;
        if len > SAVE_STRING_MAX {
            return Err(save_parse_error());
        }
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
}

struct SaveHeaderFields {
    player_name: String,
    player_level: u32,
    player_location: String,
    race: String,
    sex: u16,
    current_xp: f32,
    level_up_xp: f32,
    save_number: u32,
    written_at: Option<i64>,
    screenshot_width: u32,
    screenshot_height: u32,
    compression_type: u16,
    header_end: usize,
}

fn filetime_to_unix_ms(filetime: u64) -> Option<i64> {
    // Windows FILETIME counts 100ns ticks since 1601-01-01 UTC.
    const WINDOWS_TO_UNIX_100NS: i128 = 116_444_736_000_000_000;
    let ticks = i128::from(filetime) - WINDOWS_TO_UNIX_100NS;
    if ticks <= 0 {
        return None;
    }
    i64::try_from(ticks / 10_000).ok()
}

fn parse_save_header(bytes: &[u8]) -> AppResult<SaveHeaderFields> {
    let mut reader = SaveReader::new(bytes);
    if reader.take(13)? != SAVE_MAGIC {
        return Err(save_parse_error());
    }
    let header_size = reader.u32()? as usize;
    if header_size < 10 || header_size > SAVE_HEADER_MAX {
        return Err(save_parse_error());
    }
    let header_end = 17usize
        .checked_add(header_size)
        .ok_or_else(save_parse_error)?;
    let meta_start = header_end - 10;
    let meta = bytes
        .get(meta_start..header_end)
        .ok_or_else(save_parse_error)?;
    let screenshot_width = u32::from_le_bytes([meta[0], meta[1], meta[2], meta[3]]);
    let screenshot_height = u32::from_le_bytes([meta[4], meta[5], meta[6], meta[7]]);
    let compression_type = u16::from_le_bytes([meta[8], meta[9]]);
    let version = reader.u32()?;
    // 12 is the Special Edition save format. Older Legendary Edition saves
    // use a different header and screenshot layout.
    if version != 12 {
        return Err(save_parse_error());
    }
    let save_number = reader.u32()?;
    let player_name = reader.wstring()?;
    let player_level = reader.u32()?;
    let player_location = reader.wstring()?;
    reader.wstring()?;
    let race = reader.wstring()?;
    let sex = reader.u16()?;
    let current_xp = reader.f32()?;
    let level_up_xp = reader.f32()?;
    let filetime_low = u64::from(reader.u32()?);
    let filetime_high = u64::from(reader.u32()?);
    if reader.pos > meta_start {
        return Err(save_parse_error());
    }
    if screenshot_width == 0
        || screenshot_height == 0
        || screenshot_width > SAVE_COVER_MAX_SIDE
        || screenshot_height > SAVE_COVER_MAX_SIDE
    {
        return Err(save_parse_error());
    }
    Ok(SaveHeaderFields {
        player_name,
        player_level,
        player_location,
        race,
        sex,
        current_xp: if current_xp.is_finite() { current_xp } else { 0.0 },
        level_up_xp: if level_up_xp.is_finite() { level_up_xp } else { 0.0 },
        save_number,
        written_at: filetime_to_unix_ms((filetime_high << 32) | filetime_low),
        screenshot_width,
        screenshot_height,
        compression_type,
        header_end,
    })
}

fn is_plugin_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".esm") || lower.ends_with(".esp") || lower.ends_with(".esl")
}

struct SaveBodyInfo {
    plugins: Vec<String>,
    light: Vec<String>,
    game_date: Option<SaveGameDate>,
    misc_stats: Option<Vec<SaveMiscStat>>,
}

// FormIDs of the Skyrim.esm global variables that hold the in-game calendar.
const GLOBAL_GAME_YEAR: u32 = 0x35;
const GLOBAL_GAME_MONTH: u32 = 0x36;
const GLOBAL_GAME_DAY: u32 = 0x37;
const GLOBAL_GAME_HOUR: u32 = 0x38;

fn read_global_date(data: &[u8]) -> Option<SaveGameDate> {
    let mut reader = SaveReader::new(data);
    let count = reader.vsval().ok()? as usize;
    // Each entry is a 3-byte RefID plus a 4-byte float. Reject counts that
    // cannot possibly fit before iterating.
    if count > data.len() / 7 + 1 {
        return None;
    }
    let (mut year, mut month, mut day, mut hour) = (None, None, None, None);
    for _ in 0..count {
        let b0 = reader.u8().ok()?;
        let b1 = reader.u8().ok()?;
        let b2 = reader.u8().ok()?;
        let form_id = (u32::from(b0 & 0x3F) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        let value = reader.f32().ok()?;
        // Only Skyrim.esm's own globals (RefID type 1) are the calendar;
        // other plugins can define unrelated globals with the same low ID.
        if b0 >> 6 != 1 {
            continue;
        }
        match form_id {
            GLOBAL_GAME_YEAR => year = Some(value),
            GLOBAL_GAME_MONTH => month = Some(value),
            GLOBAL_GAME_DAY => day = Some(value),
            GLOBAL_GAME_HOUR => hour = Some(value),
            _ => {}
        }
    }
    let (year, month, day, hour) = (year?, month?, day?, hour?);
    if !year.is_finite() || !month.is_finite() || !day.is_finite() || !hour.is_finite() {
        return None;
    }
    let (year, month, day) = (year.round(), month.round(), day.round());
    if !(1.0..=100_000.0).contains(&year)
        || !(0.0..=11.0).contains(&month)
        || !(1.0..=31.0).contains(&day)
    {
        return None;
    }
    Some(SaveGameDate {
        year: year as u32,
        month: month as u32,
        day: day as u32,
        minute_of_day: ((hour.rem_euclid(24.0) * 60.0).round() as u32) % 1440,
    })
}

fn read_misc_stats(data: &[u8]) -> Option<Vec<SaveMiscStat>> {
    let mut reader = SaveReader::new(data);
    let count = reader.u32().ok()? as usize;
    // Each entry is at least a 2-byte string length, a category byte and a
    // 4-byte int value. Reject impossible counts before allocating.
    if count > data.len() / 7 + 1 {
        return None;
    }
    let mut stats = Vec::with_capacity(count.min(512));
    for _ in 0..count {
        let name = reader.wstring().ok()?;
        let category = reader.u8().ok()?;
        let value = reader.i32().ok()?;
        if !name.is_empty() {
            stats.push(SaveMiscStat {
                name,
                category,
                value,
            });
        }
    }
    Some(stats)
}

/// The file location table follows the plugin lists. Its Global Data table 1
/// holds a type-0 block (Misc Stats) and a type-3 block (global variables).
fn read_table1_extras(
    body: &[u8],
    plugin_info_end: usize,
) -> Option<(Option<SaveGameDate>, Option<Vec<SaveMiscStat>>)> {
    if plugin_info_end > body.len() {
        return None;
    }
    let mut reader = SaveReader::new(body);
    reader.pos = plugin_info_end;
    let mut global1_count = 0u32;
    for index in 0..10 {
        let value = reader.u32().ok()?;
        if index == 6 {
            global1_count = value;
        }
    }
    if global1_count > 64 {
        return None;
    }
    reader.take(60).ok()?;
    let mut date = None;
    let mut misc_stats = None;
    for _ in 0..global1_count {
        let block_type = reader.u32().ok()?;
        let len = reader.u32().ok()? as usize;
        let data = reader.take(len).ok()?;
        match block_type {
            0 => misc_stats = read_misc_stats(data),
            3 => date = read_global_date(data),
            _ => {}
        }
    }
    Some((date, misc_stats))
}

/// Decodes the save body and reads the plugin lists at its start plus the
/// in-game calendar from its Global Variables. Returns `None` when the body
/// uses an unknown compression or is truncated; the character header is still
/// usable in that case.
fn read_save_body(bytes: &[u8], header: &SaveHeaderFields) -> Option<SaveBodyInfo> {
    let pixel_len = (header.screenshot_width as usize)
        .checked_mul(header.screenshot_height as usize)?
        .checked_mul(4)?;
    let tail = bytes.get(header.header_end..)?.get(pixel_len..)?;
    let mut reader = SaveReader::new(tail);
    let uncompressed_len = reader.u32().ok()? as usize;
    let compressed_len = reader.u32().ok()? as usize;
    if uncompressed_len > SAVE_BODY_MAX {
        return None;
    }
    let body = match header.compression_type {
        0 => tail.get(8..)?.to_vec(),
        2 => {
            let end = 8usize.checked_add(compressed_len)?;
            let compressed = tail.get(8..end)?;
            lz4_flex::block::decompress(compressed, uncompressed_len).ok()?
        }
        _ => return None,
    };
    let mut body_reader = SaveReader::new(&body);
    let _form_version = body_reader.u8().ok()?;
    let plugin_info_size = body_reader.u32().ok()? as usize;
    let plugin_count = body_reader.u8().ok()? as usize;
    let mut plugins = Vec::with_capacity(plugin_count);
    for _ in 0..plugin_count {
        plugins.push(body_reader.wstring().ok()?);
    }
    // SE stores ESL plugins in a separate u16-counted list after the regular
    // plugins. Only accept it when every entry looks like a plugin name.
    let mut light = Vec::new();
    if let Ok(light_count) = body_reader.u16() {
        let mut parsed = Vec::with_capacity(light_count as usize);
        let mut valid = true;
        for _ in 0..light_count {
            match body_reader.wstring() {
                Ok(name) if is_plugin_name(&name) => parsed.push(name),
                _ => {
                    valid = false;
                    break;
                }
            }
        }
        if valid {
            light = parsed;
        }
    }
    let consumed_end = body_reader.pos;
    let declared_end = 5usize.checked_add(plugin_info_size)?;
    let extras = read_table1_extras(&body, declared_end).or_else(|| {
        if consumed_end != declared_end {
            read_table1_extras(&body, consumed_end)
        } else {
            None
        }
    });
    let (game_date, misc_stats) = extras.unwrap_or((None, None));
    Some(SaveBodyInfo {
        plugins,
        light,
        game_date,
        misc_stats,
    })
}

fn compare_saved_plugins(
    active: &[String],
    saved_regular: Vec<String>,
    saved_light: Vec<String>,
) -> SavePluginComparison {
    let saved_count = saved_regular.len();
    let saved_light_count = saved_light.len();
    let saved: Vec<String> = saved_regular.into_iter().chain(saved_light).collect();
    let active_lower: HashSet<String> = active
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let saved_lower: HashSet<String> = saved
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let missing = saved
        .iter()
        .filter(|name| !active_lower.contains(&name.to_ascii_lowercase()))
        .cloned()
        .collect();
    let added_count = active
        .iter()
        .filter(|name| !saved_lower.contains(&name.to_ascii_lowercase()))
        .count();
    SavePluginComparison {
        saved_count,
        saved_light_count,
        active_count: active.len(),
        saved_plugins: saved,
        missing,
        added_count,
    }
}

/// Reads the character header of a save and compares the plugins recorded in
/// it with the instance's active plugin list. Only reads the file.
pub fn read_save_detail(
    instance_dir: &Path,
    file_name: &str,
    active_plugins: &[String],
) -> AppResult<SaveDetail> {
    let path = checked_save_path(instance_dir, file_name)?;
    let metadata =
        fs::metadata(&path).with_context(|| crate::tr!("无法读取存档 {}", path.display()))?;
    let bytes =
        fs::read(&path).with_context(|| crate::tr!("无法读取存档 {}", path.display()))?;
    let header = parse_save_header(&bytes)?;
    let (plugins, game_date, misc_stats) = match read_save_body(&bytes, &header) {
        Some(info) => (
            Some(compare_saved_plugins(active_plugins, info.plugins, info.light)),
            info.game_date,
            info.misc_stats,
        ),
        None => (None, None, None),
    };
    Ok(SaveDetail {
        file_name: file_name.to_string(),
        modified_at: file_modified_ms(&metadata),
        size_bytes: metadata.len(),
        has_co_save: path.with_extension("skse").is_file(),
        player_name: header.player_name,
        player_level: header.player_level,
        player_location: header.player_location,
        game_date,
        misc_stats,
        race: header.race,
        sex: header.sex,
        current_xp: header.current_xp,
        level_up_xp: header.level_up_xp,
        save_number: header.save_number,
        written_at: header.written_at,
        plugins,
        cover: None,
    })
}

pub fn backups_dir(instance_dir: &Path) -> PathBuf {
    instance_dir.join("backups").join("saves")
}

pub fn list_saves(instance_dir: &Path) -> Vec<SaveEntry> {
    let dir = saves_dir(instance_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut saves = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_ess = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("ess"))
            .unwrap_or(false);
        if !is_ess {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let co_save = path.with_extension("skse");
        saves.push(SaveEntry {
            file_name: entry.file_name().to_string_lossy().to_string(),
            modified_at: file_modified_ms(&metadata),
            size_bytes: metadata.len(),
            has_co_save: co_save.is_file(),
        });
    }
    saves.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then_with(|| a.file_name.cmp(&b.file_name)));
    saves
}

fn count_save_files(instance_dir: &Path) -> usize {
    list_saves(instance_dir).len()
}

fn unique_backup_id(dir: &Path, stamp: &str, kind: &str) -> String {
    let base = format!("{stamp}-{kind}");
    if !dir.join(&base).exists() {
        return base;
    }
    for suffix in 2..1000 {
        let candidate = format!("{base}-{suffix}");
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{base}-{}", now_ms())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupMeta {
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    created_at: i64,
}

fn read_backup_meta(backup_dir: &Path) -> Option<BackupMeta> {
    let text = fs::read_to_string(backup_dir.join(BACKUP_META_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_backup_meta(backup_dir: &Path, meta: &BackupMeta) -> AppResult<()> {
    let path = backup_dir.join(BACKUP_META_FILE);
    let bytes = serde_json::to_vec_pretty(meta)?;
    fs::write(&path, bytes).with_context(|| crate::tr!("无法写入备份信息"))?;
    Ok(())
}

fn kind_from_id(name: &str) -> &'static str {
    if name.ends_with("-auto") {
        "auto"
    } else {
        "manual"
    }
}

fn backup_entry_from_dir(dir: &Path, name: &str) -> BackupEntry {
    let path = dir.join(name);
    let dir_metadata = fs::metadata(&path).ok();
    let stored = read_backup_meta(&path);
    // Older backups have no metadata: fall back to the id suffix and the
    // directory timestamp so they keep listing normally.
    let kind = stored
        .as_ref()
        .map(|meta| meta.kind.as_str())
        .filter(|kind| *kind == "auto" || *kind == "manual")
        .map(str::to_string)
        .unwrap_or_else(|| kind_from_id(name).to_string());
    let created_at = stored
        .as_ref()
        .map(|meta| meta.created_at)
        .filter(|created_at| *created_at > 0)
        .or_else(|| dir_metadata.as_ref().map(|meta| file_modified_ms(meta)))
        .unwrap_or(0);
    let label = stored.map(|meta| meta.name).unwrap_or_default();
    let mut file_count = 0usize;
    let mut size_bytes = 0u64;
    if let Ok(entries) = fs::read_dir(&path) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy() == BACKUP_META_FILE {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    file_count += 1;
                    size_bytes = size_bytes.saturating_add(meta.len());
                }
            }
        }
    }
    BackupEntry {
        id: name.to_string(),
        name: label,
        created_at,
        kind,
        file_count,
        size_bytes,
    }
}

pub fn list_backups(instance_dir: &Path) -> Vec<BackupEntry> {
    let dir = backups_dir(instance_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut backups = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        backups.push(backup_entry_from_dir(&dir, &name));
    }
    backups.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    backups
}

fn prune_auto_backups(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut auto: Vec<BackupEntry> = entries
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            backup_entry_from_dir(dir, &name)
        })
        .filter(|entry| entry.kind == "auto")
        .collect();
    auto.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    for entry in auto.into_iter().skip(keep.max(1)) {
        let _ = fs::remove_dir_all(dir.join(&entry.id));
    }
}

pub fn backup_saves(
    instance_dir: &Path,
    kind: &str,
    keep_auto: usize,
) -> AppResult<Option<BackupEntry>> {
    let kind = if kind == "auto" { "auto" } else { "manual" };
    let source = saves_dir(instance_dir);
    if !source.is_dir() {
        return Ok(None);
    }
    let files: Vec<_> = fs::read_dir(&source)
        .with_context(|| {
            crate::tr!("无法读取存档目录 {}", source.display())
        })?
        .flatten()
        .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect();
    if files.is_empty() {
        return Ok(None);
    }

    let backups = backups_dir(instance_dir);
    fs::create_dir_all(&backups).with_context(|| crate::tr!("无法创建备份目录"))?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let id = unique_backup_id(&backups, &stamp, kind);
    let target = backups.join(&id);
    fs::create_dir_all(&target)?;
    for file in &files {
        let name = file
            .file_name()
            .ok_or_else(|| AppError::msg(crate::tr!("存档文件名无效")))?;
        fs::copy(file, target.join(name)).with_context(|| {
            crate::tr!("无法备份存档 {}", file.display())
        })?;
    }
    let meta = BackupMeta {
        name: String::new(),
        kind: kind.to_string(),
        created_at: now_ms(),
    };
    write_backup_meta(&target, &meta)?;
    if kind == "auto" {
        prune_auto_backups(&backups, keep_auto);
    }
    Ok(Some(backup_entry_from_dir(&backups, &id)))
}

/// Rejects anything that is not a direct child directory of `backups/saves`.
fn backup_dir_checked(instance_dir: &Path, backup_id: &str) -> AppResult<PathBuf> {
    let path = Path::new(backup_id);
    let mut components = path.components();
    let single_normal = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none();
    if backup_id.is_empty()
        || !single_normal
        || backup_id.contains('/')
        || backup_id.contains('\\')
        || backup_id == "."
        || backup_id == ".."
        || backup_id == BACKUP_META_FILE
    {
        return Err(AppError::msg(crate::tr!("无效的备份标识")));
    }
    let target = backups_dir(instance_dir).join(backup_id);
    if !target.is_dir() {
        return Err(AppError::msg(crate::tr!("备份不存在，可能已经被删除")));
    }
    Ok(target)
}

/// Renames one backup. An empty (or whitespace-only) name restores the default
/// label that the frontend derives from the kind and creation time.
pub fn rename_backup(instance_dir: &Path, backup_id: &str, name: &str) -> AppResult<()> {
    let target = backup_dir_checked(instance_dir, backup_id)?;
    let trimmed = name.trim();
    if trimmed.chars().count() > BACKUP_NAME_MAX {
        return Err(AppError::msg(crate::tr!("备份名称不能超过 80 个字符")));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::msg(crate::tr!("备份名称中包含不可见的控制字符")));
    }
    let stored = read_backup_meta(&target);
    let kind = stored
        .as_ref()
        .map(|meta| meta.kind.as_str())
        .filter(|kind| *kind == "auto" || *kind == "manual")
        .map(str::to_string)
        .unwrap_or_else(|| kind_from_id(backup_id).to_string());
    let created_at = stored
        .as_ref()
        .map(|meta| meta.created_at)
        .filter(|created_at| *created_at > 0)
        .or_else(|| fs::metadata(&target).ok().map(|meta| file_modified_ms(&meta)))
        .unwrap_or_else(now_ms);
    write_backup_meta(
        &target,
        &BackupMeta {
            name: trimmed.to_string(),
            kind,
            created_at,
        },
    )
}

pub fn delete_backup(instance_dir: &Path, backup_id: &str) -> AppResult<()> {
    let target = backup_dir_checked(instance_dir, backup_id)?;
    fs::remove_dir_all(&target).with_context(|| crate::tr!("无法删除备份 {}", backup_id))
}

/// Replaces the whole saves folder with the contents of one backup, so saves
/// made after the backup are dropped instead of being merged.
pub fn restore_backup(instance_dir: &Path, backup_id: &str) -> AppResult<usize> {
    let source = backup_dir_checked(instance_dir, backup_id)?;
    let temp = instance_dir.join(format!(".saves-restore-{}", now_ms()));
    if temp.exists() {
        fs::remove_dir_all(&temp)
            .with_context(|| crate::tr!("无法删除临时恢复目录 {}", temp.display()))?;
    }
    fs::create_dir_all(&temp)
        .with_context(|| crate::tr!("无法创建临时恢复目录 {}", temp.display()))?;
    let mut restored = 0usize;
    let entries = fs::read_dir(&source)
        .with_context(|| crate::tr!("无法读取备份目录 {}", source.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path
            .file_name()
            .map(|name| name.to_string_lossy() == BACKUP_META_FILE)
            .unwrap_or(false)
        {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        fs::copy(&path, temp.join(name))
            .with_context(|| crate::tr!("无法恢复备份 {}", backup_id))?;
        restored += 1;
    }
    let saves = saves_dir(instance_dir);
    if saves.exists() {
        fs::remove_dir_all(&saves)
            .with_context(|| crate::tr!("无法删除存档目录 {}", saves.display()))?;
    }
    fs::rename(&temp, &saves).with_context(|| crate::tr!("无法恢复备份 {}", backup_id))?;
    Ok(restored)
}

/// Deletes every `.ess` save (including orphan `.skse` co-saves) of an
/// instance and returns the number of removed `.ess` files. Backups stay.
pub fn delete_all_saves(instance_dir: &Path) -> AppResult<usize> {
    let dir = saves_dir(instance_dir);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(0);
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .unwrap_or_default();
        let is_ess = extension == "ess";
        if !is_ess && extension != "skse" {
            continue;
        }
        fs::remove_file(&path).with_context(|| crate::tr!("无法删除存档 {}", path.display()))?;
        if is_ess {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn count_saves(instance_dir: &Path) -> usize {
    count_save_files(instance_dir)
}

pub fn steam_cloud_saves_dir() -> Option<PathBuf> {
    crate::base::documents_my_games_dir().map(|dir| dir.join("Saves"))
}

fn save_files_for(dir: &Path) -> AppResult<Vec<PathBuf>> {
    let mut files = Vec::new();
    if !dir.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(dir)
        .with_context(|| {
            crate::tr!("无法读取存档目录 {}", dir.display())
        })?
    {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let is_ess = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("ess"))
            .unwrap_or(false);
        if is_ess {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Copies one .ess save and its optional .skse co-save into the target folder.
/// Returns false when the save already exists and overwrite is disabled.
fn copy_ess_with_cosave(ess: &Path, target: &Path, overwrite: bool) -> AppResult<bool> {
    let name = ess
        .file_name()
        .ok_or_else(|| AppError::msg(crate::tr!("存档文件名无效")))?;
    let destination = target.join(name);
    if destination.exists() && !overwrite {
        return Ok(false);
    }
    fs::copy(ess, &destination).with_context(|| {
        crate::tr!("无法复制存档 {}", ess.display())
    })?;
    let co_save = ess.with_extension("skse");
    if co_save.is_file() {
        if let Some(co_name) = co_save.file_name() {
            let co_destination = target.join(co_name);
            if overwrite || !co_destination.exists() {
                fs::copy(&co_save, &co_destination)
                    .with_context(|| {
                        crate::tr!("无法复制存档 {}", co_save.display())
                    })?;
            }
        }
    }
    Ok(true)
}

/// Copies the saves that Steam Cloud keeps in Documents\My Games into a new
/// instance. The original saves are only read, never modified.
pub fn import_steam_cloud_saves_from(source: &Path, instance_dir: &Path) -> AppResult<usize> {
    if !source.is_dir() {
        return Err(AppError::msg(crate::tr!("未找到 Steam 云同步存档目录：{}。请先在 Steam 中启动一次游戏完成云同步，或选择“新存档”。", source.display())));
    }
    let files = save_files_for(source)?;
    if files.is_empty() {
        return Err(AppError::msg(crate::tr!("Steam 云同步存档目录里没有找到 .ess 存档：{}。请选择“新存档”，或先运行游戏完成云同步。", source.display())));
    }
    let target = saves_dir(instance_dir);
    fs::create_dir_all(&target).with_context(|| {
        crate::tr!("无法创建存档目录 {}", target.display())
    })?;
    let mut imported = 0usize;
    for file in files {
        if copy_ess_with_cosave(&file, &target, false)? {
            imported += 1;
        }
    }
    Ok(imported)
}

pub fn import_steam_cloud_saves(instance_dir: &Path) -> AppResult<usize> {
    let source = steam_cloud_saves_dir()
        .ok_or_else(|| {
            AppError::msg(crate::tr!("无法定位系统的“文档”目录"))
        })?;
    import_steam_cloud_saves_from(&source, instance_dir)
}

/// Merges the saves of one instance into another. Same-named .ess files are
/// skipped instead of overwritten; returns (imported, skipped).
pub fn import_saves_between(source_instance_dir: &Path, target_instance_dir: &Path) -> AppResult<(usize, usize)> {
    let source = saves_dir(source_instance_dir);
    if !source.is_dir() {
        return Err(AppError::msg(crate::tr!("来源实例没有存档目录，或它还没有任何存档")));
    }
    let target = saves_dir(target_instance_dir);
    fs::create_dir_all(&target).with_context(|| {
        crate::tr!("无法创建存档目录 {}", target.display())
    })?;
    let files = save_files_for(&source)?;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for file in files {
        if copy_ess_with_cosave(&file, &target, false)? {
            imported += 1;
        } else {
            skipped += 1;
        }
    }
    Ok((imported, skipped))
}

/// Returns true when both files hold the same bytes, so the mirror never
/// rewrites a file it already copied (which would flip the newer side forever).
fn same_content(left: &Path, right: &Path) -> bool {
    let (Ok(left_meta), Ok(right_meta)) = (fs::metadata(left), fs::metadata(right)) else {
        return false;
    };
    if left_meta.len() != right_meta.len() {
        return false;
    }
    match (fs::read(left), fs::read(right)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Copies every `.ess` / `.skse` file from `from` into `to` when the target is
/// missing or the source is newer. Nothing is ever deleted. Returns the number
/// of `.ess` files that were copied.
fn sync_newer(from: &Path, to: &Path) -> AppResult<usize> {
    if !from.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(to).with_context(|| crate::tr!("无法创建存档目录 {}", to.display()))?;
    let mut copied = 0usize;
    for entry in fs::read_dir(from)
        .with_context(|| crate::tr!("无法读取存档目录 {}", from.display()))?
    {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .unwrap_or_default();
        if extension != "ess" && extension != "skse" {
            continue;
        }
        let Some(name) = path.file_name() else {
            continue;
        };
        let destination = to.join(name);
        let should_copy = match fs::metadata(&destination) {
            Ok(destination_meta) => {
                let source_meta = fs::metadata(&path)?;
                file_modified_ms(&source_meta) > file_modified_ms(&destination_meta)
                    && !same_content(&path, &destination)
            }
            Err(_) => true,
        };
        if !should_copy {
            continue;
        }
        fs::copy(&path, &destination).with_context(|| {
            crate::tr!("无法复制存档 {}", path.display())
        })?;
        if extension == "ess" {
            copied += 1;
        }
    }
    Ok(copied)
}

/// Two-way mirror between an instance's saves and the Steam Cloud save folder.
/// Newer files win on both sides and nothing is deleted: a save made here
/// reaches Steam Cloud, a save downloaded by Steam reaches this instance, and
/// a save deleted only from the instance is pulled back from the cloud on the
/// next mirror. Returns (pulled, pushed) counts of `.ess` files.
pub fn mirror_dirs(instance_dir: &Path, cloud: &Path) -> AppResult<(usize, usize)> {
    let local = saves_dir(instance_dir);
    fs::create_dir_all(&local).with_context(|| {
        crate::tr!("无法创建存档目录 {}", local.display())
    })?;
    let pulled = sync_newer(cloud, &local)?;
    let pushed = sync_newer(&local, cloud)?;
    Ok((pulled, pushed))
}

/// Mirrors the instance saves with `Documents\My Games\...\Saves`, the folder
/// Steam Cloud uploads from. Missing folders are treated as empty.
pub fn mirror_with_steam(instance_dir: &Path) -> AppResult<(usize, usize)> {
    let Some(cloud) = steam_cloud_saves_dir() else {
        return Ok((0, 0));
    };
    mirror_dirs(instance_dir, &cloud)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_backs_up_saves_with_cosave() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Save1.ess"), b"ess").unwrap();
        fs::write(saves.join("Save1.skse"), b"skse").unwrap();
        let listed = list_saves(dir.path());
        assert_eq!(listed.len(), 1);
        assert!(listed[0].has_co_save);

        let backup = backup_saves(dir.path(), "auto", 12).unwrap().unwrap();
        assert_eq!(backup.kind, "auto");
        assert_eq!(backup.file_count, 2);
        assert!(backups_dir(dir.path()).join(&backup.id).join("Save1.skse").is_file());
        let listed_backups = list_backups(dir.path());
        assert_eq!(listed_backups.len(), 1);
    }

    #[test]
    fn backup_without_saves_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(saves_dir(dir.path())).unwrap();
        assert!(backup_saves(dir.path(), "manual", 12).unwrap().is_none());
    }

    #[test]
    fn imports_saves_between_instances_and_skips_duplicates() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        let source_saves = saves_dir(source.path());
        let target_saves = saves_dir(target.path());
        fs::create_dir_all(&source_saves).unwrap();
        fs::create_dir_all(&target_saves).unwrap();
        fs::write(source_saves.join("Save1.ess"), b"source one").unwrap();
        fs::write(source_saves.join("Save1.skse"), b"source co-save").unwrap();
        fs::write(source_saves.join("Save2.ess"), b"source two").unwrap();
        fs::write(target_saves.join("Save1.ess"), b"keep target one").unwrap();

        let (imported, skipped) = import_saves_between(source.path(), target.path()).unwrap();
        assert_eq!(imported, 1);
        assert_eq!(skipped, 1);
        assert_eq!(fs::read(target_saves.join("Save1.ess")).unwrap(), b"keep target one");
        assert_eq!(fs::read(target_saves.join("Save2.ess")).unwrap(), b"source two");
    }

    #[test]
    fn imports_steam_cloud_saves_from_a_directory() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        fs::write(source.path().join("AutoSave1.ess"), b"ess").unwrap();
        fs::write(source.path().join("AutoSave1.skse"), b"skse").unwrap();
        fs::write(source.path().join("ignored.txt"), b"junk").unwrap();
        let count = import_steam_cloud_saves_from(source.path(), target.path()).unwrap();
        assert_eq!(count, 1);
        assert!(saves_dir(target.path()).join("AutoSave1.ess").is_file());
        assert!(saves_dir(target.path()).join("AutoSave1.skse").is_file());
        assert!(!saves_dir(target.path()).join("ignored.txt").exists());
    }

    #[test]
    fn deletes_a_save_and_its_cosave_but_keeps_others() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Save1.ess"), b"ess").unwrap();
        fs::write(saves.join("Save1.skse"), b"skse").unwrap();
        fs::write(saves.join("Save2.ess"), b"other").unwrap();
        delete_save(dir.path(), "Save1.ess").unwrap();
        assert!(!saves.join("Save1.ess").exists());
        assert!(!saves.join("Save1.skse").exists());
        assert!(saves.join("Save2.ess").is_file());
    }

    #[test]
    fn rejects_unsafe_or_missing_save_names() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Keep.ess"), b"keep").unwrap();
        for bad in [
            "",
            ".",
            "..",
            "../Keep.ess",
            "sub/Keep.ess",
            "sub\\Keep.ess",
            "Keep.txt",
            "Keep",
            "Missing.ess",
        ] {
            assert!(delete_save(dir.path(), bad).is_err(), "{bad} should be rejected");
        }
        assert!(saves.join("Keep.ess").is_file());
    }

    #[test]
    fn mirror_never_deletes_cloud_saves_and_pulls_a_deleted_one_back() {
        let instance = tempfile::tempdir().unwrap();
        let cloud = tempfile::tempdir().unwrap();
        let local = saves_dir(instance.path());
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join("Local.ess"), b"local").unwrap();
        fs::write(cloud.path().join("Cloud.ess"), b"cloud").unwrap();

        let (pulled, pushed) = mirror_dirs(instance.path(), cloud.path()).unwrap();
        assert_eq!(pulled, 1);
        assert_eq!(pushed, 1);
        assert!(local.join("Cloud.ess").is_file());
        assert!(cloud.path().join("Local.ess").is_file());

        delete_save(instance.path(), "Cloud.ess").unwrap();
        assert!(!local.join("Cloud.ess").exists());
        assert!(cloud.path().join("Cloud.ess").is_file());

        let (pulled_again, pushed_again) = mirror_dirs(instance.path(), cloud.path()).unwrap();
        assert_eq!(pulled_again, 1);
        assert_eq!(pushed_again, 0);
        assert!(local.join("Cloud.ess").is_file());
    }

    #[test]
    fn extracts_embedded_save_cover_as_rgb_png() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();

        // Header: magic + size, 65 bytes of body, then width/height/type.
        let mut ess = Vec::new();
        ess.extend_from_slice(SAVE_MAGIC);
        ess.extend_from_slice(&75u32.to_le_bytes());
        ess.extend_from_slice(&[0u8; 65]);
        ess.extend_from_slice(&2u32.to_le_bytes());
        ess.extend_from_slice(&1u32.to_le_bytes());
        ess.extend_from_slice(&2u16.to_le_bytes());
        // Two RGBA pixels: red then green. The extracted cover is tone-mapped
        // to match how Skyrim's load menu brightens the thumbnail.
        ess.extend_from_slice(&[255, 0, 0, 255, 0, 255, 0, 128]);
        fs::write(saves.join("Cover.ess"), &ess).unwrap();

        let png_bytes = read_save_cover(dir.path(), "Cover.ess").unwrap();
        let decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0u8; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(&buf[..info.buffer_size()], &[229, 13, 13, 13, 229, 13]);
    }

    #[test]
    fn rejects_saves_without_usable_cover() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Junk.ess"), b"not a skyrim save").unwrap();
        fs::write(saves.join("Short.ess"), b"TESV_SAVEGAME\x4b\x00\x00\x00").unwrap();
        assert!(read_save_cover(dir.path(), "Junk.ess").is_err());
        assert!(read_save_cover(dir.path(), "Short.ess").is_err());
        assert!(read_save_cover(dir.path(), "../Junk.ess").is_err());
    }

    fn push_wstring(out: &mut Vec<u8>, value: &str) {
        out.extend_from_slice(&(value.len() as u16).to_le_bytes());
        out.extend_from_slice(value.as_bytes());
    }

    /// Builds a minimal SE-format save with one screenshot pixel and a small
    /// plugin list. `compression` is 0 (plain body) or 2 (LZ4 block).
    fn synthetic_save(compression: u16) -> Vec<u8> {
        let mut header = Vec::new();
        header.extend_from_slice(&12u32.to_le_bytes()); // SE save format
        header.extend_from_slice(&7u32.to_le_bytes()); // save number
        push_wstring(&mut header, "莉迪亚");
        header.extend_from_slice(&12u32.to_le_bytes()); // player level
        push_wstring(&mut header, "雪漫城");
        push_wstring(&mut header, "000.09.08");
        push_wstring(&mut header, "NordRace");
        header.extend_from_slice(&1u16.to_le_bytes()); // female
        header.extend_from_slice(&25.0f32.to_le_bytes());
        header.extend_from_slice(&100.0f32.to_le_bytes());
        let filetime = 133_000_000_000_000_000u64;
        header.extend_from_slice(&(filetime as u32).to_le_bytes());
        header.extend_from_slice(&((filetime >> 32) as u32).to_le_bytes());
        header.extend_from_slice(&1u32.to_le_bytes()); // screenshot width
        header.extend_from_slice(&1u32.to_le_bytes()); // screenshot height
        header.extend_from_slice(&compression.to_le_bytes());

        let mut plugin_info = Vec::new();
        plugin_info.push(3);
        for name in ["Skyrim.esm", "ModA.esp", "ModB.esp"] {
            push_wstring(&mut plugin_info, name);
        }
        plugin_info.extend_from_slice(&2u16.to_le_bytes());
        for name in ["LightA.esl", "LightB.esl"] {
            push_wstring(&mut plugin_info, name);
        }

        let mut body = Vec::new();
        body.push(78u8); // form version
        body.extend_from_slice(&(plugin_info.len() as u32).to_le_bytes());
        body.extend_from_slice(&plugin_info);
        // File location table (10 u32) plus 60 unused bytes.
        body.extend_from_slice(&[0u8; 24]);
        body.extend_from_slice(&2u32.to_le_bytes()); // globalData1Count
        body.extend_from_slice(&0u32.to_le_bytes()); // globalData2Count
        body.extend_from_slice(&0u32.to_le_bytes()); // globalData3Count
        body.extend_from_slice(&0u32.to_le_bytes()); // changeFormCount
        body.extend_from_slice(&[0u8; 60]);
        // Global Data block type 0: Misc Stats.
        let mut misc = Vec::new();
        misc.extend_from_slice(&2u32.to_le_bytes());
        push_wstring(&mut misc, "Locations Discovered");
        misc.push(0);
        misc.extend_from_slice(&12i32.to_le_bytes());
        push_wstring(&mut misc, "Locks Picked");
        misc.push(5);
        misc.extend_from_slice(&3i32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&(misc.len() as u32).to_le_bytes());
        body.extend_from_slice(&misc);
        // Global Data block type 3: global variables (RefID + f32 value).
        let mut globals = Vec::new();
        globals.push(4u8 << 2); // vsval count = 4
        for (form_id, value) in [
            (0x35u32, 201.0f32),
            (0x36, 8.0),
            (0x37, 17.0),
            (0x38, 21.5),
        ] {
            globals.push((((form_id >> 16) as u8) & 0x3F) | 0x40);
            globals.push((form_id >> 8) as u8);
            globals.push(form_id as u8);
            globals.extend_from_slice(&value.to_le_bytes());
        }
        body.extend_from_slice(&3u32.to_le_bytes());
        body.extend_from_slice(&(globals.len() as u32).to_le_bytes());
        body.extend_from_slice(&globals);

        let mut save = Vec::new();
        save.extend_from_slice(SAVE_MAGIC);
        save.extend_from_slice(&(header.len() as u32).to_le_bytes());
        save.extend_from_slice(&header);
        save.extend_from_slice(&[10, 20, 30, 255]); // one RGBA screenshot pixel
        if compression == 2 {
            let compressed = lz4_flex::block::compress(&body);
            save.extend_from_slice(&(body.len() as u32).to_le_bytes());
            save.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            save.extend_from_slice(&compressed);
        } else {
            save.extend_from_slice(&(body.len() as u32).to_le_bytes());
            save.extend_from_slice(&(body.len() as u32).to_le_bytes());
            save.extend_from_slice(&body);
        }
        save
    }

    #[test]
    fn reads_character_and_plugin_comparison_from_save() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Save7.ess"), synthetic_save(0)).unwrap();
        fs::write(saves.join("Save7.skse"), b"co-save").unwrap();

        let active = vec![
            "Skyrim.esm".to_string(),
            "ModA.esp".to_string(),
            "OnlyActive.esp".to_string(),
            "LightA.esl".to_string(),
        ];
        let detail = read_save_detail(dir.path(), "Save7.ess", &active).unwrap();
        assert_eq!(detail.player_name, "莉迪亚");
        assert_eq!(detail.player_level, 12);
        assert_eq!(detail.player_location, "雪漫城");
        assert_eq!(
            detail.game_date,
            Some(SaveGameDate {
                year: 201,
                month: 8,
                day: 17,
                minute_of_day: 1290,
            })
        );
        let stats = detail.misc_stats.expect("misc stats should be parsed");
        assert_eq!(stats.len(), 2);
        assert_eq!(stats[0].name, "Locations Discovered");
        assert_eq!(stats[0].category, 0);
        assert_eq!(stats[0].value, 12);
        assert_eq!(stats[1].name, "Locks Picked");
        assert_eq!(stats[1].value, 3);
        assert_eq!(detail.race, "NordRace");
        assert_eq!(detail.sex, 1);
        assert!((detail.current_xp - 25.0).abs() < f32::EPSILON);
        assert!((detail.level_up_xp - 100.0).abs() < f32::EPSILON);
        assert_eq!(detail.save_number, 7);
        assert!(detail.written_at.is_some());
        assert!(detail.has_co_save);
        assert!(detail.cover.is_none());

        let plugins = detail.plugins.expect("plugin list should be parsed");
        assert_eq!(plugins.saved_count, 3);
        assert_eq!(plugins.saved_light_count, 2);
        assert_eq!(plugins.active_count, 4);
        assert_eq!(
            plugins.missing,
            vec!["ModB.esp".to_string(), "LightB.esl".to_string()]
        );
        assert_eq!(plugins.added_count, 1);
    }

    #[test]
    fn reads_plugin_list_from_lz4_compressed_save() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Save8.ess"), synthetic_save(2)).unwrap();

        let detail = read_save_detail(dir.path(), "Save8.ess", &[]).unwrap();
        assert_eq!(detail.player_name, "莉迪亚");
        let plugins = detail.plugins.expect("LZ4 plugin list should be parsed");
        assert_eq!(plugins.saved_count, 3);
        assert_eq!(plugins.saved_light_count, 2);
        assert_eq!(plugins.missing.len(), 5);
        assert_eq!(plugins.added_count, 0);
    }

    #[test]
    fn keeps_header_details_when_plugin_list_cannot_be_decoded() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        let mut save = synthetic_save(0);
        let header_end = 17 + u32::from_le_bytes([save[13], save[14], save[15], save[16]]) as usize;
        // Compression type 1 (zlib) is not decoded by this reader.
        save[header_end - 2..header_end].copy_from_slice(&1u16.to_le_bytes());
        fs::write(saves.join("Save9.ess"), save).unwrap();

        let detail = read_save_detail(dir.path(), "Save9.ess", &[]).unwrap();
        assert_eq!(detail.player_name, "莉迪亚");
        assert_eq!(detail.player_level, 12);
        assert!(detail.plugins.is_none());
        assert!(detail.game_date.is_none());
        assert!(detail.misc_stats.is_none());
    }

    #[test]
    fn rejects_unreadable_save_headers() {
        let dir = tempfile::tempdir().unwrap();
        let saves = saves_dir(dir.path());
        fs::create_dir_all(&saves).unwrap();
        fs::write(saves.join("Junk.ess"), b"not a skyrim save").unwrap();
        fs::write(saves.join("Short.ess"), b"TESV_SAVEGAME\x4b\x00\x00\x00").unwrap();
        assert!(read_save_detail(dir.path(), "Junk.ess", &[]).is_err());
        assert!(read_save_detail(dir.path(), "Short.ess", &[]).is_err());
        assert!(read_save_detail(dir.path(), "../Junk.ess", &[]).is_err());
    }

}
