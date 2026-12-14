#![windows_subsystem = "windows"]

mod ai_engine;
mod ai_monitor;
mod config;
mod discovery;
mod models;
mod monitor;
mod smart_memory;
mod tray;
mod updater;
mod win32;

use config::SharedState;
use models::{
    AppEntry, AppRule, AppSettings, InitialStatePayload, KeyboardLayoutInfo,
    SmartMemoryItemPayload, UpdateInfoPayload,
};
use std::sync::Arc;
use tauri::{AppHandle, Manager, State, WindowEvent};

#[tauri::command]
fn get_initial_state(
    state: State<'_, Arc<SharedState>>,
    update_state: State<'_, Arc<updater::UpdateState>>,
) -> Result<InitialStatePayload, String> {
    let layouts = win32::get_installed_keyboard_layouts();
    if let Ok(mut l) = state.layouts.lock() {
        *l = layouts.clone();
    }

    let mut cfg = state.config.lock().map_err(|e| e.to_string())?.clone();
    cfg.settings.start_with_windows = win32::is_autostart_enabled();

    let smart_memory_count = smart_memory::count_learned_words(&cfg);
    let apps = discovery::discover_apps(&cfg);
    let active_window = state
        .last_active
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    let available_update = update_state
        .latest_update
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let just_updated_to = update_state
        .just_updated_to
        .lock()
        .ok()
        .and_then(|mut g| g.take());

    Ok(InitialStatePayload {
        app_version: updater::APP_VERSION.to_string(),
        settings: cfg.settings,
        layouts,
        apps,
        active_window,
        is_admin: win32::is_running_as_admin(),
        smart_memory_count,
        available_update,
        just_updated_to,
    })
}

#[tauri::command]
fn scan_apps(state: State<'_, Arc<SharedState>>) -> Result<Vec<AppEntry>, String> {
    let cfg = state.config.lock().map_err(|e| e.to_string())?.clone();
    Ok(discovery::discover_apps(&cfg))
}

#[tauri::command]
fn get_layouts(state: State<'_, Arc<SharedState>>) -> Result<Vec<KeyboardLayoutInfo>, String> {
    let layouts = win32::get_installed_keyboard_layouts();
    if let Ok(mut l) = state.layouts.lock() {
        *l = layouts.clone();
    }
    Ok(layouts)
}

#[tauri::command]
fn set_app_rule(
    state: State<'_, Arc<SharedState>>,
    name: String,
    exe_name: String,
    exe_path: String,
    target_hkl: Option<String>,
    is_custom: bool,
) -> Result<(), String> {
    let res = {
        let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
        match target_hkl {
            Some(hkl) if !hkl.is_empty() => {
                let rule = AppRule {
                    name,
                    exe_name: exe_name.to_lowercase(),
                    exe_path,
                    target_hkl: hkl,
                    is_custom,
                };
                config::set_rule(&mut cfg, rule)
            }
            _ => config::remove_rule(&mut cfg, &exe_name),
        }
    };
    ai_monitor::sync_ai_enabled_flag(&state);
    res
}

#[tauri::command]
fn add_custom_app(
    state: State<'_, Arc<SharedState>>,
    exe_path: String,
    target_hkl: Option<String>,
) -> Result<AppEntry, String> {
    let entry = discovery::build_custom_app_entry(&exe_path, target_hkl.clone())?;
    if let Some(hkl) = target_hkl {
        if !hkl.is_empty() {
            let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
            let rule = AppRule {
                name: entry.name.clone(),
                exe_name: entry.exe_name.clone(),
                exe_path: entry.exe_path.clone(),
                target_hkl: hkl,
                is_custom: true,
            };
            config::set_rule(&mut cfg, rule)?;
        }
    }
    ai_monitor::sync_ai_enabled_flag(&state);
    Ok(entry)
}

#[tauri::command]
fn update_settings(
    state: State<'_, Arc<SharedState>>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    win32::set_autostart(settings.start_with_windows)?;

    {
        let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
        config::update_settings(&mut cfg, settings.clone())?;
    }
    ai_monitor::sync_ai_enabled_flag(&state);
    Ok(settings)
}

#[tauri::command]
fn clear_smart_memory(state: State<'_, Arc<SharedState>>) -> Result<usize, String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    cfg.smart_memory.clear();
    config::save_config(&cfg)?;
    Ok(0)
}

