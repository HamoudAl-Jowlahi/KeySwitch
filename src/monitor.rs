use crate::config::SharedState;
use crate::models::ActiveWindowEvent;
use crate::win32;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, GetWindowTextW, TranslateMessage, EVENT_OBJECT_FOCUS,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, MSG, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
};

#[derive(Clone, Copy)]
struct SwitchTrigger {
    target_hwnd: isize,
    root_hwnd: isize,
    emit_ui: bool,
}

static EVENT_TX: OnceLock<Sender<SwitchTrigger>> = OnceLock::new();
static LAST_ROOT_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_APP_HWND: AtomicIsize = AtomicIsize::new(0);

#[tauri::command]
pub fn current_layout() -> Option<u32> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let hwnd = HWND(LAST_APP_HWND.load(Ordering::Relaxed) as *mut _);
    if hwnd.0.is_null() {
        return None;
    }
    if let Some((fg, primary)) = win32::get_foreground_primary_lang() {
        if win32::get_root_hwnd(fg) == win32::get_root_hwnd(hwnd) {
            return Some(primary);
        }
    }
    unsafe {
        let id = GetWindowThreadProcessId(hwnd, None);
        (id != 0).then(|| GetKeyboardLayout(id).0 as u32 & 0x03ff)
    }
}
static LAST_ENTER_MS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if hwnd.0.is_null() {
        return;
    }

    let Some(tx) = EVENT_TX.get() else {
        return;
    };

    // During mouse activation transitions GetForegroundWindow() can briefly be null; fall back to `hwnd`.
    let (fg_hwnd, root_hwnd) = win32::get_foreground_and_root().unwrap_or_else(|| {
        let root = win32::get_root_hwnd(hwnd);
        (hwnd, root)
    });

    let root_raw = root_hwnd.0 as isize;
    if root_raw == 0 {
        return;
    }

    match event {
        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZEEND => {
            LAST_ROOT_HWND.store(root_raw, Ordering::Relaxed);
            LAST_ENTER_MS.store(now_epoch_ms(), Ordering::Relaxed);
            let _ = tx.send(SwitchTrigger {
                target_hwnd: fg_hwnd.0 as isize,
                root_hwnd: root_raw,
                emit_ui: true,
            });
        }
        EVENT_OBJECT_FOCUS => {
            let prev_root = LAST_ROOT_HWND.load(Ordering::Relaxed);
            let now = now_epoch_ms();
            if root_raw != prev_root {
                // Mouse click moved focus directly into a new window
                LAST_ROOT_HWND.store(root_raw, Ordering::Relaxed);
                LAST_ENTER_MS.store(now, Ordering::Relaxed);
                let _ = tx.send(SwitchTrigger {
                    target_hwnd: hwnd.0 as isize,
                    root_hwnd: root_raw,
                    emit_ui: true,
                });
            } else {
                // Within the first 500ms of entering a window by mouse, apply to the newly focused child control
                let enter_ms = LAST_ENTER_MS.load(Ordering::Relaxed);
                if now.saturating_sub(enter_ms) <= 500 {
                    let _ = tx.send(SwitchTrigger {
                        target_hwnd: hwnd.0 as isize,
                        root_hwnd: root_raw,
                        emit_ui: false,
                    });
                }
            }
        }
        _ => {}
    }
}

struct CachedPidInfo {
    cached_at: Instant,
    exe_path: String,
    exe_name: String,
}

