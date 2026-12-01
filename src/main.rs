#![windows_subsystem = "windows"]

mod ai_engine;
mod ai_monitor;
mod config;
mod discovery;
mod models;
mod monitor;
mod tray;
mod win32;

use config::SharedState;
use models::{AppEntry, AppRule, AppSettings, InitialStatePayload, KeyboardLayoutInfo};
use std::sync::Arc;
use tauri::{Manager, State, WindowEvent};

#[tauri::command]
fn get_initial_state(state: State<'_, Arc<SharedState>>) -> Result<InitialStatePayload, String> {
    let layouts = win32::get_installed_keyboard_layouts();
    if let Ok(mut l) = state.layouts.lock() {
        *l = layouts.clone();
    }

    let mut cfg = state.config.lock().map_err(|e| e.to_string())?.clone();
    cfg.settings.start_with_windows = win32::is_autostart_enabled();

    let apps = discovery::discover_apps(&cfg);
    let active_window = state
        .last_active
        .lock()
        .ok()
        .and_then(|guard| guard.clone());

    Ok(InitialStatePayload {
        settings: cfg.settings,
        layouts,
        apps,
        active_window,
        is_admin: win32::is_running_as_admin(),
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

fn main() {
    // Fallback runtime elevation check in case Windows CompatLayer bypassed requireAdministrator
    let elevated_attempted = std::env::args().any(|a| a == "--elevated-Attempted");
    if !win32::is_running_as_admin() && !elevated_attempted {
        if win32::relaunch_as_admin() {
            return;
        }
    }

    // Ensure any older background KeySwitch process is terminated so hooks never conflict
    win32::terminate_other_keyswitch_instances();

    let start_minimized_arg = std::env::args().any(|a| a == "--minimized");

    let mut loaded_config = config::load_config();
    loaded_config.settings.start_with_windows = win32::is_autostart_enabled();
    let should_hide_on_start = start_minimized_arg || loaded_config.settings.start_minimized;

    let layouts = win32::get_installed_keyboard_layouts();
    let shared_state = Arc::new(SharedState::new(loaded_config, layouts));

    let state_for_setup = shared_state.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(shared_state)
        .invoke_handler(tauri::generate_handler![
            get_initial_state,
            scan_apps,
            get_layouts,
            set_app_rule,
            add_custom_app,
            update_settings,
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
