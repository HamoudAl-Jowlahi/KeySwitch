use crate::config::{self, SharedState};
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

pub fn setup_tray(app: &AppHandle, state: Arc<SharedState>) -> tauri::Result<()> {
    let open_item = MenuItemBuilder::with_id("open", "فتح لوحة التحكم — Open").build(app)?;
    let smart_alert_item =
        MenuItemBuilder::with_id("smart_alert", "🔔 تشغيل / إيقاف وضع التنبيه الذكي").build(app)?;
    let toggle_item =
        MenuItemBuilder::with_id("toggle", "إيقاف / تشغيل التبديل التلقائي").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "خروج نهائي — Exit").build(app)?;

    let menu = MenuBuilder::new(app)
        .item(&open_item)
        .separator()
        .item(&smart_alert_item)
        .item(&toggle_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let icon = Image::from_bytes(include_bytes!("../icons/icon.png"))?;

    let state_for_menu = state.clone();
    TrayIconBuilder::with_id("keyswitch-tray")
        .icon(icon)
        .tooltip("KeySwitch Flow — إدارة تخطيطات لوحة المفاتيح")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "smart_alert" => {
                if let Ok(mut cfg) = state_for_menu.config.lock() {
                    let mut settings = cfg.settings.clone();
                    settings.smart_alert_mode = !settings.smart_alert_mode;
                    settings.enabled |= settings.smart_alert_mode;
                    if config::update_settings(&mut cfg, settings).is_ok() {
                        let _ = app.emit("settings-updated", &cfg.settings);
                    }
                }
                crate::ai_monitor::sync_ai_enabled_flag(&state_for_menu);
            }
            "toggle" => {
                if let Ok(mut cfg) = state_for_menu.config.lock() {
                    let mut settings = cfg.settings.clone();
                    settings.enabled = !settings.enabled;
                    if config::update_settings(&mut cfg, settings).is_ok() {
                        let _ = app.emit("settings-updated", &cfg.settings);
                    }
                }
                crate::ai_monitor::sync_ai_enabled_flag(&state_for_menu);
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;

    Ok(())
}
