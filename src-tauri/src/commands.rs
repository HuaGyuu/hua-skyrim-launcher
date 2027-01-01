use std::path::{Path, PathBuf};
use std::sync::RwLock;

use base64::Engine as _;
use tauri::{Emitter, State};

use crate::error::AppResult;
use crate::launch;
use crate::model::{
    ArchiveGroupChoice, BaseInfo, Dashboard, DataDirChangeResult, DataDirInfo, DownloadedUpdate,
    ErrorCenterReport, InstanceDetail, LaunchResult, ModConflictReport, OrderSnapshot, PresetList,
    PlayStats, PluginOrderReport, PreflightReport, RepairResult, SaveBackupSettings,
    SaveDetail, SaveImportResult, RuntimeStatus, Tool, ToolRunInfo, UpdateInfo,
};
use crate::report;
use crate::store::Store;
use crate::util::open_in_explorer;

pub struct AppState {
    root: RwLock<PathBuf>,
}

impl AppState {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root: RwLock::new(root),
        }
    }

    pub fn root(&self) -> PathBuf {
        self.root
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_root(&self, root: PathBuf) {
        *self
            .root
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = root;
    }
}

fn store(state: &State<'_, AppState>) -> Store {
    Store::new(state.root())
}

fn cmd<T>(result: AppResult<T>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

#[tauri::command(async)]
pub fn get_dashboard(state: State<'_, AppState>) -> Result<Dashboard, String> {
    cmd(store(&state).dashboard())
}

#[tauri::command(async)]
pub fn get_play_stats(state: State<'_, AppState>) -> Result<PlayStats, String> {
    cmd(store(&state).play_stats())
}

#[tauri::command]
pub fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .set_title(crate::tr!("选择 Skyrim Special Edition 游戏目录"))
        .pick_folder()
        .map(|path| path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn pick_archives() -> Vec<String> {
    rfd::FileDialog::new()
        .set_title(crate::tr!("选择要导入的 Mod 压缩包"))
        .add_filter(crate::tr!("Mod 压缩包"), &["zip", "7z"])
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
    save_mode: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).create_instance(&name, &accent, &save_mode))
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
pub fn read_fomod_image(archive_path: String, image_path: String) -> Result<String, String> {
    cmd((|| {
        let (bytes, mime) =
            crate::archive::read_fomod_image(Path::new(&archive_path), &image_path)?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(format!("data:{mime};base64,{encoded}"))
    })())
}

#[tauri::command(async)]
pub fn install_mod_with(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    archive_path: String,
    choices: Vec<ArchiveGroupChoice>,
) -> Result<InstanceDetail, String> {
    let progress = mod_install_progress(app, archive_path.clone());
    cmd(store(&state).install_mod_with(
        &instance_id,
        Path::new(&archive_path),
        &choices,
        Some(&progress),
    ))
}

#[tauri::command(async)]
pub fn install_mod_fomod(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
    archive_path: String,
    selected: Vec<String>,
) -> Result<InstanceDetail, String> {
    let progress = mod_install_progress(app, archive_path.clone());
    cmd(store(&state).install_mod_fomod(
        &instance_id,
        Path::new(&archive_path),
        &selected,
        Some(&progress),
    ))
}

/// Emits `mod-install-progress` for the import progress bar. Events are
/// throttled to one per 120 ms (plus the final one) so a 25 000 file pack does
/// not flood the webview.
fn mod_install_progress(
    app: tauri::AppHandle,
    archive_path: String,
) -> impl Fn(u64, u64, usize, usize) {
    let last = std::cell::Cell::new(0i64);
    move |done: u64, total: u64, done_files: usize, total_files: usize| {
        let now = crate::util::now_ms();
        if done < total && now.saturating_sub(last.get()) < 120 {
            return;
        }
        last.set(now);
        let _ = app.emit(
            "mod-install-progress",
            crate::model::ModInstallProgress {
                archive_path: archive_path.clone(),
                done_bytes: done,
                total_bytes: total,
                done_files,
                total_files,
            },
        );
    }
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
pub fn get_mod_conflicts(
    state: State<'_, AppState>,
    id: String,
    force: Option<bool>,
) -> Result<ModConflictReport, String> {
    if force.unwrap_or(false) {
        cmd(crate::conflicts::scan_mod_conflicts_force(&store(&state), &id))
    } else {
        cmd(crate::conflicts::scan_mod_conflicts(&store(&state), &id))
    }
}

#[tauri::command(async)]
pub fn get_plugin_order(
    state: State<'_, AppState>,
    id: String,
) -> Result<PluginOrderReport, String> {
    cmd(crate::conflicts::scan_plugin_order(&store(&state), &id))
}

#[tauri::command(async)]
pub fn reorder_plugins(
    state: State<'_, AppState>,
    instance_id: String,
    ordered: Vec<String>,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).reorder_plugins(&instance_id, ordered))
}

#[tauri::command(async)]
pub fn set_plugin_enabled(
    state: State<'_, AppState>,
    instance_id: String,
    plugin_name: String,
    enabled: bool,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).set_plugin_enabled(&instance_id, &plugin_name, enabled))
}

#[tauri::command(async)]
pub fn auto_sort_plugins(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).auto_sort_plugins(&instance_id))
}

