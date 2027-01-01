    mod ai;
    mod archive;
mod base;
mod commands;
mod conflicts;
mod datadir;
mod diagnostics;
mod error;
mod favorites;
mod fomod;
mod http;
mod i18n;
mod inifile;
mod launch;
mod manifest;
mod model;
mod nexus;
mod package;
mod playstats;
mod plugins;
mod presets;
mod report;
mod runtime;
mod saves;
mod secrets;
mod snapshots;
mod storage;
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
    let root = Store::default_root();
    if let Err(error) = Store::new(root.clone()).ensure_root() {
        eprintln!(
            "{} {}: {error}",
            crate::tr!("无法创建启动器数据目录"),
            root.display()
        );
    }

    tauri::Builder::default()
        // Ensure only one launcher instance runs. A second launch focuses the
        // existing window instead of opening another one.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            let state = app.state::<AppState>();
            crate::runtime::recover_sessions(&state.root());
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
            commands::get_play_stats,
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
            commands::read_save_cover,
            commands::get_latest_save_detail,
            commands::get_save_detail,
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
            commands::nexus_search_mods,
            commands::nexus_list_categories,
            commands::nexus_list_tags,
            commands::nexus_list_languages,
            commands::nexus_random_mods,
            commands::list_mod_favorites,
            commands::create_mod_favorite_collection,
            commands::rename_mod_favorite_collection,
            commands::delete_mod_favorite_collection,
            commands::remove_mods_from_favorites,
            commands::set_mod_favorite_collections,
            commands::nexus_get_mod,
            commands::nexus_list_mod_files,
            commands::nexus_get_dependencies,
            commands::nexus_open_mod_page,
            commands::nexus_open_mod_website,
            commands::nexus_open_mod_translations,
            commands::nexus_search_translations,
            commands::nexus_open_api_key_page,
            commands::translate_texts,
            commands::translate_test,
            commands::clear_translation_cache,
            commands::export_instance_config,
            commands::pick_instance_config,
            commands::import_instance_config,
            commands::pick_instance_package,
            commands::export_instance_package,
            commands::pick_instance_package_import,
            commands::import_instance_package,
            commands::get_storage_usage,
            commands::clear_temp_files,
            commands::clear_translation_cache_usage,
            commands::clear_instance_logs,
            commands::clear_auto_backups,
            commands::clear_conflict_cache,
            commands::ai_get_settings,
            commands::ai_save_provider,
            commands::ai_delete_provider,
            commands::ai_fetch_models,
            commands::ai_fetch_models_preview,
            commands::ai_save_models,
        commands::ai_set_active_model,
        commands::ai_set_thinking_effort,
            commands::ai_list_conversations,
            commands::ai_get_conversation,
            commands::ai_delete_conversation,
        commands::ai_send_message,
        commands::ai_send_message_stream,
            commands::ai_recommend_mods,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
