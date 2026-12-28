use crate::models::{ActiveWindowEvent, AppRule, AppSettings, KeyboardLayoutInfo, PersistedConfig};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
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

pub fn load_config() -> Result<PersistedConfig, String> {
    read_config(&config_file_path())
}

pub(crate) fn read_config(path: &std::path::Path) -> Result<PersistedConfig, String> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("تعذّر قراءة الإعدادات والذاكرة، تم الحفاظ على الملف: {e}")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(PersistedConfig::default()),
        Err(e) => Err(format!("تعذّر فتح ملف إعدادات KeySwitch: {e}")),
    }
}

pub fn save_config(config: &PersistedConfig) -> Result<(), String> {
    let path = config_file_path();
    let json = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), timestamp));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|e| e.to_string())?;

    let written = file.write_all(&json).and_then(|_| file.sync_all());
    drop(file);
    let saved = written.and_then(|_| fs::rename(&temporary, &path));
    if saved.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    saved.map_err(|e: io::Error| format!("تعذّر حفظ إعدادات KeySwitch: {e}"))
}

pub fn commit_config<T>(
    config: &mut PersistedConfig,
    edit: impl FnOnce(&mut PersistedConfig) -> Result<T, String>,
) -> Result<T, String> {
    let mut updated = config.clone();
    let result = edit(&mut updated)?;
    save_config(&updated)?;
    *config = updated;
    Ok(result)
}

pub fn set_rule(config: &mut PersistedConfig, rule: AppRule) -> Result<(), String> {
    let key = rule.exe_name.to_lowercase();
    commit_config(config, |updated| {
        updated.rules.insert(key, rule);
        Ok(())
    })
}

pub fn remove_rule(config: &mut PersistedConfig, exe_name: &str) -> Result<(), String> {
    let key = exe_name.to_lowercase();
    commit_config(config, |updated| {
        updated.rules.remove(&key);
        Ok(())
    })
}

pub fn update_settings(config: &mut PersistedConfig, settings: AppSettings) -> Result<(), String> {
    commit_config(config, |updated| {
        updated.settings = settings;
        Ok(())
    })
}
