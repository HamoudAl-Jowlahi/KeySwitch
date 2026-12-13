use crate::models::{UpdateInfoPayload, UpdateProgressPayload};
use serde::Deserialize;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_API_HOST: &str = "api.github.com";
const GITHUB_LATEST_PATH: &str = "/repos/HamoudAl-Jowlahi/KeySwitch/releases/latest";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Default)]
pub struct UpdateState {
    pub latest_update: Mutex<Option<UpdateInfoPayload>>,
    pub is_downloading: Mutex<bool>,
    pub just_updated_to: Mutex<Option<String>>,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseResponse {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Parses a semantic version string like `"v1.2.3"` or `"1.1.0"` into `(major, minor, patch)`.
pub fn parse_semver(ver: &str) -> Option<(u32, u32, u32)> {
    let clean = ver
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split('-')
        .next()?
        .trim();
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Parses an `https://host/path` URL into `(host, path_and_query)`.
fn split_https_url(url: &str) -> Option<(String, String)> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("HTTPS://"))?;
    match rest.find('/') {
        Some(idx) => Some((rest[..idx].to_string(), rest[idx..].to_string())),
        None => Some((rest.to_string(), "/".to_string())),
    }
}

struct WinHttpGuard(*mut std::ffi::c_void);
impl Drop for WinHttpGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// Performs an HTTPS GET request via native Windows WinHTTP (follows GitHub -> CDN 302 redirects automatically).
fn winhttp_get_bytes<F>(
    host: &str,
    path: &str,
    accept_header: &str,
    timeout_ms: i32,
    mut on_progress: F,
) -> Result<Vec<u8>, String>
where
    F: FnMut(u64, u64),
{
    unsafe {
        let ua = to_wide_null(&format!("KeySwitch-Updater/{}", APP_VERSION));
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err("تعذّر فتح جلسة الاتصال بالشبكة".to_string());
        }
        let _s_guard = WinHttpGuard(session);

        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let host_w = to_wide_null(host);
        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), 443, 0);
        if connect.is_null() {
            return Err("لا يوجد اتصال بالإنترنت حالياً".to_string());
        }
        let _c_guard = WinHttpGuard(connect);

        let verb_w = to_wide_null("GET");
        let path_w = to_wide_null(path);
        let request = WinHttpOpenRequest(
            connect,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err("تعذّر إنشاء طلب التحديث".to_string());
        }
        let _r_guard = WinHttpGuard(request);

        let headers_str = format!("Accept: {}\r\nCache-Control: no-cache\r\n", accept_header);
        let headers_w: Vec<u16> = OsStr::new(&headers_str).encode_wide().collect();

        WinHttpSendRequest(request, Some(&headers_w), None, 0, 0, 0)
        .map_err(|_| "لا يتوفر اتصال بالإنترنت".to_string())?;

        WinHttpReceiveResponse(request, std::ptr::null_mut())
            .map_err(|_| "انتهت مهلة استجابة الشبكة".to_string())?;

        // Check HTTP status code
        let mut status_code: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status_code as *mut u32 as *mut _),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|_| "تعذّر قراءة حالة الاستجابة".to_string())?;

        if !(200..300).contains(&status_code) {
            return Err(format!("استجاب الخادم بالرمز HTTP {}", status_code));
        }

        // Optional Content-Length for accurate progress reporting
        let mut content_length: u32 = 0;
        let mut cl_len = std::mem::size_of::<u32>() as u32;
        let total_bytes = if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut content_length as *mut u32 as *mut _),
            &mut cl_len,
            std::ptr::null_mut(),
        )
        .is_ok()
        {
            content_length as u64
        } else {
            0
        };

        let mut body: Vec<u8> = Vec::with_capacity((total_bytes as usize).min(12 * 1024 * 1024));
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(request, &mut avail)
                .map_err(|_| "انقطع الاتصال أثناء التحميل".to_string())?;
            if avail == 0 {
                break;
            }
            let chunk_size = avail.min(65536) as usize;
            let mut chunk = vec![0u8; chunk_size];
            let mut read_bytes: u32 = 0;
            WinHttpReadData(
                request,
                chunk.as_mut_ptr() as *mut _,
                chunk_size as u32,
                &mut read_bytes,
            )
            .map_err(|_| "حدث خطأ أثناء قراءة بيانات التحديث".to_string())?;
            if read_bytes == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read_bytes as usize]);
            on_progress(body.len() as u64, total_bytes);
        }

        Ok(body)
    }
}