#[tauri::command]
fn get_smart_memory_entries(
    state: State<'_, Arc<SharedState>>,
) -> Result<Vec<SmartMemoryItemPayload>, String> {
    let cfg = state.config.lock().map_err(|e| e.to_string())?;
    Ok(smart_memory::list_entries(&cfg))
}

#[tauri::command]
fn add_smart_memory_word(
    state: State<'_, Arc<SharedState>>,
    word: String,
    script: Option<String>,
) -> Result<Vec<SmartMemoryItemPayload>, String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    smart_memory::add_manual_word(&mut cfg, &word, script.as_deref())?;
    config::save_config(&cfg)?;
    Ok(smart_memory::list_entries(&cfg))
}

#[tauri::command]
fn update_smart_memory_word(
    state: State<'_, Arc<SharedState>>,
    old_key: String,
    new_word: String,
    script: Option<String>,
) -> Result<Vec<SmartMemoryItemPayload>, String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    smart_memory::update_word(&mut cfg, &old_key, &new_word, script.as_deref())?;
    config::save_config(&cfg)?;
    Ok(smart_memory::list_entries(&cfg))
}

#[tauri::command]
fn delete_smart_memory_word(
    state: State<'_, Arc<SharedState>>,
    key: String,
) -> Result<Vec<SmartMemoryItemPayload>, String> {
    let mut cfg = state.config.lock().map_err(|e| e.to_string())?;
    smart_memory::delete_word(&mut cfg, &key);
    config::save_config(&cfg)?;
    Ok(smart_memory::list_entries(&cfg))
}

