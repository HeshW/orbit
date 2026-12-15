//! Orbit backend: Tauri builder, shared state and command registration.

pub mod actions;
pub mod apps;
pub mod autoruns;
pub mod boost;
pub mod cleanup;
pub mod debloat;
pub mod defender;
pub mod drivers;
pub mod gpu;
pub mod health;
pub mod history;
pub mod icons;
pub mod impact;
pub mod model;
pub mod network;
pub mod netusage;
pub mod pdh;
pub mod rig;
pub mod rules;
pub mod sampler;
pub mod search;
pub mod security;
pub mod sensors;
pub mod services;
pub mod shell;
pub mod startup;
pub mod tools;
pub mod updates;
pub mod users;
pub mod winenum;
pub mod winnames;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Manager};

pub use sampler::AppState;

/// Builds and runs the Orbit application. Called from `main.rs`.
/// `orbit.exe --measure-startup` (scheduled by "Measure at next sign-in")
/// opens no window: it measures startup impact, writes the result and exits.
pub fn run() {
    if std::env::args().skip(1).any(|a| a == impact::MEASURE_FLAG) {
        impact::run_measurement();
        return;
    }
    let context = tauri::generate_context!();
    let identifier = context.config().identifier.clone();
    shell::configure(tauri::Builder::default(), &identifier)
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::default())
        .manage(model::SuspendedSet(Default::default()))
        .manage(icons::IconCache(Default::default()))
        .invoke_handler(tauri::generate_handler![
            // core
            sampler::get_snapshot,
            sampler::get_static_info,
            sampler::set_sampling,
            // actions
            actions::end_task,
            actions::end_tree,
            actions::suspend_process,
            actions::resume_process,
            actions::get_priority,
            actions::set_priority,
            actions::get_process_details,
            actions::open_location,
            actions::search_online,
            actions::open_url,
            actions::restart_as_admin,
            actions::export_report,
            actions::restart_process,
            actions::run_task,
            actions::get_affinity,
            actions::set_affinity,
            actions::show_properties,
            // icons
            icons::get_icons,
            // startup
            startup::list_startup,
            startup::set_startup_enabled,
            startup::get_startup_measure,
            startup::schedule_startup_measure,
            startup::cancel_startup_measure,
            // uninstall apps (v1.7)
            apps::list_installed_apps,
            apps::uninstall_app,
            // services
            services::list_services,
            services::process_services,
            services::control_service,
            // updates
            updates::check_update,
            updates::install_update,
            // security (v0.4)
            security::get_signatures,
            security::security_scan,
            security::file_sha256,
            security::get_process_modules,
            security::get_process_environment,
            // autoruns (v0.4)
            autoruns::list_autoruns,
            // network (v0.4)
            network::list_connections,
            network::per_app_network_status,
            netusage::get_network_usage,
            // users (v0.4)
            users::list_sessions,
            users::session_action,
            // history (v0.4)
            history::get_history,
            history::clear_history,
            history::set_history_enabled,
            history::remove_history_app,
            // tools (v0.4)
            tools::find_file_lockers,
            // shell (v0.4)
            shell::get_shell_state,
            shell::set_autostart,
            shell::set_hotkey_enabled,
            shell::toggle_mini,
            // optimize: health (v0.5)
            health::get_health_report,
            health::get_update_status,
            health::get_startup_suggestions,
            health::open_settings_page,
            // optimize: cleanup (v0.5)
            cleanup::cleanup_scan,
            cleanup::cleanup_clean,
            cleanup::cleanup_cancel,
            cleanup::cleanup_drives,
            cleanup::cleanup_folder_sizes,
            // storage: delete to the Recycle Bin (v1.8)
            cleanup::recycle::storage_delete_check,
            cleanup::recycle::storage_recycle,
            // optimize: cleanup, developer leftovers and their hold (v1.2)
            cleanup::devleft::devleft_state,
            cleanup::devleft::devleft_add_folder,
            cleanup::devleft::devleft_remove_folder,
            cleanup::devleft::devleft_scan,
            cleanup::devleft::devleft_hold,
            cleanup::devleft::devleft_restore,
            cleanup::devleft::devleft_delete_held,
            // optimize: boost (v0.5)
            boost::boost_status,
            boost::boost_configure,
            boost::boost_start,
            boost::boost_stop,
            boost::boost_suggestions,
            boost::boost_pick_exe,
            // optimize: drivers (v0.5)
            drivers::list_drivers,
            drivers::get_driver_updates,
            drivers::install_driver_update,
            // graphics adapters (v0.6)
            gpu::get_gpu_info,
            // my rig (v0.6)
            rig::get_rig_specs,
            // malware scan through Microsoft Defender (v0.6)
            defender::defender_status,
            defender::defender_scan,
            defender::defender_cancel,
            defender::defender_pick_target,
            defender::open_windows_security,
            // optimize: guided debloat (v0.6)
            debloat::debloat_analyze,
            debloat::debloat_preview,
            debloat::debloat_apply,
            debloat::debloat_changes,
            debloat::debloat_undo,
            debloat::debloat_undo_all,
            // optimize: per-app rules (v0.9)
            rules::rules_list,
            rules::rules_check,
            rules::rules_create,
            rules::rules_update,
            rules::rules_delete,
            rules::rules_set_enabled,
            rules::rules_reset,
            rules::rules_export,
            rules::rules_import,
            rules::rules_log,
            rules::rules_status,
            rules::rules_pick_exe,
            // file search in the palette (v1.4)
            search::file_search,
            search::file_search_status,
            search::file_search_open,
            search::keyboard_layouts,
        ])
        .setup(|app| {
            history::init(app.handle());
            // Before the sampler: restores a boost a crash left on.
            boost::init(app.handle());
            rules::init(app.handle());
            // Deletes held Developer leftovers past 7 days, now and daily.
            cleanup::devleft::init();
            sampler::start(app.handle().clone());
            shell::setup(app.handle());
            startup::start_watch(app.handle().clone());
            if let Some(window) = app.get_webview_window("main") {
                hide_webview_when_minimized(&window);
            }
            Ok(())
        })
        .build(context)
        .expect("Orbit failed to start")
        .run(|app, event| {
            // Closing the window, app.exit(0) and Restart as administrator all
            // end here.
            if let tauri::RunEvent::Exit = event {
                exit_cleanup(app);
            }
        });
}