#[tauri::command(async)]
pub fn list_order_snapshots(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<OrderSnapshot>, String> {
    cmd(crate::snapshots::list(&store(&state), &id))
}

#[tauri::command(async)]
pub fn create_order_snapshot(
    state: State<'_, AppState>,
    id: String,
    label: String,
) -> Result<OrderSnapshot, String> {
    cmd(crate::snapshots::create_manual(&store(&state), &id, &label))
}

#[tauri::command(async)]
pub fn restore_order_snapshot(
    state: State<'_, AppState>,
    id: String,
    snapshot_id: String,
) -> Result<InstanceDetail, String> {
    cmd(crate::snapshots::restore(&store(&state), &id, &snapshot_id))
}

#[tauri::command(async)]
pub fn delete_order_snapshot(
    state: State<'_, AppState>,
    id: String,
    snapshot_id: String,
) -> Result<Vec<OrderSnapshot>, String> {
    cmd(crate::snapshots::delete(&store(&state), &id, &snapshot_id))
}

#[tauri::command(async)]
pub fn set_global_auto_snapshot_keep(
    state: State<'_, AppState>,
    limit: u32,
) -> Result<Dashboard, String> {
    cmd(store(&state).set_global_auto_snapshot_keep(limit))
}

#[tauri::command(async)]
pub fn set_instance_auto_snapshot_keep(
    state: State<'_, AppState>,
    instance_id: String,
    limit: Option<u32>,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).set_instance_auto_snapshot_keep(&instance_id, limit))
}

#[tauri::command(async)]
pub fn list_presets(state: State<'_, AppState>, instance_id: String) -> Result<PresetList, String> {
    cmd(crate::presets::report(&store(&state), &instance_id))
}

#[tauri::command(async)]
pub fn create_preset(
    state: State<'_, AppState>,
    instance_id: String,
    name: String,
    kind: String,
    note: String,
) -> Result<PresetList, String> {
    cmd(crate::presets::create(&store(&state), &instance_id, &name, &kind, &note))
}

#[tauri::command(async)]
pub fn apply_preset(
    state: State<'_, AppState>,
    instance_id: String,
    preset_id: String,
) -> Result<InstanceDetail, String> {
    cmd(crate::presets::apply(&store(&state), &instance_id, &preset_id))
}

#[tauri::command(async)]
pub fn overwrite_preset(
    state: State<'_, AppState>,
    instance_id: String,
    preset_id: String,
) -> Result<PresetList, String> {
    cmd(crate::presets::overwrite(&store(&state), &instance_id, &preset_id))
}

#[tauri::command(async)]
pub fn edit_preset(
    state: State<'_, AppState>,
    instance_id: String,
    preset_id: String,
    name: Option<String>,
    note: Option<String>,
) -> Result<PresetList, String> {
    cmd(crate::presets::edit(
        &store(&state),
        &instance_id,
        &preset_id,
        name.as_deref(),
        note.as_deref(),
    ))
}

#[tauri::command(async)]
pub fn delete_preset(
    state: State<'_, AppState>,
    instance_id: String,
    preset_id: String,
) -> Result<PresetList, String> {
    cmd(crate::presets::delete(&store(&state), &instance_id, &preset_id))
}

#[tauri::command(async)]
pub fn reorder_mods(
    state: State<'_, AppState>,
    instance_id: String,
    ordered_ids: Vec<String>,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).reorder_mods(&instance_id, ordered_ids))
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
pub fn delete_save(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).delete_save(&id, &file_name))
}

#[tauri::command(async)]
pub fn delete_all_saves(state: State<'_, AppState>, id: String) -> Result<InstanceDetail, String> {
    cmd(store(&state).delete_all_saves(&id))
}

#[tauri::command(async)]
pub fn read_save_cover(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> Result<String, String> {
    let dir = cmd(store(&state).instance_dir(&id))?;
    cmd((|| {
        let png = crate::saves::read_save_cover(&dir, &file_name)?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        Ok(format!("data:image/png;base64,{encoded}"))
    })())
}

#[tauri::command(async)]
pub fn get_latest_save_detail(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<SaveDetail>, String> {
    let store = store(&state);
    let mut detail = cmd(store.latest_save_detail(&id))?;
    if let Some(info) = detail.as_mut() {
        if let Ok(dir) = store.instance_dir(&id) {
            if let Ok(png) = crate::saves::read_save_cover(&dir, &info.file_name) {
                let encoded = base64::engine::general_purpose::STANDARD.encode(png);
                info.cover = Some(format!("data:image/png;base64,{encoded}"));
            }
        }
    }
    Ok(detail)
}

#[tauri::command(async)]
pub fn get_save_detail(
    state: State<'_, AppState>,
    id: String,
    file_name: String,
) -> Result<SaveDetail, String> {
    let store = store(&state);
    let mut info = cmd(store.save_detail(&id, &file_name))?;
    if let Ok(dir) = store.instance_dir(&id) {
        if let Ok(png) = crate::saves::read_save_cover(&dir, &info.file_name) {
            let encoded = base64::engine::general_purpose::STANDARD.encode(png);
            info.cover = Some(format!("data:image/png;base64,{encoded}"));
        }
    }
    Ok(info)
}

#[tauri::command(async)]
pub fn update_save_backup_settings(
    state: State<'_, AppState>,
    id: String,
    settings: SaveBackupSettings,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).update_save_backup_settings(&id, settings))
}

