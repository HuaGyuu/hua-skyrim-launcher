use std::collections::HashSet;
use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::model::{BaseInfo, PluginRef};
use crate::plugins::{parse_active_plugins_list, parse_plugin_header};
use crate::util::{normalize_input_path, strip_verbatim};

#[repr(C)]
struct VsFixedFileInfo {
    signature: u32,
    struct_version: u32,
    file_version_ms: u32,
    file_version_ls: u32,
    product_version_ms: u32,
    product_version_ls: u32,
    file_flags_mask: u32,
    file_flags: u32,
    file_os: u32,
    file_type: u32,
    file_subtype: u32,
    file_date_ms: u32,
    file_date_ls: u32,
}

#[link(name = "version")]
unsafe extern "system" {
    fn GetFileVersionInfoSizeW(filename: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(
        filename: *const u16,
        handle: u32,
        length: u32,
        data: *mut c_void,
    ) -> i32;
    fn VerQueryValueW(
        block: *const c_void,
        sub_block: *const u16,
        buffer: *mut *mut c_void,
        length: *mut u32,
    ) -> i32;
}

fn file_version(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle) };
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let ok = unsafe {
        GetFileVersionInfoW(
            wide.as_ptr(),
            handle,
            size,
            buffer.as_mut_ptr().cast::<c_void>(),
        )
    };
    if ok == 0 {
        return None;
    }
    // Prefer the FileVersion string resource. Bethesda's executable reports
    // 1.5.97.0 here while the VS_FIXEDFILEINFO block can be a generic 1.0.0.0.
    for key in [
        "\\StringFileInfo\\040904b0\\FileVersion",
        "\\StringFileInfo\\040904e4\\FileVersion",
        "\\StringFileInfo\\000004b0\\FileVersion",
        "\\StringFileInfo\\040904b0\\ProductVersion",
    ] {
        if let Some(value) = query_version_string(&buffer, key) {
            if !value.is_empty() {
                return Some(value);
            }
        }
    }

    let translations = query_version_bytes(&buffer, "\\VarFileInfo\\Translation")?;
    for chunk in translations.chunks_exact(4).take(8) {
        let language = u16::from_le_bytes([chunk[0], chunk[1]]);
        let code_page = u16::from_le_bytes([chunk[2], chunk[3]]);
        let key = format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\FileVersion");
        if let Some(value) = query_version_string(&buffer, &key) {
            if !value.is_empty() {
                return Some(value);
            }
        }
    }

    let info = query_fixed_info(&buffer)?;
    if info.file_version_ms == 0 && info.file_version_ls == 0 {
        return None;
    }
    Some(format!(
        "{}.{}.{}.{}",
        (info.file_version_ms >> 16) & 0xffff,
        info.file_version_ms & 0xffff,
        (info.file_version_ls >> 16) & 0xffff,
        info.file_version_ls & 0xffff
    ))
}

fn query_version_bytes(buffer: &[u8], sub_block: &str) -> Option<Vec<u8>> {
    let wide: Vec<u16> = sub_block.encode_utf16().chain(std::iter::once(0)).collect();
    let mut pointer: *mut c_void = std::ptr::null_mut();
    let mut length = 0u32;
    let found = unsafe {
        VerQueryValueW(
            buffer.as_ptr().cast::<c_void>(),
            wide.as_ptr(),
            &mut pointer,
            &mut length,
        )
    };
    if found == 0 || pointer.is_null() || length == 0 {
        return None;
    }
    Some(unsafe {
        std::slice::from_raw_parts(pointer.cast::<u8>(), length as usize).to_vec()
    })
}

fn query_version_string(buffer: &[u8], sub_block: &str) -> Option<String> {
    let wide: Vec<u16> = sub_block.encode_utf16().chain(std::iter::once(0)).collect();
    let mut pointer: *mut c_void = std::ptr::null_mut();
    let mut length = 0u32;
    let found = unsafe {
        VerQueryValueW(
            buffer.as_ptr().cast::<c_void>(),
            wide.as_ptr(),
            &mut pointer,
            &mut length,
        )
    };
    if found == 0 || pointer.is_null() || length == 0 {
        return None;
    }
    let chars = unsafe { std::slice::from_raw_parts(pointer.cast::<u16>(), length as usize) };
    Some(
        String::from_utf16_lossy(chars)
            .trim_end_matches('\0')
            .trim()
            .to_string(),
    )
}

fn query_fixed_info(buffer: &[u8]) -> Option<VsFixedFileInfo> {
    let wide: Vec<u16> = "\\".encode_utf16().chain(std::iter::once(0)).collect();
    let mut pointer: *mut c_void = std::ptr::null_mut();
    let mut length = 0u32;
    let found = unsafe {
        VerQueryValueW(
            buffer.as_ptr().cast::<c_void>(),
            wide.as_ptr(),
            &mut pointer,
            &mut length,
        )
    };
    if found == 0
        || pointer.is_null()
        || (length as usize) < std::mem::size_of::<VsFixedFileInfo>()
    {
        return None;
    }
    Some(unsafe { std::ptr::read_unaligned(pointer.cast::<VsFixedFileInfo>()) })
}