/// What has to happen before the process goes: save the shell prefs and
/// take the tray icon down, undo Boost (priorities, paused apps, power plan),
/// wake whatever Orbit suspended, stop a running Defender scan, stop the network
/// trace session (it outlives the process otherwise), let the sensor thread
/// shut NVML down and write pending app history. Runs on RunEvent::Exit and right before an update's installer
/// ends the process (no RunEvent::Exit then). Every step is safe to repeat.
pub(crate) fn exit_cleanup(app: &AppHandle) {
    shell::on_exit(app);
    boost::on_exit(app);
    actions::resume_all(app);
    defender::on_exit();
    network::shutdown();
    sensors::on_exit();
    history::flush();
    netusage::flush();
}

/// Minimizing does not tell WebView2 it is hidden, so it would keep drawing
/// frames and running timers at full rate. Windows sends a 0x0 resize on
/// minimize and a normal one on restore; on each change, set the WebView2
/// controller's visibility so the page reports `document.hidden`, stops
/// producing frames and throttles timers while minimized.
fn hide_webview_when_minimized(window: &tauri::WebviewWindow) {
    let hidden = Arc::new(AtomicBool::new(false));
    let w = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Resized(_) = event {
            let minimized = w.is_minimized().unwrap_or(false);
            if hidden.swap(minimized, Ordering::Relaxed) != minimized {
                let _ = w.with_webview(move |pw| {
                    // SAFETY: runs on the main thread with the live controller.
                    unsafe {
                        let _ = pw.controller().SetIsVisible(!minimized);
                    }
                });
            }
        }
    });
}
