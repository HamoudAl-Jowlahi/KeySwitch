use crate::models::{ActiveWindowEvent, AppRule, AppSettings, KeyboardLayoutInfo, PersistedConfig};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct SharedState {
    pub config: Mutex<PersistedConfig>,
    pub layouts: Mutex<Vec<KeyboardLayoutInfo>>,
    pub last_active: Mutex<Option<ActiveWindowEvent>>,
}

impl SharedState {
    pub fn new(config: PersistedConfig, layouts: Vec<KeyboardLayoutInfo>) -> Self {
        Self {
            config: Mutex::new(config),
            layouts: Mutex::new(layouts),
            last_active: Mutex::new(None),
        }
    }
}

pub fn config_file_path() -> PathBuf {
    let mut base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.push("KeySwitch");
    let _ = fs::create_dir_all(&base);
    base.push("config.json");
    base
}

pub fn load_config() -> PersistedConfig {
    let path = config_file_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<PersistedConfig>(&content) {
            return parsed;
        }
    }
    PersistedConfig::default()
}

pub fn save_config(config: &PersistedConfig) -> Result<(), String> {
    let path = config_file_path();
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn set_rule(config: &mut PersistedConfig, rule: AppRule) -> Result<(), String> {
    let key = rule.exe_name.to_lowercase();
    config.rules.insert(key, rule);
    save_config(config)
}

pub fn remove_rule(config: &mut PersistedConfig, exe_name: &str) -> Result<(), String> {
    let key = exe_name.to_lowercase();
    config.rules.remove(&key);
    save_config(config)
}

pub fn update_settings(config: &mut PersistedConfig, settings: AppSettings) -> Result<(), String> {
    config.settings = settings;
    save_config(config)
}