fn resolve_window_fast(
    root_hwnd: HWND,
    pid_cache: &mut HashMap<u32, CachedPidInfo>,
) -> Option<(String, String, String)> {
    let pid = win32::get_effective_window_pid(root_hwnd);
    if pid == 0 {
        return None;
    }

    let now = Instant::now();
    let (exe_path, exe_name) = if let Some(entry) = pid_cache.get(&pid) {
        if now.duration_since(entry.cached_at) < Duration::from_secs(30) {
            (entry.exe_path.clone(), entry.exe_name.clone())
        } else {
            let path = win32::get_process_exe_path(pid)?;
            let name = Path::new(&path).file_name()?.to_string_lossy().to_lowercase();
            pid_cache.insert(
                pid,
                CachedPidInfo {
                    cached_at: now,
                    exe_path: path.clone(),
                    exe_name: name.clone(),
                },
            );
            (path, name)
        }
    } else {
        let path = win32::get_process_exe_path(pid)?;
        let name = Path::new(&path).file_name()?.to_string_lossy().to_lowercase();
        if pid_cache.len() > 256 {
            pid_cache.clear();
        }
        pid_cache.insert(
            pid,
            CachedPidInfo {
                cached_at: now,
                exe_path: path.clone(),
                exe_name: name.clone(),
            },
        );
        (path, name)
    };

    let title = unsafe {
        let mut title_buf = [0u16; 256];
        let len = GetWindowTextW(root_hwnd, &mut title_buf);
        if len > 0 {
            String::from_utf16_lossy(&title_buf[..len as usize])
        } else {
            String::new()
        }
    };

    Some((exe_path, exe_name, title))
}

struct PendingConfirmation {
    exe_name: String,
    root_hwnd: isize,
    hkl_raw: isize,
    deadlines: Vec<Instant>,
}