fn parse_github_release_json(json_bytes: &[u8], current_ver: &str) -> Result<Option<UpdateInfoPayload>, String> {
    let rel: GithubReleaseResponse =
        serde_json::from_slice(json_bytes).map_err(|e| format!("تنسيق بيانات غير صالح: {}", e))?;

    if rel.draft || rel.prerelease {
        return Ok(None);
    }

    if !is_newer_version(current_ver, &rel.tag_name) {
        return Ok(None);
    }

    let exe_asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("KeySwitch.exe"))
        .or_else(|| {
            rel.assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .ok_or_else(|| "لم يتم العثور على ملف KeySwitch.exe في الإصدار الجديد".to_string())?;

    let clean_ver = rel
        .tag_name
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();

    let title = if rel.name.trim().is_empty() {
        format!("KeySwitch v{}", clean_ver)
    } else {
        rel.name.trim().to_string()
    };

    let notes = rel
        .body
        .unwrap_or_default()
        .trim()
        .to_string();

    Ok(Some(UpdateInfoPayload {
        current_version: current_ver.to_string(),
        latest_version: clean_ver,
        release_title: title,
        release_notes: if notes.is_empty() {
            "تحسينات عامة في الأداء والذكاء الاصطناعي.".to_string()
        } else {
            notes
        },
        download_url: exe_asset.browser_download_url.clone(),
        html_url: rel.html_url,
        asset_size: exe_asset.size,
    }))
}

/// Checks GitHub Releases once and returns `Ok(Some(UpdateInfoPayload))` if a newer version exists.
pub fn check_github_for_update_once() -> Result<Option<UpdateInfoPayload>, String> {
    let bytes = winhttp_get_bytes(
        GITHUB_API_HOST,
        GITHUB_LATEST_PATH,
        "application/vnd.github+json",
        10_000,
        |_, _| {},
    )?;
    parse_github_release_json(&bytes, APP_VERSION)
}

/// Cleans up any leftover `.old_ver.exe` or `.update.tmp` files right after a self-update restart!
pub fn cleanup_leftover_update_files() {
    let Ok(cur_exe) = std::env::current_exe() else {
        return;
    };
    let Some(parent) = cur_exe.parent() else {
        return;
    };
    for name in ["KeySwitch.old_ver.exe", "KeySwitch.update.tmp"] {
        let p = parent.join(name);
        if p.exists() {
            let _ = fs::remove_file(&p);
        }
    }
}

/// Downloads the latest `KeySwitch.exe`, atomically swaps the running executable, and restarts KeySwitch immediately!
pub fn download_and_install_update(
    update: UpdateInfoPayload,
    app_handle: AppHandle,
    update_state: Arc<UpdateState>,
) -> Result<(), String> {
    {
        let mut dl = update_state
            .is_downloading
            .lock()
            .map_err(|e| e.to_string())?;
        if *dl {
            return Ok(());
        }
        *dl = true;
    }

    let result = (|| -> Result<(), String> {
        let (host, path) = split_https_url(&update.download_url)
            .ok_or_else(|| "رابط التحميل غير صالح".to_string())?;

        let expected_total = update.asset_size;
        let mut last_emitted_pct: u8 = 0;

        let _ = app_handle.emit(
            "update-download-progress",
            &UpdateProgressPayload {
                downloaded_bytes: 0,
                total_bytes: expected_total,
                percent: 1,
                status: "downloading".to_string(),
            },
        );

        let exe_bytes = winhttp_get_bytes(
            &host,
            &path,
            "application/octet-stream",
            45_000,
            |downloaded, header_total| {
                let total = if header_total > 0 {
                    header_total
                } else {
                    expected_total
                };
                let pct = if total > 0 {
                    ((downloaded.saturating_mul(100)) / total).min(99) as u8
                } else {
                    50
                };
                if pct > last_emitted_pct {
                    last_emitted_pct = pct;
                    let _ = app_handle.emit(
                        "update-download-progress",
                        &UpdateProgressPayload {
                            downloaded_bytes: downloaded,
                            total_bytes: total,
                            percent: pct,
                            status: "downloading".to_string(),
                        },
                    );
                }
            },
        )?;

        // Verify valid Windows PE executable ("MZ" header & realistic binary size > 500 KB)
        if exe_bytes.len() < 500_000 || &exe_bytes[0..2] != b"MZ" {
            return Err("الملف المحمّل غير مكتمل، يرجى المحاولة مرة أخرى".to_string());
        }

        let _ = app_handle.emit(
            "update-download-progress",
            &UpdateProgressPayload {
                downloaded_bytes: exe_bytes.len() as u64,
                total_bytes: exe_bytes.len() as u64,
                percent: 100,
                status: "installing".to_string(),
            },
        );

        let cur_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let parent = cur_exe
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));

        let tmp_path = parent.join("KeySwitch.update.tmp");
        let old_path = parent.join("KeySwitch.old_ver.exe");

        let _ = fs::remove_file(&tmp_path);
        let _ = fs::remove_file(&old_path);

        {
            let mut f = File::create(&tmp_path)
                .map_err(|e| format!("تعذّر حفظ ملف التحديث المؤقت: {}", e))?;
            f.write_all(&exe_bytes)
                .map_err(|e| format!("تعذّر كتابة التحديث: {}", e))?;
            f.sync_all().map_err(|e| e.to_string())?;
        }

        // Primary fast path: Atomic NTFS in-place rename of running executable + immediate elevated restart!
        if fs::rename(&cur_exe, &old_path).is_ok() {
            if let Err(e) = fs::rename(&tmp_path, &cur_exe) {
                // Roll back cleanly if moving tmp -> cur_exe ever failed
                let _ = fs::rename(&old_path, &cur_exe);
                return Err(format!("تعذّر استبدال الملف التنفيذي: {}", e));
            }

            let _ = Command::new(&cur_exe)
                .arg("--no-relocate")
                .arg("--just-updated")
                .arg(&update.latest_version)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();

            thread::sleep(Duration::from_millis(120));
            std::process::exit(0);
        }

        // Fallback path (e.g. FAT32/exFAT external drive): helper script in %TEMP% waits 1s, swaps, and relaunches
        let script_path = std::env::temp_dir().join("keyswitch_apply_update.cmd");
        let script = format!(
            "@echo off\r\ntimeout /t 1 /nobreak >nul\r\nmove /Y \"{}\" \"{}\" >nul\r\nstart \"\" \"{}\" --no-relocate --just-updated {}\r\ndel \"%~f0\"\r\n",
            tmp_path.to_string_lossy(),
            cur_exe.to_string_lossy(),
            cur_exe.to_string_lossy(),
            update.latest_version
        );
        fs::write(&script_path, script).map_err(|e| e.to_string())?;
        let _ = Command::new("cmd")
            .args(["/C", &script_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        thread::sleep(Duration::from_millis(120));
        std::process::exit(0);
    })();

    if result.is_err() {
        if let Ok(mut dl) = update_state.is_downloading.lock() {
            *dl = false;
        }
    }
    result
}

/// Background connectivity-aware watcher:
/// - Offline: stays 100% silent and retries every 45 seconds so the instant the user connects to the internet,
///   any newly published GitHub release is discovered and presented automatically!
/// - Online: re-checks quietly every 30 minutes.
pub fn start_background_update_watcher(app_handle: AppHandle, update_state: Arc<UpdateState>) {
    thread::spawn(move || {
        // Initial gentle delay so startup & UI load with zero contention
        thread::sleep(Duration::from_secs(4));

        let mut last_notified_version: Option<String> = None;

        loop {
            match check_github_for_update_once() {
                Ok(Some(info)) => {
                    let should_notify = last_notified_version.as_deref() != Some(&info.latest_version);
                    if let Ok(mut guard) = update_state.latest_update.lock() {
                        *guard = Some(info.clone());
                    }

                    if should_notify {
                        last_notified_version = Some(info.latest_version.clone());
                        // If KeySwitch was minimized to the System Tray, surface the window so the user sees the update!
                        if let Some(win) = app_handle.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.unminimize();
                        }
                        let _ = app_handle.emit("update-available", &info);
                    }

                    thread::sleep(Duration::from_secs(30 * 60));
                }
                Ok(None) => {
                    // Connected to internet and already on the latest version: re-check quietly in 30 minutes
                    thread::sleep(Duration::from_secs(30 * 60));
                }
                Err(_) => {
                    // Offline / no internet yet: poll silently every 45s so notification arrives as soon as internet connects!
                    thread::sleep(Duration::from_secs(45));
                }
            }
        }
    });
}

