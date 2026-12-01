use crate::models::{AppEntry, PersistedConfig};
use crate::win32;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

fn get_cached_icon(exe_path: &str) -> Option<String> {
    if exe_path.is_empty() {
        return None;
    }
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = exe_path.to_lowercase();
    if let Ok(map) = cache.lock() {
        if let Some(cached) = map.get(&key) {
            return cached.clone();
        }
    }
    let extracted = win32::extract_icon_base64(exe_path);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, extracted.clone());
    }
    extracted
}

fn should_skip_app(name_lower: &str, exe_lower: &str) -> bool {
    if !exe_lower.ends_with(".exe") {
        return true;
    }
    let blocked_name_prefixes = ["uninstall ", "uninst", "remove "];
    if blocked_name_prefixes
        .iter()
        .any(|b| name_lower.starts_with(b))
        || name_lower == "uninstall"
    {
        return true;
    }

    let blocked_exes = [
        "keyswitch.exe",
        "msiexec.exe",
        "rundll32.exe",
        "regsvr32.exe",
        "unins000.exe",
        "unins001.exe",
        "uninstall.exe",
        "uninst.exe",
        "setup.exe",
        "explorer.exe",
        "shellexperiencehost.exe",
        "searchhost.exe",
        "startmenuexperiencehost.exe",
        "textinputhost.exe",
        "lockapp.exe",
        "applicationframehost.exe",
        "systemsettingsadminflows.exe",
        "consent.exe",
        "conhost.exe",
        "dllhost.exe",
        "svchost.exe",
        "taskhostw.exe",
        "backgroundtaskhost.exe",
        "runtimebroker.exe",
    ];
    if blocked_exes.contains(&exe_lower) {
        return true;
    }
    if exe_lower.starts_with("unins") && exe_lower.ends_with(".exe") {
        return true;
    }
    false
}

fn walk_lnk_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_lnk_files(&path, out, depth + 1);
        } else if let Some(ext) = path.extension() {
            if ext.eq_ignore_ascii_case("lnk") {
                out.push(path);
            }
        }
    }
}

fn clean_display_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Unknown App".to_string();
    }
    trimmed.to_string()
}

fn friendly_name_from_exe(exe_path: &str, exe_name: &str) -> String {
    if let Some(desc) = win32::get_exe_friendly_name(exe_path) {
        if !desc.is_empty() {
            return desc;
        }
    }
    let stem = exe_name.strip_suffix(".exe").unwrap_or(exe_name);
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => exe_name.to_string(),
    }
}

