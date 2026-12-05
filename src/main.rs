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
    AppEntry, AppRule, AppSettings, InitialStatePayload, KeyboardLayoutInfo, UpdateInfoPayload,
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
    // Fallback runtime elevation check in case Windows CompatLayer bypassed requireAdministrator
    let args: Vec<String> = std::env::args().collect();
    let elevated_attempted = args.iter().any(|a| a == "--elevated-Attempted");
    if !win32::is_running_as_admin() && !elevated_attempted {
        if win32::relaunch_as_admin() {
            return;
        }
    }

    let just_updated_ver = args
        .windows(2)
        .find(|w| w[0] == "--just-updated")
        .map(|w| w[1].clone());

    if just_updated_ver.is_some() {
        std::thread::sleep(std::time::Duration::from_millis(450));
    }

    // Ensure any older background KeySwitch process is terminated & clean up leftover self-update files
    win32::terminate_other_keyswitch_instances();
    updater::cleanup_leftover_update_files();

    let start_minimized_arg = args.iter().any(|a| a == "--minimized");

    let mut loaded_config = config::load_config();
    loaded_config.settings.start_with_windows = win32::is_autostart_enabled();
    let should_hide_on_start =
        just_updated_ver.is_none() && (start_minimized_arg || loaded_config.settings.start_minimized);

    let layouts = win32::get_installed_keyboard_layouts();
    let shared_state = Arc::new(SharedState::new(loaded_config, layouts));
    let update_state = Arc::new(updater::UpdateState {
        latest_update: std::sync::Mutex::new(None),
        is_downloading: std::sync::Mutex::new(false),
        just_updated_to: std::sync::Mutex::new(just_updated_ver),
    });

    let state_for_setup = shared_state.clone();
    let update_state_for_setup = update_state.clone();

    tauri::Builder::default()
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
            check_for_updates,
            install_update,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // Create hidden, transparent, non-activating frosted-glass HUD overlay window for Smart Alert Mode
            let _ = tauri::WebviewWindowBuilder::new(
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
            .build();
            win32::init_alert_overlay_styles();

            tray::setup_tray(&handle, state_for_setup.clone())?;
            ai_monitor::start_ai_keyboard_monitor(handle.clone(), state_for_setup.clone());
            monitor::start_window_monitor(handle.clone(), state_for_setup.clone());
            updater::start_background_update_watcher(handle.clone(), update_state_for_setup.clone());

            if should_hide_on_start {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running KeySwitch");
}