#[allow(dead_code)]
fn _keep_pwstr(_p: PWSTR) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_comparison() {
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.1.0", "v1.1.1"));
        assert!(is_newer_version("1.1.0", "2.0.0"));
        assert!(!is_newer_version("1.1.0", "v1.1.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
    }

    #[test]
    fn test_parse_github_release_json() {
        let sample = r#"{
            "tag_name": "v1.2.0",
            "name": "KeySwitch v1.2.0 — الذاكرة الذكية والتحديث التلقائي",
            "body": "- إضافة الذاكرة الذكية\n- إضافة التحديث التلقائي مثل VS Code",
            "html_url": "https://github.com/HamoudAl-Jowlahi/KeySwitch/releases/tag/v1.2.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "KeySwitch.exe",
                    "browser_download_url": "https://github.com/HamoudAl-Jowlahi/KeySwitch/releases/download/v1.2.0/KeySwitch.exe",
                    "size": 8120000
                }
            ]
        }"#;

        let sample = sample.as_bytes();
        let parsed = parse_github_release_json(sample, "1.1.0").unwrap().unwrap();
        assert_eq!(parsed.latest_version, "1.2.0");
        assert!(parsed.release_notes.contains("الذاكرة الذكية"));
        assert_eq!(parsed.asset_size, 8120000);

        // Same version returns None
        assert!(parse_github_release_json(sample, "1.2.0").unwrap().is_none());
    }
}
