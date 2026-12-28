use std::path::{Path, PathBuf};

use tauri::State;

use crate::error::AppResult;
use crate::launch;
use crate::model::{
    ArchiveGroupChoice, BaseInfo, Dashboard, InstanceDetail, LaunchResult, RepairResult,
    SaveImportResult,
};
use crate::report;
use crate::store::Store;
use crate::util::open_in_explorer;

pub struct AppState {
    pub root: PathBuf,
}

fn store(state: &State<'_, AppState>) -> Store {
    Store::new(state.root.clone())
}

fn cmd<T>(result: AppResult<T>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn get_dashboard(state: State<'_, AppState>) -> Result<Dashboard, String> {
    cmd(store(&state).dashboard())
}

#[tauri::command]
pub fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("选择 Skyrim Special Edition 游戏目录")
        .pick_folder()
        .map(|path| path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn pick_archives() -> Vec<String> {
    rfd::FileDialog::new()
        .set_title("选择要导入的 Mod 压缩包")
        .add_filter("Mod 压缩包", &["zip", "7z"])
        .pick_files()
        .unwrap_or_default()
        .into_iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect()
}

#[tauri::command(async)]
pub fn register_base(state: State<'_, AppState>, path: String) -> Result<BaseInfo, String> {
    cmd(store(&state).register_base(Path::new(&path)))
}

#[tauri::command(async)]
pub fn scan_bases() -> Vec<BaseInfo> {
    crate::base::scan_base_candidates()
}

#[tauri::command(async)]
pub fn create_instance(
    state: State<'_, AppState>,
    name: String,
    accent: String,
    steam_saves: bool,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).create_instance(&name, &accent, steam_saves))
}

#[tauri::command(async)]
pub fn clone_instance(state: State<'_, AppState>, id: String) -> Result<InstanceDetail, String> {
    cmd(store(&state).clone_instance(&id))
}

#[tauri::command(async)]
pub fn get_instance(state: State<'_, AppState>, id: String) -> Result<InstanceDetail, String> {
    cmd(store(&state).instance_detail(&id))
}

#[tauri::command(async)]
pub fn update_instance(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    accent: Option<String>,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).update_instance(&id, name, accent))
}

#[tauri::command(async)]
pub fn delete_instance(state: State<'_, AppState>, id: String) -> Result<(), String> {
    cmd(store(&state).delete_instance(&id))
}

#[tauri::command(async)]
pub fn install_mod(
    state: State<'_, AppState>,
    instance_id: String,
    archive_path: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).install_mod(&instance_id, Path::new(&archive_path)))
}

#[tauri::command(async)]
pub fn scan_archive(archive_path: String) -> Result<crate::model::ArchivePreview, String> {
    cmd(crate::archive::scan_archive(Path::new(&archive_path)))
}

#[tauri::command(async)]
pub fn install_mod_with(
    state: State<'_, AppState>,
    instance_id: String,
    archive_path: String,
    choices: Vec<ArchiveGroupChoice>,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).install_mod_with(&instance_id, Path::new(&archive_path), &choices))
}

#[tauri::command(async)]
pub fn set_mod_enabled(
    state: State<'_, AppState>,
    instance_id: String,
    mod_id: String,
    enabled: bool,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).set_mod_enabled(&instance_id, &mod_id, enabled))
}

#[tauri::command(async)]
pub fn move_mod(
    state: State<'_, AppState>,
    instance_id: String,
    mod_id: String,
    direction: i32,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).move_mod(&instance_id, &mod_id, direction))
}

#[tauri::command(async)]
pub fn remove_mod(
    state: State<'_, AppState>,
    instance_id: String,
    mod_id: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).remove_mod(&instance_id, &mod_id))
}

#[tauri::command(async)]
pub fn launch_instance(state: State<'_, AppState>, id: String) -> Result<LaunchResult, String> {
    cmd(launch::launch_instance(&store(&state), &id))
}

#[tauri::command(async)]
pub fn backup_saves(state: State<'_, AppState>, id: String) -> Result<InstanceDetail, String> {
    cmd(store(&state).backup_saves(&id))
}

#[tauri::command(async)]
pub fn import_saves(
    state: State<'_, AppState>,
    id: String,
    source_id: String,
) -> Result<SaveImportResult, String> {
    cmd(store(&state).import_saves(&id, &source_id))
}

#[tauri::command(async)]
pub fn repair_missing_masters(
    state: State<'_, AppState>,
    id: String,
) -> Result<RepairResult, String> {
    cmd(store(&state).repair_missing_masters(&id))
}

#[tauri::command]
pub fn export_error_report(
    state: State<'_, AppState>,
    id: Option<String>,
    title: String,
    message: String,
) -> Result<Option<String>, String> {
    let store = store(&state);
    let report_text = report::build_error_report(&store, id.as_deref(), &title, &message);
    let default_name = report::default_error_file_name();
    let Some(path) = rfd::FileDialog::new()
        .set_title("导出错误信息")
        .set_file_name(default_name.as_str())
        .add_filter("文本文件", &["txt"])
        .save_file()
    else {
        return Ok(None);
    };
    report::write_report(&path, &report_text).map_err(|error| format!("无法写入错误报告：{error}"))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn open_report_folder(path: String) -> Result<(), String> {
    let report_path = Path::new(&path);
    let parent = report_path
        .parent()
        .ok_or_else(|| "无效的报告路径".to_string())?;
    cmd(open_in_explorer(parent))
}

#[tauri::command(async)]
pub fn read_latest_log(state: State<'_, AppState>, id: String) -> Result<Option<String>, String> {
    cmd(store(&state).latest_log(&id))
}

#[tauri::command(async)]
pub fn open_instance_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let dir = cmd(store(&state).instance_dir(&id))?;
    cmd(open_in_explorer(&dir))
}

#[tauri::command(async)]
pub fn open_saves_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let dir = cmd(store(&state).instance_dir(&id))?;
    cmd(open_in_explorer(&dir.join("saves")))
}

#[tauri::command(async)]
pub fn open_data_folder(state: State<'_, AppState>) -> Result<(), String> {
    cmd(open_in_explorer(state.root.as_path()))
}

#[tauri::command(async)]
pub fn open_base_folder(state: State<'_, AppState>) -> Result<(), String> {
    let path = store(&state)
        .config_base_path()
        .ok_or_else(|| "尚未登记游戏本体".to_string())?;
    cmd(open_in_explorer(&path))
}
