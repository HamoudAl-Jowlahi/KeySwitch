use crate::models::{ActiveWindowEvent, AppRule, AppSettings, KeyboardLayoutInfo, PersistedConfig};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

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

pub fn config_dir_path() -> PathBuf {
    let mut base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.push("KeySwitch");
    let _ = fs::create_dir_all(&base);
    base
}

pub fn config_file_path() -> PathBuf {
    let mut base = config_dir_path();
    base.push("config.json");
    base
}

pub fn startup_log_path() -> PathBuf {
    let mut base = config_dir_path();
    base.push("startup.log");
    base
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstallationRecord {
    pub version: String,
    pub exe_path: String,
    pub pid: u32,
    #[serde(default)]
    pub known_paths: Vec<String>,
}

pub fn installation_record_path() -> PathBuf {
    let mut base = config_dir_path();
    base.push("installation.json");
    base
}

pub fn load_installation_record() -> InstallationRecord {
    let path = installation_record_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<InstallationRecord>(&content) {
            return parsed;
        }
    }
    InstallationRecord::default()
}

pub fn save_installation_record(record: &InstallationRecord) {
    let path = installation_record_path();
    if let Ok(json) = serde_json::to_string_pretty(record) {
        let _ = fs::write(&path, json);
    }
}

/// Appends a diagnostic startup/runtime message to `%APPDATA%\KeySwitch\startup.log` (auto-trimmed at 64 KB).
pub fn append_startup_log(msg: &str) {
    let path = startup_log_path();
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 65_536 {
            let _ = fs::write(&path, b"--- log rotated ---\r\n");
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let pid = std::process::id();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[ts={} pid={}] {}", ts, pid, msg);
    }
}

/// Installs a panic hook so any unexpected panic in `#![windows_subsystem = "windows"]` is logged to `startup.log`.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        append_startup_log(&format!("PANIC: {}", info));
    }));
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
