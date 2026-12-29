mod archive;
mod base;
mod commands;
mod conflicts;
mod datadir;
mod diagnostics;
mod error;
mod fomod;
mod http;
mod i18n;
mod inifile;
mod launch;
mod model;
mod nexus;
mod nexus_download;
mod plugins;
mod presets;
mod report;
mod runtime;
mod saves;
mod secrets;
mod snapshots;
mod store;
mod tools;
mod translate;
mod update;
mod util;

use commands::AppState;
use store::Store;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // A second launch caused by an nxm:// link is forwarded to the running
    // launcher and exits immediately. The registered command line also
    // carries `--nxm-port <port>` because the listener may have fallen back
    // to a random port when an older launcher still held the default one.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut nxm_forward_port: Option<u16> = None;
    for index in 0..args.len() {
        if args[index] == "--nxm-port" {
            nxm_forward_port = args.get(index + 1).and_then(|value| value.parse().ok());
        }
    }
    for arg in &args {
        if arg.starts_with("nxm://") {
            let port = nxm_forward_port.unwrap_or(crate::nexus_download::NXM_PORT);
            if crate::nexus_download::forward_nxm(port, arg) {
                std::process::exit(0);
            }
            crate::nexus_download::push_initial_nxm(arg);
        }
    }
    let root = Store::default_root();
    if let Err(error) = Store::new(root.clone()).ensure_root() {
        eprintln!(
            "{} {}: {error}",
            crate::tr!("无法创建启动器数据目录"),
            root.display()
        );
    }

    tauri::Builder::default()
        .setup(|app| {
            let state = app.state::<AppState>();
            crate::runtime::recover_sessions(&state.root());
            crate::nexus_download::start_nxm_listener(app.handle().clone());
            for url in crate::nexus_download::take_initial_nxm() {
                let _ = crate::nexus_download::handle_nxm(app.handle(), &url);
            }
            // Fallback: if the frontend never signals readiness, still show the
            // main window after a short delay instead of leaving it hidden.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(3500));
                if let Some(window) = handle.get_webview_window("main") {
                    if !window.is_visible().unwrap_or(false) {
                        let _ = window.show();
                    }
                }
            });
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
            commands::read_fomod_image,
            commands::install_mod_with,
            commands::install_mod_fomod,
            commands::set_mod_enabled,
            commands::get_mod_conflicts,
            commands::get_plugin_order,
            commands::reorder_plugins,
            commands::set_plugin_enabled,
            commands::auto_sort_plugins,
            commands::list_order_snapshots,
            commands::create_order_snapshot,
            commands::restore_order_snapshot,
            commands::delete_order_snapshot,
            commands::set_global_auto_snapshot_keep,
            commands::set_instance_auto_snapshot_keep,
            commands::list_presets,
            commands::create_preset,
            commands::apply_preset,
            commands::overwrite_preset,
            commands::edit_preset,
            commands::delete_preset,
            commands::list_tools,
            commands::save_tool,
            commands::delete_tool,
            commands::run_tool,
            commands::list_tool_runs,
            commands::install_pandora,
            commands::pick_program,
            commands::move_mod,
            commands::reorder_mods,
            commands::remove_mod,
            commands::launch_instance,
            commands::backup_saves,
            commands::import_saves,
            commands::delete_save,
            commands::delete_all_saves,
            commands::update_save_backup_settings,
            commands::rename_backup,
            commands::delete_backup,
            commands::restore_backup,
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
            commands::preflight_instance,
            commands::get_error_center,
            commands::set_papyrus_logging,
            commands::set_language,
            commands::get_mod_browser_settings,
            commands::save_mod_browser_settings,
            commands::clear_mod_browser_secret,
            commands::nexus_pick_download_dir,
            commands::nexus_search_mods,
            commands::nexus_get_mod,
            commands::nexus_list_mod_files,
            commands::nexus_get_dependencies,
            commands::nexus_test_key,
            commands::nexus_register_nxm,
            commands::nexus_nxm_status,
            commands::nexus_open_mod_page,
            commands::nexus_open_url,
            commands::nexus_start_download,
            commands::nexus_list_tasks,
            commands::nexus_cancel_task,
            commands::nexus_remove_task,
            commands::nexus_install_fomod_item,
            commands::nexus_open_task_page,
            commands::translate_texts,
            commands::translate_test,
            commands::clear_translation_cache,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
