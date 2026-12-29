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

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Sensitivity {
    Low,
    #[default]
    Balanced,
    High,
}

impl Sensitivity {
    pub fn streak(self, confirmed: usize, memory: usize) -> usize {
        let context = match self {
            Self::Low => confirmed.max(2),
            Self::Balanced => confirmed,
            Self::High => confirmed.min(1),
        };
        context.saturating_add(memory)
    }

    pub fn pause_ms(self, alert: bool) -> u64 {
        match self {
            Self::Low => 700,
            Self::Balanced if alert => 260,
            Self::Balanced => 420,
            Self::High if alert => 160,
            Self::High => 250,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub excluded_apps: Vec<String>,
    pub sensitivity: Sensitivity,
    pub theme: String,
    pub alert_position: String,
    pub alert_size: String,
    pub alert_flash: bool,
    pub alert_sound: bool,
    pub fallback_layout: Option<String>,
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
            excluded_apps: Vec::new(),
            sensitivity: Sensitivity::Balanced,
            theme: "system".into(),
            alert_position: "top".into(),
            alert_size: "medium".into(),
            alert_flash: true,
            alert_sound: false,
            fallback_layout: None,
            enabled: true,
            smart_alert_mode: false,
            start_with_windows: false,
            start_minimized: false,
            default_hkl: None,
            ui_lang: "ar".to_string(),
        }
    }
}

impl AppSettings {
    pub fn applies_to(&self, exe: &str) -> bool {
        self.enabled && !self.excluded_apps.iter().any(|item| item.eq_ignore_ascii_case(exe))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Usage {
    pub automatic: u64,
    pub confirmed: u64,
    pub characters: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SmartMemoryEntry {
    /// Original typed word/phrase in the user's intended script
    pub word: String,
    /// Script code ("ar" or "en")
    pub script: String,
    /// How many times the user cancelled/undid a suggested correction for this word
    pub dismiss_count: u32,
    /// How many times the user accepted conversion (`Enter`) before locking
    #[serde(default)]
    pub accept_count: u32,
    /// Learned confidence (0..=100) that this word is intentional user style
    pub confidence: u8,
    /// Permanently protected (either pinned manually via `Shift` or learned via repeated cancellations)
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedConfig {
    #[serde(default)]
    pub usage: Usage,
    pub settings: AppSettings,
    /// Map keyed by lowercase exe_name (e.g. "code.exe")
    pub rules: HashMap<String, AppRule>,
    /// Adaptive Smart Memory entries keyed by canonical `"ar:<norm>"` or `"en:<lower>"`
    #[serde(default)]
    pub smart_memory: HashMap<String, SmartMemoryEntry>,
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
    pub store_build: bool,
    pub usage: Usage,
    pub app_version: String,
    pub settings: AppSettings,
    pub layouts: Vec<KeyboardLayoutInfo>,
    pub apps: Vec<AppEntry>,
    pub active_window: Option<ActiveWindowEvent>,
    pub is_admin: bool,
    pub smart_memory_count: usize,
    pub available_update: Option<UpdateInfoPayload>,
    pub just_updated_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfoPayload {
    pub current_version: String,
    pub latest_version: String,
    pub release_title: String,
    pub release_notes: String,
    pub download_url: String,
    pub html_url: String,
    pub asset_size: u64,
    #[serde(skip)]
    pub asset_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressPayload {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartAlertPayload {
    pub current_lang_ar: String,
    pub target_lang_ar: String,
    pub typed_preview: String,
    pub converted_preview: String,
    pub play_flash: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartMemorySavedPayload {
    pub word: String,
    pub auto_learned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartMemoryItemPayload {
    pub key: String,
    pub word: String,
    pub script: String,
    pub dismiss_count: u32,
    pub confidence: u8,
    pub locked: bool,
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn legacy_config_preserves_rules_and_defaults() {
        let mut config: PersistedConfig = serde_json::from_str(r#"{
            "settings":{"default_hkl":"AI"},
            "rules":{"editor.exe":{"name":"Editor","exe_name":"editor.exe","exe_path":"","target_hkl":"0x409"}}
        }"#).unwrap();
        assert_eq!(config.settings.sensitivity, Sensitivity::Balanced);
        assert!(!config.settings.alert_sound);
        config.settings.alert_sound = true;
        assert_eq!(config.usage.characters, 0);
        config.settings.excluded_apps.push("Editor.exe".into());
        let mut copy: PersistedConfig = serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(copy.settings.alert_sound);
        assert!(!copy.settings.applies_to("editor.EXE"));
        assert!(copy.settings.applies_to("anothereditor.exe"));
        copy.settings.excluded_apps.clear();
        assert!(copy.settings.applies_to("editor.exe"));
        assert_eq!(copy.rules["editor.exe"].target_hkl, "0x409");
        copy.settings.enabled = false;
        assert!(!copy.settings.applies_to("editor.exe"));
    }

    #[test]
    fn sensitivity_keeps_memory_boost_and_changes_pause() {
        use Sensitivity::*;
        assert_eq!(Low.streak(0, 0), 2);
        assert_eq!(Balanced.streak(4, 1), 5);
        assert_eq!(High.streak(4, 2), 3);
        for alert in [true, false] {
            assert!(Low.pause_ms(alert) > Balanced.pause_ms(alert));
            assert!(Balanced.pause_ms(alert) > High.pause_ms(alert));
        }
    }
}
