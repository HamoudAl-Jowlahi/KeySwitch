use crate::{config, updater, win32};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT};

fn managed_dir() -> Result<PathBuf, String> {
    let root = unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None)
            .map_err(|e| e.to_string())?;
        let value = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        value.map_err(|e| e.to_string())?
    };
    let dir = PathBuf::from(root).join("KeySwitch Managed");
    if let Err(error) = fs::create_dir(&dir) {
        if error.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(error.to_string());
        }
    }
    check_path(&dir, true)?;
    Ok(dir)
}

fn check_path(path: &Path, directory: bool) -> Result<(), String> {
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || meta.is_dir() != directory {
        return Err(format!("مسار تثبيت غير صالح: {}", path.display()));
    }
    Ok(())
}

fn version(path: &Path) -> Result<String, String> {
    check_path(path, false)?;
    let path = path.to_str().ok_or("Invalid executable path")?;
    if !matches!(
        win32::get_exe_version_field(path, "ProductName").as_deref(),
        Some("KeySwitch" | "KeySwitch Flow")
    ) {
        return Err("ملف التثبيت لا يخص KeySwitch".into());
    }
    win32::get_exe_version_field(path, "ProductVersion")
        .filter(|value| updater::parse_semver(value).is_some())
        .ok_or_else(|| "تعذّر تحديد إصدار KeySwitch".into())
}

fn write_candidate(path: &Path, bytes: &[u8], expected: &str) -> Result<(), String> {
    let mut file = File::create_new(path).map_err(|e| e.to_string())?;
    let written = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if written.is_err()
        || version(path).as_deref() != Ok(expected)
        || fs::read(path).as_deref().ok() != Some(bytes)
    {
        let _ = fs::remove_file(path);
        return Err("فشل التحقق من النسخة المؤقتة".into());
    }
    Ok(())
}

pub fn launch_download(bytes: &[u8], expected: &str) -> Result<(), String> {
    let dir = managed_dir()?;
    let download = dir.join("incoming.exe");
    if download.exists() {
        version(&download)?;
        fs::remove_file(&download).map_err(|e| e.to_string())?;
    }
    write_candidate(&download, bytes, expected)?;
    // A successful handoff closes this process via the cooperative shutdown event.
    let result = Command::new(&download).current_dir(&dir).status();
    let _ = fs::remove_file(download);
    result.map_err(|e| e.to_string())?;
    Err("تعذّر إتمام التحديث. أعد فحص الإصدارات.".into())
}

fn ready_path(dir: &Path, token: u128) -> PathBuf {
    dir.join(format!("ready-{token}"))
}