pub fn documents_my_games_dir() -> Option<PathBuf> {
    dirs::document_dir().map(|dir| dir.join("My Games").join("Skyrim Special Edition"))
}

pub fn local_appdata_game_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join("Skyrim Special Edition"))
}

pub fn read_global_active_plugins() -> Option<HashSet<String>> {
    let path = local_appdata_game_dir()?.join("plugins.txt");
    let text = fs::read_to_string(path).ok()?;
    Some(parse_active_plugins_list(&text))
}

fn root_tool_warnings(root: &Path) -> Vec<String> {
    let suspicious = [
        "enbseries.ini",
        "enblocal.ini",
        "enbseries",
        "reshade.ini",
        "reshadepreset.ini",
        "reshade-shaders",
        "dxgi.dll",
        "d3d11.dll",
        "d3d12.dll",
        "_dlss5_backup",
        "dlss5-feed.log",
    ];
    let mut found: Vec<String> = Vec::new();
    for name in suspicious {
        if root.join(name).exists() {
            found.push(name.to_string());
        }
    }
    if found.is_empty() {
        Vec::new()
    } else {
        vec![format!(
            "游戏根目录检测到 ENB/ReShade/DLSS 等共享文件（{}）。它们位于共享本体，会被所有实例看到；如需按实例隔离，请清理本体，并把这类文件作为“根目录 Mod”导入对应实例。",
            found.join("、")
        )]
    }
}

pub fn validate_base(input: &Path) -> BaseInfo {
    let trimmed = normalize_input_path(&input.to_string_lossy());
    let mut info = BaseInfo {
        path: trimmed.to_string_lossy().to_string(),
        valid: false,
        game_version: None,
        skse_present: false,
        plugin_count: 0,
        warnings: Vec::new(),
        errors: Vec::new(),
        plugins: Vec::new(),
    };

    if !trimmed.is_dir() {
        info.errors.push("游戏目录不存在，请重新选择".to_string());
        return info;
    }

    let root = fs::canonicalize(&trimmed)
        .map(strip_verbatim)
        .unwrap_or_else(|_| trimmed.clone());
    info.path = root.to_string_lossy().to_string();

    let exe = root.join("SkyrimSE.exe");
    let data = root.join("Data");
    if !exe.is_file() {
        info.errors
            .push("未找到 SkyrimSE.exe，这不是有效的《天际特别版》目录".to_string());
    }
    if !data.join("Skyrim.esm").is_file() {
        info.errors
            .push("未找到 Data\\Skyrim.esm，游戏本体不完整或目录选择错误".to_string());
    }
    if !info.errors.is_empty() {
        return info;
    }

    info.game_version = file_version(&exe);
    let skse_loader = root.join("skse64_loader.exe");
    info.skse_present = skse_loader.is_file();
    if !info.skse_present {
        info.warnings.push(
            "未找到 skse64_loader.exe：可以管理实例，但暂时无法通过 SKSE 启动游戏".to_string(),
        );
    } else {
        let has_skse_dll = fs::read_dir(&root)
            .map(|entries| {
                entries.flatten().any(|entry| {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    name.starts_with("skse64_") && name.ends_with(".dll")
                })
            })
            .unwrap_or(false);
        if !has_skse_dll {
            info.warnings
                .push("检测到 SKSE 启动器，但根目录没有 skse64_*.dll".to_string());
        }
    }

    let mut plugins: Vec<PluginRef> = Vec::new();
    if let Ok(entries) = fs::read_dir(&data) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "esm" | "esp" | "esl") {
                continue;
            }
            match parse_plugin_header(&path) {
                Ok(plugin) => plugins.push(plugin),
                Err(error) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    info.warnings
                        .push(format!("无法解析本体插件 {name} 的头部：{error}"));
                    plugins.push(PluginRef {
                        name,
                        masters: Vec::new(),
                        is_light: false,
                    });
                }
            }
        }
    }
    plugins.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    info.plugin_count = plugins.len();
    info.plugins = plugins;
    if info.plugin_count == 0 {
        info.warnings
            .push("Data 目录下没有发现任何插件（.esm / .esp / .esl）".to_string());
    }
    info.warnings.extend(root_tool_warnings(&root));
    info.valid = true;
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_directory_is_reported() {
        let info = validate_base(Path::new(r"Z:\definitely-not-a-skyrim-folder"));
        assert!(!info.valid);
        assert!(!info.errors.is_empty());
    }
}