#[tauri::command]
async fn check_for_updates(
    update_state: State<'_, Arc<updater::UpdateState>>,
) -> Result<Option<UpdateInfoPayload>, String> {
    let state_arc = update_state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let res = updater::check_github_for_update_once()?;
        if let Some(ref info) = res {
            if let Ok(mut g) = state_arc.latest_update.lock() {
                *g = Some(info.clone());
            }
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    update_state: State<'_, Arc<updater::UpdateState>>,
) -> Result<(), String> {
    let state_arc = update_state.inner().clone();
    let info = state_arc
        .latest_update
        .lock()
        .map_err(|e| e.to_string())?
        .clone()
        .ok_or_else(|| "لا يوجد تحديث جاهز للتثبيت".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_install_update(info, app, state_arc)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    config::install_panic_hook();

    let args: Vec<String> = std::env::args().collect();

    let just_updated_ver = args
        .windows(2)
        .find(|w| w[0] == "--just-updated")
        .map(|w| w[1].clone());
    let just_installed_from = args
        .windows(2)
        .find(|w| w[0] == "--just-installed-from")
        .map(|w| w[1].clone());
    let no_relocate = args.iter().any(|a| a == "--no-relocate");

    // Fallback runtime elevation check ONLY if Windows CompatLayer bypassed app.manifest requireAdministrator.
    let elevated_attempted = args.iter().any(|a| a == "--elevated-Attempted");
    if !win32::is_running_as_admin() && !elevated_attempted {
        let rec = config::load_installation_record();
        if just_updated_ver.is_none()
            && just_installed_from.is_none()
            && !updater::is_newer_version(&rec.version, updater::APP_VERSION)
            && win32::try_activate_if_already_running()
        {
            config::append_startup_log("Activated existing elevated instance without UAC re-prompt.");
            return;
        }
        if win32::relaunch_as_admin() {
            config::append_startup_log("Relaunched with Administrator elevation; parent exiting.");
            return;
        }
        config::append_startup_log(
            "Elevation declined or unavailable; continuing in standard user mode.",
        );
    }

    // Reconcile single-instance activation vs. clean in-place version upgrade:
    // - Same version running -> brings existing window to front and exits.
    // - Newer version opened -> cooperatively stops old running version, upgrades existing path in-place, and cleans up old copies!
    let stopped_old_paths = match win32::reconcile_version_and_single_instance(
        just_updated_ver.as_deref(),
        just_installed_from.as_deref(),
        no_relocate,
    ) {
        win32::StartupInstanceDecision::ExitActivatedExisting => {
            config::append_startup_log(
                "Same/newer version already running; brought existing window to front and exited.",
            );
            return;
        }
        win32::StartupInstanceDecision::ExitUpgradedExistingPath => {
            config::append_startup_log(
                "Upgraded existing installed KeySwitch.exe in-place and launched it; temporary copy exiting.",
            );
            return;
        }
        win32::StartupInstanceDecision::ContinueAsPrimary { stopped_old_paths } => stopped_old_paths,
    };

    if just_updated_ver.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }

    // Atomically acquire and hold the Win32 single-instance mutex for the lifetime of this process.
    if !win32::acquire_single_instance(just_updated_ver.is_some() || !stopped_old_paths.is_empty()) {
        config::append_startup_log(
            "Concurrent startup lost mutex race; existing instance activated, exiting cleanly.",
        );
        return;
    }

    config::append_startup_log(&format!(
        "Primary KeySwitch v{} starting (admin={}, args={:?})",
        updater::APP_VERSION,
        win32::is_running_as_admin(),
        args
    ));

    updater::cleanup_leftover_update_files();
    win32::spawn_post_startup_cleanup_and_system_sync(just_installed_from, stopped_old_paths);

    let start_minimized_arg = args.iter().any(|a| a == "--minimized");
    let autostart_arg = args.iter().any(|a| a == "--autostart");

    let mut loaded_config = config::load_config();
    loaded_config.settings.start_with_windows = win32::is_autostart_enabled();

    // Manual user launches (no --minimized / --autostart CLI flag) ALWAYS open the Dashboard window!
    // Only automatic Windows Startup (--autostart with start_minimized=true, or explicit --minimized) starts hidden.
    let should_hide_on_start = just_updated_ver.is_none()
        && (start_minimized_arg || (autostart_arg && loaded_config.settings.start_minimized));

    let layouts = win32::get_installed_keyboard_layouts();
    let shared_state = Arc::new(SharedState::new(loaded_config, layouts));
    let update_state = Arc::new(updater::UpdateState {
        latest_update: std::sync::Mutex::new(None),
        is_downloading: std::sync::Mutex::new(false),
        just_updated_to: std::sync::Mutex::new(just_updated_ver),
    });

    let state_for_setup = shared_state.clone();
    let update_state_for_setup = update_state.clone();

    let run_result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(shared_state)
        .manage(update_state)
        .invoke_handler(tauri::generate_handler![
            get_initial_state,
            scan_apps,
            get_layouts,
            set_app_rule,
            add_custom_app,
            update_settings,
            clear_smart_memory,
            get_smart_memory_entries,
            add_smart_memory_word,
            update_smart_memory_word,
            delete_smart_memory_word,
            check_for_updates,
            install_update,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // Listen for future second-instance launches so clicking KeySwitch.exe restores this window!
            win32::spawn_single_instance_wakeup_listener(handle.clone());

            // Create hidden, transparent, non-activating frosted-glass HUD overlay window for Smart Alert Mode
            if let Err(e) = tauri::WebviewWindowBuilder::new(
                app,
                "alert",
                tauri::WebviewUrl::App("alert.html".into()),
            )
            .title(win32::ALERT_OVERLAY_TITLE)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .shadow(false)
            .visible(false)
            .build()
            {
                config::append_startup_log(&format!("Warning: alert overlay build failed: {}", e));
            }
            win32::init_alert_overlay_styles();

            // Resilient System Tray setup (if Windows Explorer taskbar isn't ready yet at fast logon, retry once)
            if let Err(e) = tray::setup_tray(&handle, state_for_setup.clone()) {
                config::append_startup_log(&format!(
                    "Warning: initial tray setup failed ({}); retrying in 2s...",
                    e
                ));
                let retry_handle = handle.clone();
                let retry_state = state_for_setup.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    if let Err(e2) = tray::setup_tray(&retry_handle, retry_state) {
                        config::append_startup_log(&format!("Tray retry failed: {}", e2));
                    }
                });
            }

            ai_monitor::start_ai_keyboard_monitor(handle.clone(), state_for_setup.clone());
            monitor::start_window_monitor(handle.clone(), state_for_setup.clone());
            updater::start_background_update_watcher(handle.clone(), update_state_for_setup.clone());

            if let Some(window) = app.get_webview_window("main") {
                if should_hide_on_start {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }

            config::append_startup_log("KeySwitch setup completed successfully.");
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!());

    if let Err(err) = run_result {
        let msg = format!(
            "تعذّر تشغيل واجهة KeySwitch (WebView2):\n{}\n\nتأكد من تثبيت Microsoft Edge WebView2 Runtime وعدم حظر المجلد.",
            err
        );
        config::append_startup_log(&format!("FATAL Tauri run error: {}", err));
        win32::show_error_message_box(&msg);
    }
}
