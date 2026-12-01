use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyboardLayoutInfo {
    /// Hex string representation of the Windows HKL handle (e.g. "0x00000409")
    pub hkl: String,
    /// Raw HKL value as i64 for Win32 PostMessage
    pub hkl_raw: i64,
    /// Primary Win32 Language ID (e.g. 0x01 for all Arabic variants, 0x09 for all English variants)
    pub primary_lang_id: u32,
    /// BCP-47 locale name (e.g. "en-US", "ar-SA")
    pub locale_name: String,
    /// Short 2-letter uppercase code (e.g. "EN", "AR")
    pub short_code: String,
    /// Localized display name (e.g. "English (United States)", "العربية (المملكة العربية السعودية)")
    pub display_name: String,
    /// Friendly short label (e.g. "English", "العربية")
    pub friendly_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRule {
    /// Display name of the application (e.g. "Visual Studio Code")
    pub name: String,
    /// Lowercase executable filename (e.g. "code.exe") — primary matching key
    pub exe_name: String,
    /// Full path to the executable (optional, used for icon & display)
    pub exe_path: String,
    /// Target HKL hex string (e.g. "0x00000409")
    pub target_hkl: String,
    /// Whether this rule was added manually by the user
    #[serde(default)]
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub exe_name: String,
    pub exe_path: String,
    pub icon_base64: Option<String>,
    pub is_running: bool,
    pub is_custom: bool,
    /// Assigned HKL hex string, or None for "Default (no change)"
    pub target_hkl: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    /// Master switch for automatic keyboard switching
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Prominent global Smart Alert Mode: flashes screen & shows glassmorphic prompt (Enter=convert, Space=dismiss) across ALL apps
    #[serde(default)]
    pub smart_alert_mode: bool,
    /// Start KeySwitch automatically with Windows
    #[serde(default)]
    pub start_with_windows: bool,
    /// Start minimized to the System Tray
    #[serde(default)]
    pub start_minimized: bool,
    /// Optional fallback HKL for apps without a specific rule (None = keep current language)
    #[serde(default)]
    pub default_hkl: Option<String>,
    /// UI language ("ar" or "en")
    #[serde(default = "default_ui_lang")]
    pub ui_lang: String,
}

fn default_true() -> bool {
    true
}

fn default_ui_lang() -> String {
    "ar".to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            smart_alert_mode: false,
            start_with_windows: false,
            start_minimized: false,
            default_hkl: None,
            ui_lang: "ar".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedConfig {
    pub settings: AppSettings,
    /// Map keyed by lowercase exe_name (e.g. "code.exe")
    pub rules: HashMap<String, AppRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveWindowEvent {
    pub exe_name: String,
    pub exe_path: String,
    pub window_title: String,
    pub switched_to_hkl: Option<String>,
    pub switched_to_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitialStatePayload {
    pub settings: AppSettings,
    pub layouts: Vec<KeyboardLayoutInfo>,
    pub apps: Vec<AppEntry>,
    pub active_window: Option<ActiveWindowEvent>,
    pub is_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartAlertPayload {
    pub current_lang_ar: String,
    pub target_lang_ar: String,
    pub typed_preview: String,
    pub converted_preview: String,
    pub play_flash: bool,
}
