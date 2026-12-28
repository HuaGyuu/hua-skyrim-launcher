mod archive;
mod base;
mod commands;
mod datadir;
mod error;
mod inifile;
mod launch;
mod model;
mod plugins;
mod report;
mod runtime;
mod saves;
mod store;
mod update;
mod util;

use commands::AppState;
use store::Store;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let root = Store::default_root();
    if let Err(error) = Store::new(root.clone()).ensure_root() {
        eprintln!("无法创建启动器数据目录 {}：{error}", root.display());
    }

    tauri::Builder::default()
        .setup(|app| {
            let state = app.state::<AppState>();
            crate::runtime::recover_sessions(&state.root());
            Ok(())
        })
        .manage(AppState::new(root))
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard,
            commands::pick_folder,
            commands::pick_archives,
            commands::register_base,
            commands::scan_bases,
            commands::create_instance,
            commands::clone_instance,
            commands::get_instance,
            commands::update_instance,
            commands::delete_instance,
            commands::install_mod,
            commands::scan_archive,
            commands::install_mod_with,
            commands::set_mod_enabled,
            commands::move_mod,
            commands::remove_mod,
            commands::launch_instance,
            commands::backup_saves,
            commands::import_saves,
            commands::repair_missing_masters,
            commands::export_error_report,
            commands::open_report_folder,
            commands::read_latest_log,
            commands::open_instance_folder,
            commands::open_saves_folder,
            commands::open_data_folder,
            commands::open_base_folder,
            commands::get_runtime_status,
            commands::stop_game,
            commands::check_update,
            commands::download_update,
            commands::install_update,
            commands::open_release_page,
            commands::get_data_dir_info,
            commands::pick_data_dir,
            commands::change_data_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