/// Discovers installed Start Menu apps, Registry apps (`App Paths` + `Uninstall`),
/// currently running window apps (including elevated Admin apps), and saved custom rules.
pub fn discover_apps(config: &PersistedConfig) -> Vec<AppEntry> {
    let mut by_exe: HashMap<String, AppEntry> = HashMap::new();

    // 0. Ensure built-in Windows offline apps (Notepad, Paint, CMD, Windows Terminal) are always listed
    if let Ok(windir) = std::env::var("SystemRoot") {
        let sys32 = PathBuf::from(&windir).join("System32");
        for (exe, label) in [
            ("notepad.exe", "Notepad (المفكرة)"),
            ("mspaint.exe", "Paint (الرسام)"),
            ("cmd.exe", "Command Prompt (CMD)"),
        ] {
            let full = sys32.join(exe);
            if full.exists() {
                by_exe.insert(
                    exe.to_string(),
                    AppEntry {
                        name: label.to_string(),
                        exe_name: exe.to_string(),
                        exe_path: full.to_string_lossy().to_string(),
                        icon_base64: None,
                        is_running: false,
                        is_custom: false,
                        target_hkl: None,
                    },
                );
            }
        }
    }
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let wt = PathBuf::from(local_app)
            .join("Microsoft")
            .join("WindowsApps")
            .join("wt.exe");
        if wt.exists() {
            by_exe.insert(
                "wt.exe".to_string(),
                AppEntry {
                    name: "Windows Terminal".to_string(),
                    exe_name: "wt.exe".to_string(),
                    exe_path: wt.to_string_lossy().to_string(),
                    icon_base64: None,
                    is_running: false,
                    is_custom: false,
                    target_hkl: None,
                },
            );
        }
    }

    // 1. Scan Start Menu shortcuts (All Users + Current User)
    let mut start_dirs = Vec::new();
    if let Ok(program_data) = std::env::var("ProgramData") {
        start_dirs.push(
            PathBuf::from(program_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Ok(app_data) = std::env::var("APPDATA") {
        start_dirs.push(
            PathBuf::from(app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    let mut lnk_files = Vec::new();
    for dir in &start_dirs {
        walk_lnk_files(dir, &mut lnk_files, 0);
    }

    for lnk in lnk_files {
        let display_name = lnk
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let name_lower = display_name.to_lowercase();

        if let Some(target_path) = win32::resolve_shortcut(&lnk) {
            let target = Path::new(&target_path);
            let Some(exe_os) = target.file_name() else {
                continue;
            };
            let exe_name = exe_os.to_string_lossy().to_lowercase();

            if should_skip_app(&name_lower, &exe_name) {
                continue;
            }

            let is_windows_apps = target_path.to_lowercase().contains("\\windowsapps\\");
            if !is_windows_apps && !target.exists() {
                continue;
            }

            by_exe.entry(exe_name.clone()).or_insert_with(|| AppEntry {
                name: clean_display_name(&display_name),
                exe_name,
                exe_path: target_path,
                icon_base64: None,
                is_running: false,
                is_custom: false,
                target_hkl: None,
            });
        }
    }

    // 2. Scan Windows Registry (`App Paths` + `Uninstall` keys for 64-bit, 32-bit & user apps)
    for (reg_name, exe_path) in win32::discover_registry_apps() {
        let Some(exe_os) = Path::new(&exe_path).file_name() else {
            continue;
        };
        let exe_name = exe_os.to_string_lossy().to_lowercase();
        let name_lower = reg_name.to_lowercase();
        if should_skip_app(&name_lower, &exe_name) {
            continue;
        }

        by_exe.entry(exe_name.clone()).or_insert_with(|| AppEntry {
            name: clean_display_name(&reg_name),
            exe_name,
            exe_path,
            icon_base64: None,
            is_running: false,
            is_custom: false,
            target_hkl: None,
        });
    }

    // 3. Merge currently running visible window apps (including Admin windows)
    let mut running_set: HashSet<String> = HashSet::new();
    for (exe_path, window_title) in win32::get_running_window_apps() {
        let Some(exe_os) = Path::new(&exe_path).file_name() else {
            continue;
        };
        let exe_name = exe_os.to_string_lossy().to_lowercase();
        if should_skip_app("", &exe_name) {
            continue;
        }
        running_set.insert(exe_name.clone());

        by_exe
            .entry(exe_name.clone())
            .and_modify(|e| {
                e.is_running = true;
                if e.exe_path.is_empty() {
                    e.exe_path = exe_path.clone();
                }
            })
            .or_insert_with(|| {
                let nice_name = win32::get_exe_friendly_name(&exe_path).unwrap_or_else(|| {
                    if window_title.len() <= 28 && !window_title.contains(" - ") {
                        window_title
                    } else {
                        friendly_name_from_exe(&exe_path, &exe_name)
                    }
                });
                AppEntry {
                    name: clean_display_name(&nice_name),
                    exe_name,
                    exe_path,
                    icon_base64: None,
                    is_running: true,
                    is_custom: false,
                    target_hkl: None,
                }
            });
    }

    // 4. Merge saved rules (so custom apps or moved apps with rules always appear)
    for (exe_key, rule) in &config.rules {
        let key = exe_key.to_lowercase();
        by_exe
            .entry(key.clone())
            .and_modify(|e| {
                e.target_hkl = Some(rule.target_hkl.clone());
                if rule.is_custom {
                    e.is_custom = true;
                }
            })
            .or_insert_with(|| AppEntry {
                name: rule.name.clone(),
                exe_name: key.clone(),
                exe_path: rule.exe_path.clone(),
                icon_base64: None,
                is_running: running_set.contains(&key),
                is_custom: rule.is_custom,
                target_hkl: Some(rule.target_hkl.clone()),
            });
    }

    // 5. Populate cached icons and sort: configured first -> running -> alphabetical
    let mut list: Vec<AppEntry> = by_exe
        .into_values()
        .map(|mut entry| {
            entry.icon_base64 = get_cached_icon(&entry.exe_path);
            entry
        })
        .collect();

    list.sort_by(|a, b| {
        let a_has_rule = a.target_hkl.is_some();
        let b_has_rule = b.target_hkl.is_some();
        b_has_rule
            .cmp(&a_has_rule)
            .then_with(|| b.is_running.cmp(&a.is_running))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    list
}

/// Build an AppEntry for a manually selected `.exe` file.
pub fn build_custom_app_entry(
    exe_path: &str,
    existing_hkl: Option<String>,
) -> Result<AppEntry, String> {
    let path = Path::new(exe_path);
    if !path.exists() {
        return Err("الملف المحدد غير موجود".to_string());
    }
    let exe_name = path
        .file_name()
        .ok_or_else(|| "مسار غير صالح".to_string())?
        .to_string_lossy()
        .to_lowercase();

    if !exe_name.ends_with(".exe") {
        return Err("يرجى اختيار ملف تنفيذي (.exe)".to_string());
    }

    let name = friendly_name_from_exe(exe_path, &exe_name);
    let icon_base64 = get_cached_icon(exe_path);

    Ok(AppEntry {
        name,
        exe_name,
        exe_path: exe_path.to_string(),
        icon_base64,
        is_running: false,
        is_custom: true,
        target_hkl: existing_hkl,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discover_apps_runs_cleanly() {
        let cfg = PersistedConfig::default();
        let apps = discover_apps(&cfg);
        println!("Discovered {} apps", apps.len());
        for a in apps.iter().take(10) {
            println!("  - {} ({}) [running={}]", a.name, a.exe_name, a.is_running);
        }
        assert!(
            !apps.is_empty(),
            "Expected to discover installed or running Windows apps"
        );
    }
}