pub fn mark_ready() {
    let token = std::env::args().find_map(|arg| arg.strip_prefix("--ready=")?.parse::<u128>().ok());
    let Some(token) = token else {
        return;
    };
    if let Ok(dir) = managed_dir() {
        let _ = File::create_new(ready_path(&dir, token));
        std::thread::spawn(move || {
            let incoming = dir.join("incoming.exe");
            if version(&incoming).as_deref() != Ok(updater::APP_VERSION) {
                return;
            }
            for _ in 0..50 {
                if fs::remove_file(&incoming).is_ok() || !incoming.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
    }
}

fn start_candidate(target: &Path, args: &[String], upgraded: bool) -> Result<(), String> {
    let dir = target.parent().ok_or("Missing install directory")?;
    let mut command = Command::new(target);
    let token = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    command
        .current_dir(dir)
        .arg("--managed-start")
        .arg(format!("--ready={token}"));
    for arg in ["--autostart", "--minimized"] {
        if args.iter().any(|value| value == arg) {
            command.arg(arg);
        }
    }
    if upgraded {
        command.arg("--just-updated").arg(updater::APP_VERSION);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let ready = ready_path(dir, token);
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("توقفت النسخة الجديدة قبل اكتمال التشغيل".into());
        }
        if ready.is_file() {
            let _ = fs::remove_file(ready);
            return Ok(());
        }
        if Instant::now() >= deadline {
            // Only the child created by this transaction may be terminated on failed initialization.
            child.kill().map_err(|e| e.to_string())?;
            child.wait().map_err(|e| e.to_string())?;
            return Err("انتهت مهلة تشغيل النسخة الجديدة".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn remove_update_backup(path: &Path) {
    for attempt in 0..10 {
        match fs::remove_file(path) {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) if attempt == 9 => {
                config::append_startup_log(&format!("Upgrade backup cleanup: {error}"));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn clean_legacy_backup(dir: &Path) {
    let path = dir.join("KeySwitch.old_ver.exe");
    if version(&path).is_ok_and(|old| updater::is_newer_version(&old, updater::APP_VERSION)) {
        remove_update_backup(&path);
    }
}

// The previous image remains reachable until the new process reports successful setup.
fn replace_and_start(
    target: &Path,
    staged: &Path,
    backup: &Path,
    installed: bool,
    start: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if installed {
        let mut original = File::open(target).map_err(|e| e.to_string())?;
        let mut copy = File::create_new(backup).map_err(|e| e.to_string())?;
        let saved = std::io::copy(&mut original, &mut copy).and_then(|_| copy.sync_all());
        drop(copy);
        if let Err(error) = saved {
            let _ = fs::remove_file(backup);
            return Err(error.to_string());
        }
    }
    if let Err(error) = fs::rename(staged, target) {
        if installed {
            let _ = fs::remove_file(backup);
        }
        return Err(error.to_string());
    }
    if let Err(error) = start() {
        let rollback = if installed {
            fs::rename(backup, target)
        } else {
            fs::remove_file(target)
        };
        rollback.map_err(|e| format!("{error} / تعذّر الاسترجاع: {e}"))?;
        return Err(error);
    }
    if installed {
        remove_update_backup(backup);
    }
    Ok(())
}

pub fn route_launch(args: &[String]) -> Result<bool, String> {
    let dir = managed_dir()?;
    let target = dir.join("KeySwitch.exe");
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let managed = current
        .to_string_lossy()
        .eq_ignore_ascii_case(&target.to_string_lossy());
    if managed && args.iter().any(|arg| arg == "--managed-start") {
        return Ok(false);
    }
    // Windows share mode zero serializes concurrent installers across sessions.
    let _lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(dir.join("install.lock"))
        .map_err(|e| format!("تعذّر حجز مسار التحديث: {e}"))?;
    if managed {
        return Ok(false);
    }
    let installed = target.try_exists().map_err(|e| e.to_string())?;
    if installed && !updater::is_newer_version(&version(&target)?, updater::APP_VERSION) {
        Command::new(&target)
            .current_dir(&dir)
            .args(
                args.iter()
                    .filter(|arg| matches!(arg.as_str(), "--autostart" | "--minimized")),
            )
            .arg("--managed-start")
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(true);
    }

    config::load_config()?;
    let staged = dir.join(format!("stage-{}.tmp", std::process::id()));
    let backup = dir.join(format!("previous-{}.bak", std::process::id()));
    let bytes = fs::read(&current).map_err(|e| e.to_string())?;
    write_candidate(&staged, &bytes, updater::APP_VERSION)?;
    let result = (|| {
        win32::stop_previous_instance()?;
        let result = replace_and_start(&target, &staged, &backup, installed, || {
            start_candidate(&target, args, installed)
        });
        if result.is_err() && installed && version(&target).is_ok() && !backup.exists() {
            let _ = Command::new(&target)
                .current_dir(&dir)
                .arg("--managed-start")
                .spawn();
        }
        result
    })();
    let _ = fs::remove_file(staged);
    result?;
    clean_legacy_backup(&dir);
    if win32::is_autostart_enabled() {
        win32::set_autostart_for_exe(true, &target)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_selection_uses_numeric_order_and_rejects_downgrades() {
        assert!(updater::is_newer_version("1.1.9", "1.1.10"));
        assert!(!updater::is_newer_version("1.1.10", "1.1.9"));
        assert!(!updater::is_newer_version("1.1.10", "1.1.10"));
    }

    #[test]
    fn verifies_staged_windows_image_before_replacement() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("KeySwitch.exe");
        let bytes = fs::read(&source).unwrap();
        let expected = version(&source).unwrap();
        let stage = std::env::temp_dir().join(format!("keyswitch-{}.tmp", std::process::id()));
        write_candidate(&stage, &bytes, &expected).unwrap();
        fs::remove_file(&stage).unwrap();
        assert!(write_candidate(&stage, &bytes, "0.0.0").is_err());
        assert!(!stage.exists());
    }

    #[test]
    fn replacement_rolls_back_then_retries_without_touching_user_data() {
        let dir = std::env::temp_dir().join(format!("keyswitch-upgrade-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let target = dir.join("KeySwitch.exe");
        let staged = dir.join("stage.tmp");
        let backup = dir.join("previous.bak");
        let config = dir.join("config.json");
        let saved = br#"{"settings":{"enabled":false},"rules":{},"smart_memory":{"en:test":{"word":"test","script":"en","locked":true,"confidence":100,"dismiss_count":2}}}"#;
        fs::write(&config, saved).unwrap();
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        let result = replace_and_start(&target, &staged, &backup, true, || {
            assert_eq!(fs::read(&target).unwrap(), b"new");
            assert_eq!(fs::read(&backup).unwrap(), b"old");
            Err("startup failed".into())
        });
        assert_eq!(result.unwrap_err(), "startup failed");
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert!(!backup.exists());
        fs::write(&staged, b"new").unwrap();
        replace_and_start(&target, &staged, &backup, true, || Ok(())).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(!backup.exists());
        assert_eq!(fs::read(&config).unwrap(), saved);
        let loaded = config::read_config(&config).unwrap();
        assert!(!loaded.settings.enabled);
        assert!(loaded.smart_memory["en:test"].locked);
        fs::write(&config, b"{").unwrap();
        assert!(config::read_config(&config).is_err());
        assert_eq!(fs::read(&config).unwrap(), b"{");
        fs::remove_file(target).unwrap();
        fs::remove_file(config).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