fn run_switcher_worker(
    rx: mpsc::Receiver<SwitchTrigger>,
    app_handle: AppHandle,
    state: Arc<SharedState>,
) {
    let mut pid_cache: HashMap<u32, CachedPidInfo> = HashMap::new();
    let mut pending: Option<PendingConfirmation> = None;

    loop {
        let next_msg = if let Some(ref p) = pending {
            if let Some(&next_deadline) = p.deadlines.first() {
                let wait = next_deadline.saturating_duration_since(Instant::now());
                match rx.recv_timeout(wait) {
                    Ok(trigger) => Some(trigger),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                pending = None;
                rx.recv().ok()
            }
        } else {
            match rx.recv() {
                Ok(trigger) => Some(trigger),
                Err(_) => break,
            }
        };

        if let Some(mut trigger) = next_msg {
            // Drain any rapid burst of queued events so we always act on the newest state immediately
            while let Ok(newer) = rx.try_recv() {
                let keep_emit = trigger.emit_ui || newer.emit_ui;
                trigger = newer;
                trigger.emit_ui = keep_emit;
            }

            let root_hwnd = HWND(trigger.root_hwnd as *mut _);
            let target_hwnd = HWND(trigger.target_hwnd as *mut _);

            let Some((exe_path, exe_name, window_title)) =
                resolve_window_fast(root_hwnd, &mut pid_cache)
            else {
                pending = None;
                continue;
            };

            if exe_name == "keyswitch.exe" {
                crate::ai_monitor::notify_window_changed();
                pending = None;
                continue;
            }

            let (enabled, smart_alert_mode, target_hkl_hex) = {
                let Ok(cfg) = state.config.lock() else {
                    continue;
                };
                let rule_hkl = cfg.rules.get(&exe_name).map(|r| r.target_hkl.clone());
                let resolved = rule_hkl.or_else(|| cfg.settings.default_hkl.clone());
                (
                    cfg.settings.applies_to(&exe_name),
                    cfg.settings.smart_alert_mode,
                    resolved,
                )
            };
            LAST_APP_HWND.store(trigger.target_hwnd, Ordering::Relaxed);

            let mut switched_hkl: Option<String> = None;
            let mut switched_label: Option<String> = None;

            if trigger.emit_ui {
                crate::ai_monitor::notify_window_changed();
            }

            if enabled {
                if let Some(ref hkl_hex) = target_hkl_hex {
                    if hkl_hex.eq_ignore_ascii_case(crate::ai_monitor::AI_RULE_VALUE) {
                        switched_hkl = Some(crate::ai_monitor::AI_RULE_VALUE.to_string());
                        switched_label = Some("✨ AI".to_string());
                        pending = None;
                    } else {
                        let resolved_pair = state
                            .layouts
                            .lock()
                            .ok()
                            .and_then(|layouts| {
                                win32::resolve_target_hkl(hkl_hex, &layouts)
                                    .map(|(raw, info)| (raw, info.hkl.clone(), info.friendly_name.clone()))
                            })
                            .or_else(|| {
                                win32::parse_hkl_hex(hkl_hex)
                                    .map(|raw| (raw, hkl_hex.clone(), String::new()))
                            });

                        if let Some((hkl_raw, canonical_hex, friendly)) = resolved_pair {
                            // 0ms immediate switch!
                            win32::switch_window_keyboard_layout(target_hwnd, hkl_raw);
                            switched_hkl = Some(canonical_hex);
                            if !friendly.is_empty() {
                                switched_label = Some(friendly);
                            }

                            // Schedule two fast post-mouse-click confirmation pulses (+45ms and +140ms)
                            let base = Instant::now();
                            pending = Some(PendingConfirmation {
                                exe_name: exe_name.clone(),
                                root_hwnd: trigger.root_hwnd,
                                hkl_raw,
                                deadlines: vec![
                                    base + Duration::from_millis(45),
                                    base + Duration::from_millis(140),
                                ],
                            });
                        } else {
                            pending = None;
                        }
                    }
                } else {
                    pending = None;
                }
            } else {
                pending = None;
            }

            if trigger.emit_ui {
                if enabled && smart_alert_mode {
                    switched_label = Some(match switched_label {
                        Some(lbl) if !lbl.contains("🔔") => format!("{} · 🔔 تنبيه ذكي", lbl),
                        Some(lbl) => lbl,
                        None => "🔔 تنبيه ذكي".to_string(),
                    });
                }
                let evt = ActiveWindowEvent {
                    exe_name,
                    exe_path,
                    window_title,
                    switched_to_hkl: switched_hkl,
                    switched_to_label: switched_label,
                };
                if let Ok(mut last) = state.last_active.lock() {
                    *last = Some(evt.clone());
                }
                let _ = app_handle.emit("active-window-changed", &evt);
            }
        } else if let Some(ref mut p) = pending {
            // Confirmation pulse fired: verify the user is still on that same root window, then re-confirm focus
            if !p.deadlines.is_empty() {
                p.deadlines.remove(0);
            }
            if let Some((fg, current_root)) = win32::get_foreground_and_root() {
                if current_root.0 as isize == p.root_hwnd && state.config.lock()
                    .is_ok_and(|cfg| cfg.settings.applies_to(&p.exe_name)) {
                    win32::switch_window_keyboard_layout(fg, p.hkl_raw);
                } else {
                    pending = None;
                }
            }
            if pending.as_ref().map_or(false, |pc| pc.deadlines.is_empty()) {
                pending = None;
            }
        }
    }
}

/// Starts the background Win32 event hooks + fast switcher worker thread.
pub fn start_window_monitor(app_handle: AppHandle, state: Arc<SharedState>) {
    let (tx, rx) = mpsc::channel::<SwitchTrigger>();
    let _ = EVENT_TX.set(tx);

    // Spawn non-blocking worker thread for instant switching + mouse-focus confirmation
    thread::spawn(move || {
        run_switcher_worker(rx, app_handle, state);
    });

    // Spawn dedicated Win32 hook message-pump thread
    thread::spawn(move || unsafe {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;

        let hook_fg = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        );

        let hook_min = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZEEND,
            EVENT_SYSTEM_MINIMIZEEND,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        );

        let hook_focus = SetWinEventHook(
            EVENT_OBJECT_FOCUS,
            EVENT_OBJECT_FOCUS,
            None,
            Some(win_event_proc),
            0,
            0,
            flags,
        );

        if hook_fg.0.is_null() {
            return;
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnhookWinEvent(hook_fg);
        if !hook_min.0.is_null() {
            let _ = UnhookWinEvent(hook_min);
        }
        if !hook_focus.0.is_null() {
            let _ = UnhookWinEvent(hook_focus);
        }
    });
}