#[tauri::command(async)]
pub fn rename_backup(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
    name: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).rename_backup(&id, &backup_id, &name))
}

#[tauri::command(async)]
pub fn delete_backup(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).delete_backup(&id, &backup_id))
}

#[tauri::command(async)]
pub fn restore_backup(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> Result<InstanceDetail, String> {
    cmd(store(&state).restore_backup(&id, &backup_id))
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
        .set_title(crate::tr!("导出错误信息"))
        .set_file_name(default_name.as_str())
        .add_filter(crate::tr!("文本文件"), &["txt"])
        .save_file()
    else {
        return Ok(None);
    };
    report::write_report(&path, &report_text).map_err(|error| {
        crate::tr!("无法写入错误报告：{}", error)
    })?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn open_report_folder(path: String) -> Result<(), String> {
    let report_path = Path::new(&path);
    let parent = report_path
        .parent()
        .ok_or_else(|| crate::tr!("无效的报告路径"))?;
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
    let root = state.root();
    cmd(open_in_explorer(root.as_path()))
}

#[tauri::command(async)]
pub fn open_base_folder(state: State<'_, AppState>) -> Result<(), String> {
    let path = store(&state)
        .config_base_path()
        .ok_or_else(|| crate::tr!("尚未登记游戏本体"))?;
    cmd(open_in_explorer(&path))
}

#[tauri::command(async)]
pub fn get_runtime_status() -> RuntimeStatus {
    crate::runtime::status()
}

#[tauri::command(async)]
pub fn stop_game(id: String) -> Result<(), String> {
    cmd(crate::runtime::stop_game(&id))
}

#[tauri::command(async)]
pub fn check_update() -> Result<UpdateInfo, String> {
    cmd(crate::update::check_update())
}

#[tauri::command(async)]
pub fn download_update(app: tauri::AppHandle, version: String) -> Result<DownloadedUpdate, String> {
    cmd(crate::update::download_update(&app, &version))
}

#[tauri::command(async)]
pub fn install_update(app: tauri::AppHandle, path: String) -> Result<(), String> {
    cmd(crate::update::install_update(&app, &path))
}

#[tauri::command(async)]
pub fn open_release_page() -> Result<(), String> {
    cmd(crate::update::open_release_page())
}

#[tauri::command(async)]
pub fn get_data_dir_info(state: State<'_, AppState>) -> Result<DataDirInfo, String> {
    let root = state.root();
    Ok(crate::datadir::info(&root))
}

#[tauri::command]
pub fn pick_data_dir() -> Option<String> {
    rfd::FileDialog::new()
        .set_title(crate::tr!("选择启动器数据目录"))
        .pick_folder()
        .map(|path| path.to_string_lossy().to_string())
}

#[tauri::command(async)]
pub fn change_data_dir(
    state: State<'_, AppState>,
    path: String,
) -> Result<DataDirChangeResult, String> {
    let current = state.root();
    let result = cmd(crate::datadir::change(&current, &path))?;
    state.set_root(PathBuf::from(&result.dashboard.data_root));
    Ok(result)
}

#[tauri::command(async)]
pub fn preflight_instance(
    state: State<'_, AppState>,
    id: String,
) -> Result<PreflightReport, String> {
    cmd(crate::diagnostics::preflight(&store(&state), &id))
}

#[tauri::command(async)]
pub fn get_error_center(
    state: State<'_, AppState>,
    id: String,
) -> Result<ErrorCenterReport, String> {
    cmd(crate::diagnostics::error_center(&store(&state), &id))
}

#[tauri::command(async)]
pub fn set_papyrus_logging(
    state: State<'_, AppState>,
    instance_id: String,
    enabled: bool,
) -> Result<(), String> {
    cmd(store(&state).ensure_mutable(&instance_id))?;
    let dir = cmd(store(&state).instance_dir(&instance_id))?;
    cmd(crate::inifile::set_papyrus_logging(
        &dir.join("config").join("Skyrim.ini"),
        enabled,
    ))
}

#[tauri::command]
pub fn set_language(language: String) -> Result<(), String> {
    if crate::i18n::set_language(&language) {
        Ok(())
    } else {
        Err("Unsupported language".to_string())
    }
}

#[tauri::command(async)]
pub fn list_tools(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<Tool>, String> {
    cmd(crate::tools::list_tools(&store(&state), &instance_id))
}

#[tauri::command(async)]
pub fn save_tool(
    state: State<'_, AppState>,
    instance_id: String,
    tool_id: Option<String>,
    name: String,
    exe: String,
    args: Vec<String>,
    cwd: String,
) -> Result<Vec<Tool>, String> {
    cmd(crate::tools::save_tool(
        &store(&state),
        &instance_id,
        tool_id.as_deref(),
        &name,
        &exe,
        args,
        &cwd,
    ))
}

#[tauri::command(async)]
pub fn delete_tool(
    state: State<'_, AppState>,
    instance_id: String,
    tool_id: String,
) -> Result<Vec<Tool>, String> {
    cmd(crate::tools::delete_tool(&store(&state), &instance_id, &tool_id))
}

#[tauri::command(async)]
pub fn run_tool(
    state: State<'_, AppState>,
    instance_id: String,
    tool_id: String,
) -> Result<ToolRunInfo, String> {
    cmd(crate::tools::run_tool(&store(&state), &instance_id, &tool_id))
}

#[tauri::command(async)]
pub fn list_tool_runs(instance_id: String) -> Vec<ToolRunInfo> {
    crate::tools::list_tool_runs(&instance_id)
}

#[tauri::command(async)]
pub fn install_pandora(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<Vec<Tool>, String> {
    cmd(crate::tools::install_pandora(&app, &store(&state), &instance_id))
}

#[tauri::command]
pub fn pick_program() -> Option<String> {
    rfd::FileDialog::new()
        .set_title(crate::tr!("选择可执行文件"))
        .add_filter(crate::tr!("可执行文件"), &["exe"])
        .pick_file()
        .map(|path| path.to_string_lossy().to_string())
}

// ---------- Mod 浏览（Nexus 搜索、翻译） ----------

fn mod_browser_settings_view(root: &Path) -> crate::error::AppResult<crate::nexus::ModBrowserSettingsView> {
    let store = Store::new(root.to_path_buf());
    let config = store.mod_browser_config()?;
    Ok(crate::nexus::ModBrowserSettingsView {
        config,
        has_nexus_key: crate::secrets::has_secret(root, crate::secrets::NEXUS_API_KEY),
        nexus_key_hint: crate::secrets::mask_secret(root, crate::secrets::NEXUS_API_KEY),
        has_microsoft_key: crate::secrets::has_secret(root, crate::secrets::MICROSOFT_API_KEY),
        microsoft_key_hint: crate::secrets::mask_secret(root, crate::secrets::MICROSOFT_API_KEY),
        microsoft_region: crate::secrets::get_secret(root, crate::secrets::MICROSOFT_REGION)
            .unwrap_or_default(),
        has_deepl_key: crate::secrets::has_secret(root, crate::secrets::DEEPL_API_KEY),
        deepl_key_hint: crate::secrets::mask_secret(root, crate::secrets::DEEPL_API_KEY),
        translation_usage: crate::translate::usage(root),
    })
}

#[tauri::command(async)]
pub fn get_mod_browser_settings(
    state: State<'_, AppState>,
) -> Result<crate::nexus::ModBrowserSettingsView, String> {
    cmd(mod_browser_settings_view(&state.root()))
}

#[tauri::command(async)]
pub fn save_mod_browser_settings(
    state: State<'_, AppState>,
    input: crate::nexus::ModBrowserSettingsInput,
) -> Result<crate::nexus::ModBrowserSettingsView, String> {
    let root = state.root();
    let engine = match input.translation_engine.trim() {
        "microsoft" => "microsoft".to_string(),
        "deepl" => "deepl".to_string(),
        "ai" => "ai".to_string(),
        other => return Err(crate::tr!("不支持的翻译引擎：{}", other)),
    };
    let target = match input.translation_target.trim() {
        "app" => "app".to_string(),
        "zh-Hans" => "zh-Hans".to_string(),
        "en-US" => "en-US".to_string(),
        "ja" => "ja".to_string(),
        "ko" => "ko".to_string(),
        other => return Err(crate::tr!("不支持的翻译目标语言：{}", other)),
    };
    let download_dir = match input.download_dir.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(dir) => {
            let path = PathBuf::from(dir);
            if !path.is_absolute() {
                return Err(crate::tr!("下载位置必须是完整路径"));
            }
            std::fs::create_dir_all(&path)
                .map_err(|error| crate::tr!("无法创建下载目录：{}", error))?;
            Some(path.to_string_lossy().to_string())
        }
    };
    let translation_model = match input.translation_model.as_deref() {
        None => Store::new(root.clone())
            .mod_browser_config()
            .ok()
            .and_then(|config| config.translation_model),
        Some(value) => {
            let value = value.trim();
            if value.is_empty() {
                None
            } else {
                crate::ai::ensure_model(&root, value).map_err(|error| error.to_string())?;
                Some(value.to_string())
            }
        }
    };
    let recommend_model = match input.recommend_model.as_deref() {
        None => Store::new(root.clone())
            .mod_browser_config()
            .ok()
            .and_then(|config| config.recommend_model),
        Some(value) => {
            let value = value.trim();
            if value.is_empty() {
                None
            } else {
                crate::ai::ensure_model(&root, value).map_err(|error| error.to_string())?;
                Some(value.to_string())
            }
        }
    };
    let config = crate::model::ModBrowserConfig {
        download_dir,
        auto_enable: input.auto_enable,
        translation_enabled: input.translation_enabled,
        translation_engine: engine,
        translation_target: target,
        translation_model,
        recommend_model,
        auto_translate_list: input.auto_translate_list,
        auto_translate_detail: input.auto_translate_detail,
    };
    Store::new(root.clone())
        .save_mod_browser_config(config)
        .map_err(|error| error.to_string())?;
    if let Some(value) = input.nexus_api_key.as_deref() {
        crate::secrets::set_secret(&root, crate::secrets::NEXUS_API_KEY, Some(value))
            .map_err(|error| error.to_string())?;
    }
    if let Some(value) = input.microsoft_api_key.as_deref() {
        crate::secrets::set_secret(&root, crate::secrets::MICROSOFT_API_KEY, Some(value))
            .map_err(|error| error.to_string())?;
    }
    if let Some(value) = input.microsoft_region.as_deref() {
        crate::secrets::set_secret(&root, crate::secrets::MICROSOFT_REGION, Some(value))
            .map_err(|error| error.to_string())?;
    }
    if let Some(value) = input.deepl_api_key.as_deref() {
        crate::secrets::set_secret(&root, crate::secrets::DEEPL_API_KEY, Some(value))
            .map_err(|error| error.to_string())?;
    }
    cmd(mod_browser_settings_view(&root))
}

#[tauri::command(async)]
pub fn clear_mod_browser_secret(
    state: State<'_, AppState>,
    kind: String,
) -> Result<crate::nexus::ModBrowserSettingsView, String> {
    let root = state.root();
    let name = match kind.as_str() {
        "nexus" => crate::secrets::NEXUS_API_KEY,
        "microsoft" => crate::secrets::MICROSOFT_API_KEY,
        "microsoft_region" => crate::secrets::MICROSOFT_REGION,
        "deepl" => crate::secrets::DEEPL_API_KEY,
        _ => return Err(crate::tr!("未知的密钥类型")),
    };
    crate::secrets::set_secret(&root, name, None).map_err(|error| error.to_string())?;
    cmd(mod_browser_settings_view(&root))
}

#[tauri::command(async)]
pub fn nexus_search_mods(
    state: State<'_, AppState>,
    query: String,
    sort: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
    include_adult: Option<bool>,
    only_mod_managers: Option<bool>,
    categories: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    languages: Option<Vec<String>>,
) -> Result<crate::nexus::NexusSearchResult, String> {
    cmd(crate::nexus::search_mods(
        &state.root(),
        &query,
        sort.as_deref().unwrap_or("endorsements"),
        page.unwrap_or(1),
        page_size.unwrap_or(12),
        include_adult.unwrap_or(false),
        only_mod_managers.unwrap_or(false),
        categories.as_deref().unwrap_or(&[]),
        tags.as_deref().unwrap_or(&[]),
        languages.as_deref().unwrap_or(&[]),
    ))
}

#[tauri::command(async)]
pub fn nexus_list_categories(
    state: State<'_, AppState>,
    include_adult: Option<bool>,
) -> Result<Vec<crate::nexus::NexusCategory>, String> {
    cmd(crate::nexus::list_categories(
        &state.root(),
        include_adult.unwrap_or(false),
    ))
}

#[tauri::command(async)]
pub fn nexus_list_tags(
    state: State<'_, AppState>,
    include_adult: Option<bool>,
) -> Result<Vec<crate::nexus::NexusCategory>, String> {
    cmd(crate::nexus::list_tags(
        &state.root(),
        include_adult.unwrap_or(false),
    ))
}

#[tauri::command(async)]
pub fn nexus_list_languages(
    state: State<'_, AppState>,
    include_adult: Option<bool>,
) -> Result<Vec<crate::nexus::NexusCategory>, String> {
    cmd(crate::nexus::list_languages(
        &state.root(),
        include_adult.unwrap_or(false),
    ))
}

#[tauri::command(async)]
pub fn nexus_random_mods(
    state: State<'_, AppState>,
    include_adult: Option<bool>,
) -> Result<crate::nexus::NexusSearchResult, String> {
    cmd(crate::nexus::random_mods(
        &state.root(),
        include_adult.unwrap_or(false),
    ))
}

#[tauri::command(async)]
pub fn list_mod_favorites(
    state: State<'_, AppState>,
) -> Result<Vec<crate::favorites::FavoriteCollection>, String> {
    cmd(crate::favorites::list(&state.root()))
}

#[tauri::command(async)]
pub fn create_mod_favorite_collection(
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<crate::favorites::FavoriteCollection>, String> {
    cmd(crate::favorites::create_collection(&state.root(), &name))
}

#[tauri::command(async)]
pub fn rename_mod_favorite_collection(
    state: State<'_, AppState>,
    collection_id: String,
    name: String,
) -> Result<Vec<crate::favorites::FavoriteCollection>, String> {
    cmd(crate::favorites::rename_collection(
        &state.root(),
        &collection_id,
        &name,
    ))
}

#[tauri::command(async)]
pub fn delete_mod_favorite_collection(
    state: State<'_, AppState>,
    collection_id: String,
) -> Result<Vec<crate::favorites::FavoriteCollection>, String> {
    cmd(crate::favorites::delete_collection(
        &state.root(),
        &collection_id,
    ))
}

#[tauri::command(async)]
pub fn remove_mods_from_favorites(
    state: State<'_, AppState>,
    collection_id: Option<String>,
    mod_ids: Vec<String>,
) -> Result<Vec<crate::favorites::FavoriteCollection>, String> {
    cmd(crate::favorites::remove_mods(
        &state.root(),
        collection_id.as_deref(),
        &mod_ids,
    ))
}

#[tauri::command(async)]
pub fn set_mod_favorite_collections(
    state: State<'_, AppState>,
    mod_summary: crate::nexus::NexusModSummary,
    collection_ids: Vec<String>,
) -> Result<Vec<crate::favorites::FavoriteCollection>, String> {
    cmd(crate::favorites::set_mod_collections(
        &state.root(),
        &mod_summary,
        &collection_ids,
    ))
}

#[tauri::command(async)]
pub fn nexus_get_mod(
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<crate::nexus::NexusModDetail, String> {
    cmd(crate::nexus::get_mod(&state.root(), &mod_id))
}

#[tauri::command(async)]
pub fn nexus_list_mod_files(
    state: State<'_, AppState>,
    mod_uid: String,
    mod_id: String,
    mod_name: String,
    mod_author: String,
    mod_version: String,
    primary_version_uid: String,
) -> Result<Vec<crate::nexus::NexusFileVersion>, String> {
    cmd(crate::nexus::list_file_versions(
        &state.root(),
        &mod_uid,
        &mod_id,
        &mod_name,
        &mod_author,
        &mod_version,
        &primary_version_uid,
    ))
}

#[tauri::command(async)]
pub fn nexus_get_dependencies(
    state: State<'_, AppState>,
    version_uid: String,
) -> Result<Vec<crate::nexus::NexusDependencyGroup>, String> {
    cmd(crate::nexus::get_dependencies(&state.root(), &version_uid))
}

#[tauri::command(async)]
pub fn nexus_open_mod_page(
    state: State<'_, AppState>,
    mod_id: String,
    file_id: Option<String>,
) -> Result<(), String> {
    cmd(crate::nexus::open_mod_page(
        &state.root(),
        &mod_id,
        file_id.as_deref(),
    ))
}

#[tauri::command(async)]
pub fn nexus_open_mod_website(state: State<'_, AppState>, mod_id: String) -> Result<(), String> {
    cmd(crate::nexus::open_mod_website(&state.root(), &mod_id))
}

#[tauri::command(async)]
pub fn nexus_open_mod_translations(
    state: State<'_, AppState>,
    mod_id: String,
) -> Result<(), String> {
    cmd(crate::nexus::open_mod_translations(&state.root(), &mod_id))
}

/// Nexus has no direct "original mod -> translation mod" relation, so this
/// searches the original name plus the Translation and language tags and
/// returns the candidates for the user to pick from.
#[tauri::command(async)]
pub fn nexus_search_translations(
    state: State<'_, AppState>,
    name: String,
    language: String,
) -> Result<crate::nexus::NexusSearchResult, String> {
    cmd(crate::nexus::search_translation_mods(
        &state.root(),
        &name,
        &language,
    ))
}

#[tauri::command(async)]
pub fn nexus_open_api_key_page(state: State<'_, AppState>) -> Result<(), String> {
    cmd(crate::nexus::open_api_key_page(&state.root()))
}

#[tauri::command(async)]
pub fn translate_texts(
    state: State<'_, AppState>,
    engine: String,
    target: String,
    texts: Vec<String>,
) -> Result<crate::translate::TranslateResult, String> {
    cmd(crate::translate::translate_texts(
        &state.root(),
        &engine,
        &target,
        &texts,
    ))
}

#[tauri::command(async)]
pub fn translate_test(
    state: State<'_, AppState>,
    engine: String,
    target: String,
) -> Result<String, String> {
    cmd(crate::translate::test_engine(
        &state.root(),
        &engine,
        &target,
    ))
}

#[tauri::command(async)]
pub fn clear_translation_cache(state: State<'_, AppState>) -> Result<(), String> {
    cmd(crate::translate::clear_cache(&state.root()))
}

#[tauri::command]
pub fn export_instance_config(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    let store = store(&state);
    let manifest = cmd(crate::manifest::export(&store, &id))?;
    let default_name = crate::manifest::default_file_name(&manifest.name);
    let Some(mut path) = rfd::FileDialog::new()
        .set_title(crate::tr!("导出实例配置"))
        .set_file_name(default_name.as_str())
        .add_filter(crate::tr!("实例配置"), &["json"])
        .save_file()
    else {
        return Ok(None);
    };
    if path.extension().is_none() {
        path.set_extension("json");
    }
    let text = cmd(serde_json::to_string_pretty(&manifest).map_err(|error| {
        crate::error::AppError::msg(crate::tr!("无法生成配置内容：{}", error))
    }))?;
    cmd(crate::util::write_text(&path, &text))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn pick_instance_config(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<crate::model::InstanceConfigPick>, String> {
    let store = store(&state);
    let Some(path) = rfd::FileDialog::new()
        .set_title(crate::tr!("选择实例配置文件"))
        .add_filter(crate::tr!("实例配置"), &["json"])
        .pick_file()
    else {
        return Ok(None);
    };
    let manifest = cmd(crate::manifest::read_file(&path))?;
    let preview = cmd(crate::manifest::preview(&store, &id, &manifest))?;
    Ok(Some(crate::model::InstanceConfigPick {
        path: path.to_string_lossy().to_string(),
        preview,
    }))
}

#[tauri::command(async)]
pub fn import_instance_config(
    state: State<'_, AppState>,
    id: String,
    path: String,
    import_ini: bool,
) -> Result<crate::model::InstanceImportResult, String> {
    cmd(crate::manifest::import_path(
        &store(&state),
        &id,
        Path::new(&path),
        import_ini,
    ))
}

/// Opens the save dialog for a full instance export and returns the chosen
/// destination. The actual packaging happens in `export_instance_package`.
#[tauri::command]
pub fn pick_instance_package(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<String>, String> {
    let store = store(&state);
    let meta = cmd(store.load_meta(&id))?;
    cmd(store.ensure_mutable(&id))?;
    let default_name = crate::package::default_file_name(&meta.name);
    let Some(mut path) = rfd::FileDialog::new()
        .set_title(crate::tr!("导出全部内容"))
        .set_file_name(default_name.as_str())
        .add_filter(crate::tr!("ZIP 压缩包"), &["zip"])
        .save_file()
    else {
        return Ok(None);
    };
    if path.extension().is_none() {
        path.set_extension("zip");
    }
    Ok(Some(path.to_string_lossy().to_string()))
}

/// Emits `instance-export-progress` for the full-export progress bar. Events
/// are throttled to one per 120 ms (plus the final one).
fn instance_export_progress(
    app: tauri::AppHandle,
    archive_path: String,
) -> impl FnMut(u64, u64, usize, usize) {
    let last = std::cell::Cell::new(0i64);
    move |done: u64, total: u64, done_files: usize, total_files: usize| {
        let now = crate::util::now_ms();
        if done < total && now.saturating_sub(last.get()) < 120 {
            return;
        }
        last.set(now);
        let _ = app.emit(
            "instance-export-progress",
            crate::model::InstanceExportProgress {
                archive_path: archive_path.clone(),
                done_bytes: done,
                total_bytes: total,
                done_files,
                total_files,
            },
        );
    }
}

#[tauri::command(async)]
pub fn export_instance_package(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<crate::model::InstancePackageExport, String> {
    let store = store(&state);
    let progress = instance_export_progress(app, path.clone());
    cmd(crate::package::export(
        &store,
        &id,
        Path::new(&path),
        Some(progress),
    ))
}

/// Opens the file dialog for a full instance package (`.zip`) and returns the
/// chosen path with a preview of what importing it would replace in the current
/// instance.
#[tauri::command]
pub fn pick_instance_package_import(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<crate::model::InstancePackagePick>, String> {
    let store = store(&state);
    cmd(store.ensure_mutable(&id))?;
    cmd(store.load_meta(&id))?;
    let Some(path) = rfd::FileDialog::new()
        .set_title(crate::tr!("导入全部内容"))
        .add_filter(crate::tr!("实例包 ZIP"), &["zip"])
        .pick_file()
    else {
        return Ok(None);
    };
    let preview = cmd(crate::package::preview(&store, &id, &path))?;
    Ok(Some(crate::model::InstancePackagePick {
        path: path.to_string_lossy().to_string(),
        preview,
    }))
}

/// Emits `instance-import-progress` for the full-import progress bar. Events
/// are throttled to one per 120 ms (plus the final one).
fn instance_import_progress(
    app: tauri::AppHandle,
    archive_path: String,
) -> impl FnMut(u64, u64, usize, usize) {
    let last = std::cell::Cell::new(0i64);
    move |done: u64, total: u64, done_files: usize, total_files: usize| {
        let now = crate::util::now_ms();
        if done < total && now.saturating_sub(last.get()) < 120 {
            return;
        }
        last.set(now);
        let _ = app.emit(
            "instance-import-progress",
            crate::model::InstanceImportProgress {
                archive_path: archive_path.clone(),
                done_bytes: done,
                total_bytes: total,
                done_files,
                total_files,
            },
        );
    }
}

#[tauri::command(async)]
pub fn import_instance_package(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<crate::model::InstancePackageImportResult, String> {
    let store = store(&state);
    cmd(store.ensure_mutable(&id))?;
    let progress = instance_import_progress(app, path.clone());
    cmd(crate::package::import(
        &store,
        &id,
        Path::new(&path),
        Some(progress),
    ))
}

#[tauri::command(async)]
pub fn get_storage_usage(state: State<'_, AppState>) -> Result<crate::model::StorageUsage, String> {
    Ok(crate::storage::usage(&store(&state)))
}

#[tauri::command(async)]
pub fn clear_temp_files(
    state: State<'_, AppState>,
) -> Result<crate::model::StorageCleanupResult, String> {
    cmd(crate::storage::clear_temp(&store(&state)))
}

#[tauri::command(async)]
pub fn clear_translation_cache_usage(
    state: State<'_, AppState>,
) -> Result<crate::model::StorageCleanupResult, String> {
    cmd(crate::storage::clear_translation_cache(&store(&state)))
}

#[tauri::command(async)]
pub fn clear_instance_logs(
    state: State<'_, AppState>,
    id: String,
) -> Result<crate::model::StorageCleanupResult, String> {
    cmd(crate::storage::clear_logs(&store(&state), &id))
}

#[tauri::command(async)]
pub fn clear_auto_backups(
    state: State<'_, AppState>,
    id: String,
) -> Result<crate::model::StorageCleanupResult, String> {
    cmd(crate::storage::clear_auto_backups(&store(&state), &id))
}

#[tauri::command(async)]
pub fn clear_conflict_cache(
    state: State<'_, AppState>,
    id: String,
) -> Result<crate::model::StorageCleanupResult, String> {
    cmd(crate::storage::clear_conflict_cache(&store(&state), &id))
}

// ---------- AI 助手 ----------

#[tauri::command(async)]
pub fn ai_get_settings(state: State<'_, AppState>) -> Result<crate::ai::AiSettingsView, String> {
    Ok(crate::ai::settings_view(&state.root()))
}

#[tauri::command(async)]
pub fn ai_save_provider(
    state: State<'_, AppState>,
    input: crate::ai::AiProviderInput,
) -> Result<crate::ai::AiSettingsView, String> {
    cmd(crate::ai::save_provider(&state.root(), input))
}

#[tauri::command(async)]
pub fn ai_delete_provider(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<crate::ai::AiSettingsView, String> {
    cmd(crate::ai::delete_provider(&state.root(), &provider_id))
}

#[tauri::command(async)]
pub fn ai_fetch_models(
    state: State<'_, AppState>,
    provider_id: String,
) -> Result<Vec<crate::ai::AiModelInfo>, String> {
    cmd(crate::ai::fetch_models(&state.root(), &provider_id))
}

#[tauri::command(async)]
pub fn ai_fetch_models_preview(
    state: State<'_, AppState>,
    input: crate::ai::AiProviderInput,
) -> Result<Vec<crate::ai::AiModelInfo>, String> {
    cmd(crate::ai::fetch_models_preview(&state.root(), input))
}

#[tauri::command(async)]
pub fn ai_save_models(
    state: State<'_, AppState>,
    provider_id: String,
    models: Vec<crate::ai::AiModelInfo>,
) -> Result<crate::ai::AiSettingsView, String> {
    cmd(crate::ai::save_models(&state.root(), &provider_id, models))
}

#[tauri::command(async)]
pub fn ai_set_active_model(
    state: State<'_, AppState>,
    model: Option<String>,
) -> Result<crate::ai::AiSettingsView, String> {
    cmd(crate::ai::set_active_model(&state.root(), model))
}

#[tauri::command(async)]
pub fn ai_set_thinking_effort(
    state: State<'_, AppState>,
    effort: Option<String>,
) -> Result<crate::ai::AiSettingsView, String> {
    cmd(crate::ai::set_thinking_effort(&state.root(), effort.as_deref()))
}

#[tauri::command(async)]
pub fn ai_list_conversations(
    state: State<'_, AppState>,
) -> Result<Vec<crate::ai::AiConversationSummary>, String> {
    Ok(crate::ai::list_conversations(&state.root()))
}

#[tauri::command(async)]
pub fn ai_get_conversation(
    state: State<'_, AppState>,
    id: String,
) -> Result<crate::ai::AiConversation, String> {
    cmd(crate::ai::get_conversation(&state.root(), &id))
}

#[tauri::command(async)]
pub fn ai_delete_conversation(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    cmd(crate::ai::delete_conversation(&state.root(), &id))
}

#[tauri::command(async)]
pub fn ai_send_message(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
    model: Option<String>,
    text: String,
    images: Option<Vec<String>>,
) -> Result<crate::ai::AiChatResult, String> {
    let root = state.root();
    cmd((|| {
        let reference = crate::ai::resolve_model(&root, model.as_deref())?;
        crate::ai::send_message(
            &root,
            conversation_id.as_deref(),
            &reference,
            &text,
            &images.unwrap_or_default(),
        )
    })())
}

#[tauri::command(async)]
pub fn ai_send_message_stream(
    state: State<'_, AppState>,
    conversation_id: Option<String>,
    model: Option<String>,
    text: String,
    images: Option<Vec<String>>,
    on_event: tauri::ipc::Channel<serde_json::Value>,
) -> Result<crate::ai::AiChatResult, String> {
    let root = state.root();
    cmd((|| {
        let reference = crate::ai::resolve_model(&root, model.as_deref())?;
        crate::ai::send_message_stream(
            &root,
            conversation_id.as_deref(),
            &reference,
            &text,
            &images.unwrap_or_default(),
            &mut |event| {
                let payload = match event {
                    crate::ai::AiStreamEvent::Content(delta) => {
                        serde_json::json!({"kind": "content", "delta": delta})
                    }
                    crate::ai::AiStreamEvent::Reasoning(delta) => {
                        serde_json::json!({"kind": "reasoning", "delta": delta})
                    }
                    crate::ai::AiStreamEvent::Reset => {
                        serde_json::json!({"kind": "reset"})
                    }
                    crate::ai::AiStreamEvent::Tool(label) => {
                        serde_json::json!({"kind": "tool", "label": label})
                    }
                };
                let _ = on_event.send(payload);
            },
        )
    })())
}

#[tauri::command(async)]
pub fn ai_recommend_mods(
    state: State<'_, AppState>,
    request: Option<String>,
) -> Result<crate::ai::AiRecommendationResult, String> {
    let root = state.root();
    cmd((|| {
        let reference = crate::ai::recommend_model(&root)?;
        crate::ai::recommend_mods(&root, request.as_deref().unwrap_or(""), &reference)
    })())
}
