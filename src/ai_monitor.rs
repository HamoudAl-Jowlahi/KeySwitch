use crate::ai_engine::{self, ActiveScript, CorrectionDecision, MappedKey};
use crate::config::{self, SharedState};
use crate::models::{ActiveWindowEvent, SmartAlertPayload, SmartMemorySavedPayload};
use crate::smart_memory::{self, MemoryProtection};
use crate::win32;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME,
    VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Special rule marker value indicating Smart AI Auto-Detection & Correction mode.
pub const AI_RULE_VALUE: &str = "AI";

static HAS_ANY_AI_ENABLED: AtomicBool = AtomicBool::new(false);

/// Atomic state shared with the low-level keyboard hook so `Enter`, `Space`, `Esc`, and standalone `Shift`
/// can be intercepted in 0ms when the frosted-glass Smart Alert HUD is visible.
static SMART_ALERT_VISIBLE: AtomicBool = AtomicBool::new(false);
static SMART_ALERT_HAS_TRAILING_SPACE: AtomicBool = AtomicBool::new(false);
static SMART_ALERT_SHOWN_EPOCH_MS: AtomicU64 = AtomicU64::new(0);
static LAST_TYPED_CHAR_EPOCH_MS: AtomicU64 = AtomicU64::new(0);
static INPUT_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static LAST_UNDO: std::sync::Mutex<Option<Undo>> = std::sync::Mutex::new(None);

struct Undo {
    window: isize,
    focus: isize,
    sequence: u64,
    original: String,
    replaced: usize,
    script: ActiveScript,
    created: Instant,
}

impl Undo {
    fn new(window: HWND, focus: isize, sequence: u64, mut original: String, replacement: &str, script: ActiveScript) -> Self {
        if script == ActiveScript::English && win32::is_caps_lock_on() {
            original = original.chars().map(|c| {
                if c.is_ascii_uppercase() { c.to_ascii_lowercase() } else { c.to_ascii_uppercase() }
            }).collect();
        }
        Self {
            window: window.0 as isize, focus, sequence, original,
            replaced: replacement.chars().count(), script, created: Instant::now(),
        }
    }
}

fn cancel_undo(app: &AppHandle, sequence: Option<u64>) {
    let removed = LAST_UNDO.lock().ok().and_then(|mut entry| {
        entry.take_if(|item| sequence.is_none_or(|id| item.sequence == id))
    });
    if removed.is_some() {
        if let Some(window) = app.get_webview_window("undo") {
            let _ = window.hide();
        }
    }
}

fn record_correction(state: &SharedState, app: &AppHandle, undo: Undo, automatic: bool) {
    let sequence = undo.sequence;
    let chars = undo.replaced;
    let fg = HWND(undo.window as *mut _);
    if let Some(window) = app.get_webview_window("undo") {
        if let Ok(mut slot) = LAST_UNDO.lock() {
            *slot = Some(undo);
        }
        let _ = app.emit_to("undo", "undo-ready", sequence);
        if let Ok(hwnd) = window.hwnd() {
            win32::show_undo_button(HWND(hwnd.0), fg);
        }
        let handle = app.clone();
        thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(7);
            while Instant::now() < deadline && sequence == INPUT_SEQUENCE.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(40));
                if win32::mouse_pressed_outside_undo(&window) {
                    break;
                }
            }
            cancel_undo(&handle, Some(sequence));
        });
    }
    update_usage(state, app, |usage| {
        if automatic {
            usage.automatic = usage.automatic.saturating_add(1);
        } else {
            usage.confirmed = usage.confirmed.saturating_add(1);
        }
        usage.characters = usage.characters.saturating_add(chars as u64);
    });
}

fn update_usage(state: &SharedState, app: &AppHandle, change: impl FnOnce(&mut crate::models::Usage)) {
    let Ok(mut cfg) = state.config.lock() else { return };
    change(&mut cfg.usage);
    if let Err(error) = config::save_config(&cfg) {
        config::append_startup_log(&error);
    }
    let usage = cfg.usage.clone();
    drop(cfg);
    let _ = app.emit_to("main", "usage-updated", usage);
}

#[tauri::command]
pub fn undo_correction(app: AppHandle, state: tauri::State<'_, Arc<SharedState>>, sequence: u64) -> bool {
    let pending = LAST_UNDO.lock().ok().and_then(|mut entry| {
        entry.take_if(|item| item.sequence == sequence)
    });
    let Some(undo) = pending else { return false };
    if let Some(window) = app.get_webview_window("undo") {
        let _ = window.hide();
    }
    let Some((fg, _, _)) = get_foreground_ai_mode(&state) else { return false };
    if fg.0 as isize != undo.window || undo.created.elapsed() > Duration::from_secs(7) {
        return false;
    }
    let primary = if undo.script == ActiveScript::Arabic { 1 } else { 9 };
    let Some(hkl) = state.layouts.lock().ok().and_then(|layouts| {
        layouts.iter().find(|layout| layout.primary_lang_id == primary).map(|layout| layout.hkl_raw as isize)
    }) else { return false };
    if INPUT_SEQUENCE.load(Ordering::SeqCst) != sequence
        || !win32::replace_typed_word_and_switch(fg, undo.focus, undo.replaced, &undo.original, hkl)
    {
        return false;
    }
    notify_window_changed();
    update_usage(&state, &app, |usage| {
        usage.undone = usage.undone.saturating_add(1);
        usage.characters = usage.characters.saturating_sub(undo.replaced as u64);
    });
    true
}
static OVERLAY_HIDE_GEN: AtomicU64 = AtomicU64::new(0);

static SWALLOW_NEXT_RETURN_KEYUP: AtomicBool = AtomicBool::new(false);
static SWALLOW_NEXT_SPACE_KEYUP: AtomicBool = AtomicBool::new(false);
static SWALLOW_NEXT_ESCAPE_KEYUP: AtomicBool = AtomicBool::new(false);

static SHIFT_IS_HELD: AtomicBool = AtomicBool::new(false);
static SHIFT_TAP_ARMED: AtomicBool = AtomicBool::new(false);
static SHIFT_DOWN_EPOCH_MS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiMode {
    /// Global Smart Alert Mode: flashes screen & displays glass prompt (`Enter` = convert, `Space` = dismiss, `Shift` = save to Smart Memory)
    SmartAlert,
    /// Per-app or global silent AI mode: auto-replaces mistyped text immediately
    AutoReplace,
}

#[derive(Clone, Copy)]
enum KeyMsg {
    ResetBuffer,
    ManualLayoutSwitch,
    ConfirmSmartAlert,
    DismissSmartAlert,
    SaveToSmartMemory,
    KeyPress {
        sequence: u64,
        focus: isize,
        vk: u32,
        shift_effective: bool,
        has_shortcut_mod: bool,
    },
}

/// Stores a recently completed word in the current sentence so that if a subsequent word
/// triggers a language switch, the entire preceding mistyped phrase is retroactively included.
struct CompletedWord {
    strokes: Vec<MappedKey>,
    script: ActiveScript,
    typed_char_count: usize,
    en_word: String,
    ar_word: String,
}

/// Tracks an active Smart Alert HUD prompt and all mistyped words/strokes ready to convert on `Enter`.
struct PendingSmartAlert {
    fg_hwnd: isize,
    current_script: ActiveScript,
    target_script: ActiveScript,
    completed_words: Vec<Vec<MappedKey>>,
    trailing_space: bool,
}

impl PendingSmartAlert {
    fn backspace(&mut self, strokes: &mut Vec<MappedKey>) {
        if strokes.pop().is_some() {
            self.trailing_space = strokes.is_empty() && !self.completed_words.is_empty();
        } else {
            self.trailing_space = false;
            *strokes = self.completed_words.pop().unwrap_or_default();
        }
    }
}

static KEY_TX: OnceLock<Sender<KeyMsg>> = OnceLock::new();
static LAST_INPUT_FOCUS: AtomicIsize = AtomicIsize::new(0);

pub fn notify_window_changed() {
    INPUT_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
    SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
    SHIFT_TAP_ARMED.store(false, Ordering::SeqCst);
    if let Some(tx) = KEY_TX.get() {
        let _ = tx.send(KeyMsg::ResetBuffer);
    }
}

pub fn sync_ai_enabled_flag(state: &SharedState) {
    let any_ai = state.config.lock().ok().map_or(false, |cfg| {
        if !cfg.settings.enabled {
            return false;
        }
        cfg.settings.smart_alert_mode
            || cfg
                .settings
                .default_hkl
                .as_deref()
                .map_or(false, |d| d.eq_ignore_ascii_case(AI_RULE_VALUE))
            || cfg
                .rules
                .values()
                .any(|r| r.target_hkl.eq_ignore_ascii_case(AI_RULE_VALUE))
    });

    HAS_ANY_AI_ENABLED.store(any_ai, Ordering::Relaxed);
    notify_window_changed();
}

unsafe extern "system" fn low_level_kbd_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code == HC_ACTION as i32 {
        let msg_type = w_param.0 as u32;
        let kb = &*(l_param.0 as *const KBDLLHOOKSTRUCT);

        if (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
            let vk = kb.vkCode;
            let vk_u16 = vk as u16;
            let is_shift_vk = matches!(vk, 0x10 | 0xA0 | 0xA1);

            // Handle KEYUP events (swallowing matched Enter/Space/Esc + detecting standalone Shift tap for Smart Memory!)
            if msg_type == WM_KEYUP || msg_type == WM_SYSKEYUP {
                if vk_u16 == VK_RETURN.0 && SWALLOW_NEXT_RETURN_KEYUP.swap(false, Ordering::SeqCst)
                {
                    return LRESULT(1);
                }
                if vk_u16 == VK_SPACE.0 && SWALLOW_NEXT_SPACE_KEYUP.swap(false, Ordering::SeqCst) {
                    return LRESULT(1);
                }
                if vk_u16 == VK_ESCAPE.0 && SWALLOW_NEXT_ESCAPE_KEYUP.swap(false, Ordering::SeqCst)
                {
                    return LRESULT(1);
                }

                if is_shift_vk {
                    SHIFT_IS_HELD.store(false, Ordering::SeqCst);
                    let was_armed = SHIFT_TAP_ARMED.swap(false, Ordering::SeqCst);
                    if was_armed {
                        let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                        let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                        let win = GetAsyncKeyState(VK_LWIN.0 as i32) < 0
                            || GetAsyncKeyState(VK_RWIN.0 as i32) < 0;
                        let dur = now_epoch_ms()
                            .saturating_sub(SHIFT_DOWN_EPOCH_MS.load(Ordering::SeqCst));

                        if !ctrl
                            && !alt
                            && !win
                            && win32::foreground_input_control().is_some_and(|focus| {
                                focus.0 as isize == LAST_INPUT_FOCUS.load(Ordering::Relaxed)
                            })
                            && dur <= 1200
                            && SMART_ALERT_VISIBLE.swap(false, Ordering::SeqCst)
                        {
                            SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
                            if let Some(tx) = KEY_TX.get() {
                                let _ = tx.send(KeyMsg::SaveToSmartMemory);
                            }
                        }
                    }
                }
            }

            if (msg_type == WM_KEYDOWN || msg_type == WM_SYSKEYDOWN)
                && HAS_ANY_AI_ENABLED.load(Ordering::Relaxed)
            {
                let focus = win32::foreground_input_control().map_or(0, |hwnd| hwnd.0 as isize);
                if LAST_INPUT_FOCUS.swap(focus, Ordering::Relaxed) != focus {
                    notify_window_changed();
                }
                if focus == 0 {
                    return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
                }
                if vk_u16 == VK_RETURN.0 && SWALLOW_NEXT_RETURN_KEYUP.load(Ordering::SeqCst) {
                    return LRESULT(1);
                }
                let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                let win = GetAsyncKeyState(VK_LWIN.0 as i32) < 0
                    || GetAsyncKeyState(VK_RWIN.0 as i32) < 0;
                let shift_down = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;

                // Any non-Shift key pressed while Shift is down cancels standalone Shift-tap detection
                if !is_shift_vk {
                    SHIFT_TAP_ARMED.store(false, Ordering::SeqCst);
                }

                // Behavioral tracking: detect manual Alt+Shift or Win+Space keyboard layout switch by the user
                let is_alt_shift =
                    (is_shift_vk && alt) || (matches!(vk, 0x12 | 0xA4 | 0xA5) && shift_down);
                let is_win_space = vk_u16 == VK_SPACE.0 && win;
                if is_alt_shift || is_win_space {
                    INPUT_SEQUENCE.fetch_add(1, Ordering::SeqCst);
                    SHIFT_TAP_ARMED.store(false, Ordering::SeqCst);
                    if let Some(tx) = KEY_TX.get() {
                        let _ = tx.send(KeyMsg::ManualLayoutSwitch);
                    }
                    return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
                }

                // Arm standalone Shift-tap candidate when Shift is pressed while Smart Alert HUD is visible
                if is_shift_vk && !ctrl && !alt && !win {
                    if !SHIFT_IS_HELD.swap(true, Ordering::SeqCst)
                        && SMART_ALERT_VISIBLE.load(Ordering::SeqCst)
                    {
                        SHIFT_TAP_ARMED.store(true, Ordering::SeqCst);
                        SHIFT_DOWN_EPOCH_MS.store(now_epoch_ms(), Ordering::SeqCst);
                    }
                    return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
                }

                // Intercept Enter / Space / Esc when Smart Alert HUD is visible on screen
                if !ctrl && !alt && !win && SMART_ALERT_VISIBLE.load(Ordering::SeqCst) {
                    if vk_u16 == VK_RETURN.0 {
                        if SMART_ALERT_VISIBLE.swap(false, Ordering::SeqCst) {
                            SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
                            SWALLOW_NEXT_RETURN_KEYUP.store(true, Ordering::SeqCst);
                            if let Some(tx) = KEY_TX.get() {
                                let _ = tx.send(KeyMsg::ConfirmSmartAlert);
                            }
                            return LRESULT(1);
                        }
                    } else if vk_u16 == VK_ESCAPE.0 {
                        if SMART_ALERT_VISIBLE.swap(false, Ordering::SeqCst) {
                            SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
                            SWALLOW_NEXT_ESCAPE_KEYUP.store(true, Ordering::SeqCst);
                            if let Some(tx) = KEY_TX.get() {
                                let _ = tx.send(KeyMsg::DismissSmartAlert);
                            }
                            return LRESULT(1);
                        }
                    } else if vk_u16 == VK_SPACE.0 {
                        let now_ms = now_epoch_ms();
                        let has_trail = SMART_ALERT_HAS_TRAILING_SPACE.load(Ordering::SeqCst);
                        let shown_ms = SMART_ALERT_SHOWN_EPOCH_MS.load(Ordering::SeqCst);
                        let last_char_ms = LAST_TYPED_CHAR_EPOCH_MS.load(Ordering::SeqCst);

                        // Distinguish deliberate user dismissal ("إذا لا اضغط المسافة") from fast mid-sentence typing
                        let is_deliberate_dismiss = has_trail
                            || (now_ms.saturating_sub(shown_ms) >= 240
                                && now_ms.saturating_sub(last_char_ms) >= 220);

                        if is_deliberate_dismiss
                            && SMART_ALERT_VISIBLE.swap(false, Ordering::SeqCst)
                        {
                            SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
                            SWALLOW_NEXT_SPACE_KEYUP.store(true, Ordering::SeqCst);
                            if let Some(tx) = KEY_TX.get() {
                                let _ = tx.send(KeyMsg::DismissSmartAlert);
                            }
                            return LRESULT(1);
                        }
                    }
                }

                let is_modifier_vk =
                    matches!(vk, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C | 0x14);

                if !is_modifier_vk {
                    let has_shortcut_mod = ctrl || alt || win;
                    if !has_shortcut_mod
                        && vk_u16 != VK_SPACE.0
                        && vk_u16 != VK_BACK.0
                        && !is_navigation_or_boundary_vk(vk)
                    {
                        LAST_TYPED_CHAR_EPOCH_MS.store(now_epoch_ms(), Ordering::SeqCst);
                    }

                    // Caps Lock is intentionally NEVER factored into `shift_effective` so Arabic & English
                    // Smart Alert works identically regardless of OS Caps Lock state!
                    let shift_effective = shift_down;

                    if let Some(tx) = KEY_TX.get() {
                        let _ = tx.send(KeyMsg::KeyPress {
                            sequence: INPUT_SEQUENCE.fetch_add(1, Ordering::SeqCst) + 1,
                            focus,
                            vk,
                            shift_effective,
                            has_shortcut_mod,
                        });
                    }
                }
            }
        }
    }

    CallNextHookEx(HHOOK::default(), n_code, w_param, l_param)
}

fn is_navigation_or_boundary_vk(vk: u32) -> bool {
    let v = vk as u16;
    v == VK_RETURN.0
        || v == VK_TAB.0
        || v == VK_ESCAPE.0
        || v == VK_LEFT.0
        || v == VK_RIGHT.0
        || v == VK_UP.0
        || v == VK_DOWN.0
        || v == VK_HOME.0
        || v == VK_END.0
        || v == VK_PRIOR.0
        || v == VK_NEXT.0
        || v == VK_DELETE.0
}

fn get_foreground_ai_mode(state: &SharedState) -> Option<(HWND, AiMode, crate::models::Sensitivity)> {
    let (fg, _root) = win32::get_foreground_and_root()?;
    let (_path, exe_name, _title) = win32::get_window_exe_info(fg)?;
    if exe_name == "keyswitch.exe" {
        return None;
    }
    let cfg = state.config.lock().ok()?;
    if !cfg.settings.applies_to(&exe_name) {
        return None;
    }
    if cfg.settings.smart_alert_mode {
        return Some((fg, AiMode::SmartAlert, cfg.settings.sensitivity));
    }
    let rule_hkl = cfg.rules.get(&exe_name).map(|r| r.target_hkl.as_str());
    let effective = rule_hkl.or(cfg.settings.default_hkl.as_deref())?;
    if effective.eq_ignore_ascii_case(AI_RULE_VALUE) {
        Some((fg, AiMode::AutoReplace, cfg.settings.sensitivity))
    } else {
        None
    }
}

fn strokes_to_script_word(strokes: &[MappedKey], script: ActiveScript) -> String {
    match script {
        ActiveScript::Arabic => strokes.iter().map(|k| k.ar).collect(),
        ActiveScript::English => strokes.iter().map(|k| k.en).collect(),
    }
}

/// Queries Smart Memory for `strokes` in `script`.
/// Returns `(skip_completely, extra_streak_boost)`.
fn check_strokes_smart_memory(
    state: &SharedState,
    script: ActiveScript,
    strokes: &[MappedKey],
    is_realtime_midword: bool,
) -> (bool, usize) {
    let typed = strokes_to_script_word(strokes, script);
    let Ok(cfg) = state.config.lock() else {
        return (false, 0);
    };
    if is_realtime_midword && smart_memory::is_prefix_protected(&cfg, script, &typed) {
        return (true, 0);
    }
    match smart_memory::check_protection(&cfg, script, &typed) {
        MemoryProtection::Locked => (true, 0),
        MemoryProtection::SoftBoost(_) => (false, 2),
        MemoryProtection::None => (false, 0),
    }
}

/// Extracts candidate word(s) from an active Smart Alert to record in Smart Memory.
fn extract_alert_memory_words(
    alert: &PendingSmartAlert,
    current_strokes: &[MappedKey],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let active_word_strokes = if !current_strokes.is_empty() {
        Some(current_strokes)
    } else {
        alert.completed_words.last().map(|v| v.as_slice())
    };
    if let Some(st) = active_word_strokes {
        let w = strokes_to_script_word(st, alert.current_script);
        if w.chars().count() >= 2 {
            out.push(w);
        }
    }
    let (typed_preview, _, _, _) = build_alert_state_strings(alert, current_strokes);
    if typed_preview.contains(' ') && !out.contains(&typed_preview) {
        out.push(typed_preview);
    }
    out
}

/// Builds `(typed_preview, converted_preview, total_backspaces, full_replacement)` for an active Smart Alert.
fn build_alert_state_strings(
    alert: &PendingSmartAlert,
    current_strokes: &[MappedKey],
) -> (String, String, usize, String) {
    let mut typed_words: Vec<String> = Vec::with_capacity(alert.completed_words.len() + 1);
    let mut converted_words: Vec<String> = Vec::with_capacity(alert.completed_words.len() + 1);

    for word in &alert.completed_words {
        if word.is_empty() {
            continue;
        }
        typed_words.push(strokes_to_script_word(word, alert.current_script));
        converted_words.push(strokes_to_script_word(word, alert.target_script));
    }

    if !current_strokes.is_empty() {
        typed_words.push(strokes_to_script_word(current_strokes, alert.current_script));
        converted_words.push(strokes_to_script_word(current_strokes, alert.target_script));
    }

    let typed_preview = typed_words.join(" ");
    let converted_preview = converted_words.join(" ");

    if typed_preview.is_empty() {
        return (String::new(), String::new(), 0, String::new());
    }

    let ends_with_space = current_strokes.is_empty() && alert.trailing_space;
    if ends_with_space {
        let bs = typed_preview.chars().count() + 1;
        let rep = format!("{} ", converted_preview);
        (typed_preview, converted_preview, bs, rep)
    } else {
        let bs = typed_preview.chars().count();
        let rep = converted_preview.clone();
        (typed_preview, converted_preview, bs, rep)
    }
}

fn collect_retro_strokes(
    current_script: ActiveScript,
    target_script: ActiveScript,
    sentence_history: &mut Vec<CompletedWord>,
) -> Vec<Vec<MappedKey>> {
    let mut retro: Vec<Vec<MappedKey>> = Vec::new();
    let mut chars_acc = 0usize;
    for prev in sentence_history.iter().rev() {
        if prev.script != current_script {
            break;
        }
        if !ai_engine::is_plausible_in_script(&prev.strokes, target_script) {
            break;
        }
        if chars_acc + prev.typed_char_count + 1 > 90 {
            break;
        }
        chars_acc += prev.typed_char_count + 1;
        retro.push(prev.strokes.clone());
    }
    retro.reverse();
    sentence_history.clear();
    retro
}

fn emit_and_show_smart_alert(
    alert: &PendingSmartAlert,
    current_strokes: &[MappedKey],
    play_flash: bool,
    app_handle: &AppHandle,
) {
    let (typed_preview, mut converted_preview, _, _) =
        build_alert_state_strings(alert, current_strokes);
    if alert.target_script == ActiveScript::English && win32::is_caps_lock_on() {
        converted_preview = converted_preview.to_ascii_uppercase();
    }
    if typed_preview.is_empty() {
        OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
        SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
        SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
        let _ = app_handle.emit_to("alert", "smart-alert-hide", ());
        win32::hide_alert_overlay();
        return;
    }

    OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
    let has_trailing = current_strokes.is_empty() && alert.trailing_space;
    SMART_ALERT_HAS_TRAILING_SPACE.store(has_trailing, Ordering::SeqCst);

    if play_flash {
        SMART_ALERT_SHOWN_EPOCH_MS.store(now_epoch_ms(), Ordering::SeqCst);
        SMART_ALERT_VISIBLE.store(true, Ordering::SeqCst);
        win32::show_alert_overlay_no_activate(HWND(alert.fg_hwnd as *mut _));
    } else {
        SMART_ALERT_VISIBLE.store(true, Ordering::SeqCst);
    }

    let current_lang_ar = match alert.current_script {
        ActiveScript::Arabic => "العربية".to_string(),
        ActiveScript::English => "الإنجليزية".to_string(),
    };
    let target_lang_ar = match alert.target_script {
        ActiveScript::Arabic => "العربية".to_string(),
        ActiveScript::English => "الإنجليزية".to_string(),
    };

    let payload = SmartAlertPayload {
        current_lang_ar,
        target_lang_ar,
        typed_preview,
        converted_preview,
        play_flash,
    };
    let _ = app_handle.emit_to("alert", "smart-alert-show", &payload);
}

fn hide_smart_alert(active_alert: &mut Option<PendingSmartAlert>, app_handle: &AppHandle) {
    SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
    SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
    if active_alert.take().is_some() {
        OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
        let _ = app_handle.emit_to("alert", "smart-alert-hide", ());
        win32::hide_alert_overlay();
    }
}

/// Shows a sleek 1.15s non-interactive confirmation pill on the frosted-glass HUD when a word is saved
/// to Smart Memory (either manually via `Shift` or automatically after repeated cancellations).
fn emit_memory_saved_feedback(
    fg_hwnd: isize,
    word: String,
    auto_learned: bool,
    learned_total: usize,
    app_handle: &AppHandle,
) {
    let _ = app_handle.emit("smart-memory-updated", learned_total);

    let my_gen = OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    win32::show_alert_overlay_no_activate(HWND(fg_hwnd as *mut _));
    let payload = SmartMemorySavedPayload { word, auto_learned };
    let _ = app_handle.emit_to("alert", "smart-memory-saved", &payload);

    let handle_clone = app_handle.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1200));
        if OVERLAY_HIDE_GEN.load(Ordering::SeqCst) == my_gen
            && !SMART_ALERT_VISIBLE.load(Ordering::SeqCst)
        {
            let _ = handle_clone.emit_to("alert", "smart-alert-hide", ());
            win32::hide_alert_overlay();
        }
    });
}

/// Applies the correction AND retroactively includes any contiguous preceding words in `sentence_history`
/// that were typed in the same wrong script and are plausible in `decision.target_script`.
fn apply_sentence_correction(
    fg_hwnd: HWND,
    expected_focus: isize,
    sequence: u64,
    original: &str,
    decision: &CorrectionDecision,
    current_script: ActiveScript,
    sentence_history: &mut Vec<CompletedWord>,
    append_space: bool,
    app_handle: &AppHandle,
    state: &SharedState,
) -> Option<ActiveScript> {
    let desired_primary: u32 = match decision.target_script {
        ActiveScript::Arabic => 0x01,
        ActiveScript::English => 0x09,
    };

    let target_layout = state.layouts.lock().ok().and_then(|layouts| {
        layouts
            .iter()
            .find(|l| l.primary_lang_id == desired_primary)
            .cloned()
    })?;

    let mut retro_words: Vec<&CompletedWord> = Vec::new();
    let mut extra_backspaces = 0usize;
    for prev in sentence_history.iter().rev() {
        if prev.script != current_script {
            break;
        }
        if !ai_engine::is_plausible_in_script(&prev.strokes, decision.target_script) {
            break;
        }
        if extra_backspaces + prev.typed_char_count + 1 > 90 {
            break;
        }
        extra_backspaces += prev.typed_char_count + 1;
        retro_words.push(prev);
    }
    retro_words.reverse();

    let mut original_text = String::new();
    let mut full_replacement = String::new();
    for w in &retro_words {
        original_text.push_str(&strokes_to_script_word(&w.strokes, current_script));
        original_text.push(' ');
        match decision.target_script {
            ActiveScript::Arabic => full_replacement.push_str(&w.ar_word),
            ActiveScript::English => full_replacement.push_str(&w.en_word),
        }
        full_replacement.push(' ');
    }
    original_text.push_str(original);
    full_replacement.push_str(&decision.corrected_word);
    if append_space {
        original_text.push(' ');
        full_replacement.push(' ');
    }
    if decision.target_script == ActiveScript::English && win32::is_caps_lock_on() {
        full_replacement = full_replacement.to_ascii_uppercase();
    }

    let total_backspaces =
        extra_backspaces + decision.typed_char_count + if append_space { 1 } else { 0 };

    thread::sleep(Duration::from_millis(10));
    if !matches!(get_foreground_ai_mode(state), Some((fg, AiMode::AutoReplace, _)) if fg == fg_hwnd)
        || sequence != INPUT_SEQUENCE.load(Ordering::SeqCst) {
        return None;
    }

    let hkl_raw = target_layout.hkl_raw as isize;
    if !win32::replace_typed_word_and_switch(
        fg_hwnd, expected_focus, total_backspaces, &full_replacement, hkl_raw,
    ) {
        return None;
    }

    record_correction(state, app_handle, Undo::new(
        fg_hwnd, expected_focus, sequence, original_text, &full_replacement, current_script,
    ), true);
    sentence_history.clear();

    let fg_raw = fg_hwnd.0 as isize;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(35));
        if INPUT_SEQUENCE.load(Ordering::SeqCst) == sequence {
            win32::switch_window_keyboard_layout(HWND(fg_raw as *mut _), hkl_raw);
        }
    });

    if let Some((exe_path, exe_name, window_title)) = win32::get_window_exe_info(fg_hwnd) {
        let evt = ActiveWindowEvent {
            exe_name,
            exe_path,
            window_title,
            switched_to_hkl: Some(target_layout.hkl.clone()),
            switched_to_label: Some(format!("✨ AI → {}", target_layout.friendly_name)),
        };
        if let Ok(mut last) = state.last_active.lock() {
            *last = Some(evt.clone());
        }
        let _ = app_handle.emit("active-window-changed", &evt);
    }

    Some(decision.target_script)
}

fn execute_confirmed_smart_alert(
    alert: PendingSmartAlert,
    expected_focus: isize,
    sequence: u64,
    current_strokes: &[MappedKey],
    app_handle: &AppHandle,
    state: &SharedState,
) -> Option<(isize, ActiveScript)> {
    let (mut original_text, _, total_backspaces, mut full_replacement) =
        build_alert_state_strings(&alert, current_strokes);
    if alert.target_script == ActiveScript::English && win32::is_caps_lock_on() {
        full_replacement = full_replacement.to_ascii_uppercase();
    }
    if total_backspaces == 0 || full_replacement.is_empty() {
        return None;
    }

    let desired_primary: u32 = match alert.target_script {
        ActiveScript::Arabic => 0x01,
        ActiveScript::English => 0x09,
    };

    let target_layout = state.layouts.lock().ok().and_then(|layouts| {
        layouts
            .iter()
            .find(|l| l.primary_lang_id == desired_primary)
            .cloned()
    })?;

    let saved_hwnd = HWND(alert.fg_hwnd as *mut _);
    let saved_root = win32::get_root_hwnd(saved_hwnd);
    let (target_fg, target_root) = win32::get_foreground_and_root()?;
    if target_root != saved_root {
        return None;
    }

    thread::sleep(Duration::from_millis(8));
    if !matches!(get_foreground_ai_mode(state), Some((fg, AiMode::SmartAlert, _)) if fg == target_fg)
        || sequence != INPUT_SEQUENCE.load(Ordering::SeqCst) {
        return None;
    }

    let hkl_raw = target_layout.hkl_raw as isize;
    if !win32::replace_typed_word_and_switch(
        target_fg, expected_focus, total_backspaces, &full_replacement, hkl_raw,
    ) {
        return None;
    }

    if alert.trailing_space && current_strokes.is_empty() {
        original_text.push(' ');
    }
    record_correction(state, app_handle, Undo::new(
        target_fg, expected_focus, sequence, original_text, &full_replacement, alert.current_script,
    ), false);
    let fg_raw = target_fg.0 as isize;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(35));
        if INPUT_SEQUENCE.load(Ordering::SeqCst) == sequence {
            win32::switch_window_keyboard_layout(HWND(fg_raw as *mut _), hkl_raw);
        }
    });

    if let Some((exe_path, exe_name, window_title)) = win32::get_window_exe_info(target_fg) {
        let evt = ActiveWindowEvent {
            exe_name,
            exe_path,
            window_title,
            switched_to_hkl: Some(target_layout.hkl.clone()),
            switched_to_label: Some(format!("🔔 تم التحويل → {}", target_layout.friendly_name)),
        };
        if let Ok(mut last) = state.last_active.lock() {
            *last = Some(evt.clone());
        }
        let _ = app_handle.emit("active-window-changed", &evt);
    }

    Some((fg_raw, alert.target_script))
}

fn commit_pending_word_memory(
    pending_word_memory: &mut Option<(ActiveScript, bool, String)>,
    strokes: &[MappedKey],
    state: &SharedState,
    app_handle: &AppHandle,
) {
    let Some((script, is_shift_lock, recorded_word)) = pending_word_memory.take() else {
        return;
    };
    if strokes.len() < 2 {
        return;
    }
    let full_word = strokes_to_script_word(strokes, script);
    if smart_memory::make_memory_key(script, &full_word)
        == smart_memory::make_memory_key(script, &recorded_word)
    {
        return;
    }
    if let Ok(mut cfg) = state.config.lock() {
        let saved = config::commit_config(&mut cfg, |updated| {
            if is_shift_lock {
                smart_memory::record_shift_pin(updated, script, &[full_word]);
            } else {
                smart_memory::record_dismissal(updated, script, &[full_word]);
            }
            Ok(smart_memory::count_learned_words(updated))
        });
        if let Ok(count) = saved {
            let _ = app_handle.emit("smart-memory-updated", count);
        }
    }
}

fn record_auto_replace_undo_if_recent(
    last_auto_replaced: &mut Option<(String, ActiveScript, Instant)>,
    state: &SharedState,
    app_handle: &AppHandle,
) {
    let Some((orig_word, orig_script, replaced_at)) = last_auto_replaced.take() else {
        return;
    };
    if Instant::now().saturating_duration_since(replaced_at) <= Duration::from_secs(4) {
        if let Ok(mut cfg) = state.config.lock() {
            let saved = config::commit_config(&mut cfg, |updated| {
                smart_memory::record_dismissal(updated, orig_script, &[orig_word]);
                Ok(smart_memory::count_learned_words(updated))
            });
            if let Ok(count) = saved {
                let _ = app_handle.emit("smart-memory-updated", count);
            }
        }
    }
}

fn run_ai_worker(
    rx: mpsc::Receiver<KeyMsg>,
    app_handle: AppHandle,
    state: Arc<SharedState>,
) {
    ai_engine::warmup_model();

    let mut strokes: Vec<MappedKey> = Vec::with_capacity(48);
    let mut sentence_history: Vec<CompletedWord> = Vec::with_capacity(10);
    let mut active_alert: Option<PendingSmartAlert> = None;
    let mut pending_word_memory: Option<(ActiveScript, bool, String)> = None;
    let mut active_input_focus = 0;
    let mut last_sequence = 0;
    let mut last_auto_replaced: Option<(String, ActiveScript, Instant)> = None;
    let mut confirmed_streak: usize = 0;
    let mut confirmed_script: Option<ActiveScript> = None;
    let mut word_tainted = false;
    let mut user_dismissed_word = false;
    let mut idle_checked = false;
    let mut word_script: Option<ActiveScript> = None;
    let mut active_ai_hwnd: Option<isize> = None;
    let mut recent_forced_script: Option<(isize, ActiveScript, Instant)> = None;
    let mut last_stroke_at = Instant::now();

    while let Some(msg_opt) = {
        if active_alert.is_some() {
            let elapsed = Instant::now().saturating_duration_since(last_stroke_at);
            let wait = Duration::from_secs(12).saturating_sub(elapsed);
            if wait.is_zero() {
                Some(None)
            } else {
                match rx.recv_timeout(wait) {
                    Ok(m) => Some(Some(m)),
                    Err(RecvTimeoutError::Timeout) => Some(None),
                    Err(RecvTimeoutError::Disconnected) => None,
                }
            }
        } else if !word_tainted && !user_dismissed_word && !idle_checked && strokes.len() >= 2 {
            let pause_ms = state
                .config
                .lock()
                .ok()
                .map_or(420, |c| c.settings.sensitivity.pause_ms(c.settings.smart_alert_mode));
            match rx.recv_timeout(Duration::from_millis(pause_ms)) {
                Ok(m) => Some(Some(m)),
                Err(RecvTimeoutError::Timeout) => Some(None),
                Err(RecvTimeoutError::Disconnected) => None,
            }
        } else {
            rx.recv().ok().map(Some)
        }
    } {
        let Some(msg) = msg_opt else {
            if active_alert.is_some() {
                if Instant::now().saturating_duration_since(last_stroke_at) >= Duration::from_secs(12)
                {
                    hide_smart_alert(&mut active_alert, &app_handle);
                    strokes.clear();
                    sentence_history.clear();
                    word_script = None;
                    word_tainted = false;
                }
                continue;
            }

            idle_checked = true;
            if win32::foreground_input_control().map(|hwnd| hwnd.0 as isize) != Some(active_input_focus) {
                continue;
            }
            if !word_tainted && !user_dismissed_word && strokes.len() >= 2 {
                if let Some((fg_hwnd, mode, sensitivity)) = get_foreground_ai_mode(&state) {
                    if active_ai_hwnd == Some(win32::get_root_hwnd(fg_hwnd).0 as isize) {
                        if let Some(script) = word_script {
                            let (skip_mem, mem_boost) =
                                check_strokes_smart_memory(&state, script, &strokes, false);
                            if !skip_mem {
                                let base_streak = if confirmed_script == Some(script) {
                                    confirmed_streak
                                } else {
                                    0
                                };
                                let eff_streak = sensitivity.streak(base_streak, mem_boost);
                                if let Some(decision) = ai_engine::evaluate_idle_pause_with_context(
                                    &strokes, script, eff_streak,
                                ) {
                                    match mode {
                                        AiMode::SmartAlert => {
                                            let completed_words = collect_retro_strokes(
                                                script,
                                                decision.target_script,
                                                &mut sentence_history,
                                            );
                                            let alert = PendingSmartAlert {
                                                fg_hwnd: fg_hwnd.0 as isize,
                                                current_script: script,
                                                target_script: decision.target_script,
                                                completed_words,
                                                trailing_space: false,
                                            };
                                            emit_and_show_smart_alert(
                                                &alert,
                                                &strokes,
                                                true,
                                                &app_handle,
                                            );
                                            active_alert = Some(alert);
                                        }
                                        AiMode::AutoReplace => {
                                            let orig_typed = strokes_to_script_word(&strokes, script);
                                            if let Some(new_script) = apply_sentence_correction(
                                                fg_hwnd,
                                                active_input_focus,
                                                last_sequence,
                                                &orig_typed,
                                                &decision,
                                                script,
                                                &mut sentence_history,
                                                false,
                                                &app_handle,
                                                &state,
                                            ) {
                                                last_auto_replaced =
                                                    Some((orig_typed, script, Instant::now()));
                                                recent_forced_script = Some((
                                                    win32::get_root_hwnd(fg_hwnd).0 as isize,
                                                    new_script,
                                                    Instant::now(),
                                                ));
                                                confirmed_script = Some(new_script);
                                                confirmed_streak = 1;
                                                strokes.clear();
                                                word_script = Some(new_script);
                                                word_tainted = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            continue;
        };

        if matches!(msg, KeyMsg::KeyPress { .. } | KeyMsg::ResetBuffer | KeyMsg::ManualLayoutSwitch) {
            cancel_undo(&app_handle, None);
        }
        match msg {
            KeyMsg::ResetBuffer => {
                active_input_focus = 0;
                recent_forced_script = None;
                last_auto_replaced = None;
                commit_pending_word_memory(&mut pending_word_memory, &strokes, &state, &app_handle);
                hide_smart_alert(&mut active_alert, &app_handle);
                strokes.clear();
                sentence_history.clear();
                confirmed_streak = 0;
                confirmed_script = None;
                word_tainted = false;
                user_dismissed_word = false;
                idle_checked = false;
                word_script = None;
                active_ai_hwnd = None;
            }
            KeyMsg::ManualLayoutSwitch => {
                // If user manually switched layout right after an auto-replacement, learn from that undo!
                record_auto_replace_undo_if_recent(&mut last_auto_replaced, &state, &app_handle);
                commit_pending_word_memory(&mut pending_word_memory, &strokes, &state, &app_handle);
                hide_smart_alert(&mut active_alert, &app_handle);
                strokes.clear();
                sentence_history.clear();
                confirmed_streak = 0;
                confirmed_script = None;
                recent_forced_script = None;
                word_tainted = false;
                user_dismissed_word = false;
                idle_checked = false;
                word_script = None;
            }
            KeyMsg::ConfirmSmartAlert => {
                OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
                SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
                SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
                let _ = app_handle.emit_to("alert", "smart-alert-hide", ());
                win32::hide_alert_overlay();

                if let Some(alert) = active_alert.take() {
                    let cand_words = extract_alert_memory_words(&alert, &strokes);
                    let source_script = alert.current_script;

                    if let Some((fg_raw, new_script)) = execute_confirmed_smart_alert(
                        alert,
                        active_input_focus,
                        last_sequence,
                        &strokes,
                        &app_handle,
                        &state,
                    ) {
                        if let Ok(mut cfg) = state.config.lock() {
                            let mut updated = cfg.clone();
                            if smart_memory::record_acceptance(&mut updated, source_script, &cand_words)
                                && config::save_config(&updated).is_ok()
                            {
                                *cfg = updated;
                            }
                        }
                        let root_raw = win32::get_root_hwnd(HWND(fg_raw as *mut _)).0 as isize;
                        recent_forced_script = Some((root_raw, new_script, Instant::now()));
                        confirmed_script = Some(new_script);
                        confirmed_streak = 2;
                        word_script = Some(new_script);
                    }
                }
                pending_word_memory = None;
                strokes.clear();
                sentence_history.clear();
                word_tainted = false;
                user_dismissed_word = false;
                idle_checked = false;
                last_stroke_at = Instant::now();
            }
            KeyMsg::DismissSmartAlert => {
                SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
                SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);

                if let Some(alert) = active_alert.take() {
                    let sc = alert.current_script;
                    let fg = alert.fg_hwnd;
                    let cand_words = extract_alert_memory_words(&alert, &strokes);
                    let newly_locked = state.config.lock().ok().and_then(|mut cfg| {
                        config::commit_config(&mut cfg, |updated| {
                            Ok(smart_memory::record_dismissal(updated, sc, &cand_words)
                                .map(|word| (word, smart_memory::count_learned_words(updated))))
                        })
                        .ok()
                        .flatten()
                    });

                    confirmed_script = Some(sc);
                    confirmed_streak = 3;
                    if !strokes.is_empty() {
                        user_dismissed_word = true;
                        pending_word_memory = Some((sc, false, strokes_to_script_word(&strokes, sc)));
                    }

                    if let Some((locked_w, total_cnt)) = newly_locked {
                        emit_memory_saved_feedback(fg, locked_w, true, total_cnt, &app_handle);
                    } else {
                        OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
                        let _ = app_handle.emit_to("alert", "smart-alert-hide", ());
                        win32::hide_alert_overlay();
                    }
                }
                sentence_history.clear();
                last_stroke_at = Instant::now();
            }
            KeyMsg::SaveToSmartMemory => {
                SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
                SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);

                if let Some(alert) = active_alert.take() {
                    let sc = alert.current_script;
                    let fg = alert.fg_hwnd;
                    let cand_words = extract_alert_memory_words(&alert, &strokes);
                    let pinned_info = state.config.lock().ok().and_then(|mut cfg| {
                        config::commit_config(&mut cfg, |updated| {
                            Ok(smart_memory::record_shift_pin(updated, sc, &cand_words)
                                .map(|word| (word, smart_memory::count_learned_words(updated))))
                        })
                        .ok()
                        .flatten()
                    });

                    confirmed_script = Some(sc);
                    confirmed_streak = 3;
                    if !strokes.is_empty() {
                        user_dismissed_word = true;
                        pending_word_memory = Some((sc, true, strokes_to_script_word(&strokes, sc)));
                    }

                    if let Some((saved_w, total_cnt)) = pinned_info {
                        emit_memory_saved_feedback(fg, saved_w, false, total_cnt, &app_handle);
                    } else {
                        OVERLAY_HIDE_GEN.fetch_add(1, Ordering::SeqCst);
                        let _ = app_handle.emit_to("alert", "smart-alert-hide", ());
                        win32::hide_alert_overlay();
                    }
                }
                sentence_history.clear();
                last_stroke_at = Instant::now();
            }
            KeyMsg::KeyPress {
                sequence,
                focus,
                vk,
                shift_effective,
                has_shortcut_mod,
            } => {
                if win32::foreground_input_control().map(|hwnd| hwnd.0 as isize) != Some(focus) {
                    continue;
                }
                active_input_focus = focus;
                last_sequence = sequence;
                let now = Instant::now();
                if now.duration_since(last_stroke_at) > Duration::from_secs(25) {
                    commit_pending_word_memory(
                        &mut pending_word_memory,
                        &strokes,
                        &state,
                        &app_handle,
                    );
                    hide_smart_alert(&mut active_alert, &app_handle);
                    strokes.clear();
                    sentence_history.clear();
                    confirmed_streak = 0;
                    confirmed_script = None;
                    word_tainted = false;
                    user_dismissed_word = false;
                    idle_checked = false;
                    word_script = None;
                    active_ai_hwnd = None;
                }
                last_stroke_at = now;

                if has_shortcut_mod || is_navigation_or_boundary_vk(vk) {
                    // Ctrl+Z right after an auto-replacement counts as a behavioral undo for Smart Memory!
                    if has_shortcut_mod && vk == 0x5A {
                        record_auto_replace_undo_if_recent(
                            &mut last_auto_replaced,
                            &state,
                            &app_handle,
                        );
                    }
                    commit_pending_word_memory(
                        &mut pending_word_memory,
                        &strokes,
                        &state,
                        &app_handle,
                    );
                    hide_smart_alert(&mut active_alert, &app_handle);
                    strokes.clear();
                    sentence_history.clear();
                    if vk as u16 == VK_RETURN.0
                        || vk as u16 == VK_ESCAPE.0
                        || vk as u16 == VK_DELETE.0
                        || (has_shortcut_mod && matches!(vk, 0x41 | 0x58 | 0x56))
                    {
                        confirmed_streak = 0;
                        confirmed_script = None;
                    }
                    word_tainted = false;
                    user_dismissed_word = false;
                    idle_checked = false;
                    word_script = None;
                    continue;
                }

                // Backspace handling
                if vk as u16 == VK_BACK.0 {
                    // Immediate Backspace after an Auto-Replace teaches Smart Memory!
                    record_auto_replace_undo_if_recent(
                        &mut last_auto_replaced,
                        &state,
                        &app_handle,
                    );

                    // A single Backspace can split a two-character Arabic mapping (لا).
                    // Discard the uncertain span instead of deleting adjacent text later.
                    let script = active_alert.as_ref().map(|a| a.current_script).or(word_script);
                    if script == Some(ActiveScript::Arabic)
                        && strokes.last().is_some_and(|key| key.ar.chars().count() > 1)
                    {
                        hide_smart_alert(&mut active_alert, &app_handle);
                        strokes.clear();
                        sentence_history.clear();
                        pending_word_memory = None;
                        word_tainted = true;
                        continue;
                    }

                    if let Some(ref mut alert) = active_alert {
                        alert.backspace(&mut strokes);

                        if alert.completed_words.is_empty() && strokes.is_empty() {
                            hide_smart_alert(&mut active_alert, &app_handle);
                            confirmed_streak = 0;
                            word_script = None;
                            user_dismissed_word = false;
                            pending_word_memory = None;
                        } else if let Some(ref al) = active_alert {
                            emit_and_show_smart_alert(al, &strokes, false, &app_handle);
                        }
                        idle_checked = false;
                        continue;
                    }

                    if strokes.pop().is_none() {
                        pending_word_memory = None;
                        if let Some(prev) = sentence_history.pop() {
                            strokes = prev.strokes;
                            word_script = Some(prev.script);
                            word_tainted = false;
                        } else {
                            confirmed_streak = 0;
                            confirmed_script = None;
                            word_script = None;
                            word_tainted = false;
                        }
                    } else if strokes.is_empty() {
                        pending_word_memory = None;
                        confirmed_streak = 0;
                        word_script = None;
                        word_tainted = false;
                        user_dismissed_word = false;
                    }
                    idle_checked = false;
                    continue;
                }

                // Space handling
                if vk as u16 == VK_SPACE.0 {
                    if strokes.is_empty() && active_alert.is_some() {
                        hide_smart_alert(&mut active_alert, &app_handle);
                        sentence_history.clear();
                    }
                    // If user had pinned/dismissed mid-word and now finished the word, commit the complete word to Smart Memory!
                    commit_pending_word_memory(
                        &mut pending_word_memory,
                        &strokes,
                        &state,
                        &app_handle,
                    );

                    // Fast Space (<220ms) between words while Smart Alert HUD is already visible
                    if let Some(ref mut alert) = active_alert {
                        if !strokes.is_empty() {
                            let (is_mem_locked, _) = check_strokes_smart_memory(
                                &state,
                                alert.current_script,
                                &strokes,
                                false,
                            );
                            if is_mem_locked
                                || ai_engine::is_strongly_confirmed_in_script(
                                    &strokes,
                                    alert.current_script,
                                )
                            {
                                let sc = alert.current_script;
                                hide_smart_alert(&mut active_alert, &app_handle);
                                confirmed_script = Some(sc);
                                confirmed_streak = 2;
                                strokes.clear();
                                word_script = None;
                                continue;
                            }
                            alert.completed_words.push(strokes.clone());
                            strokes.clear();
                        }
                        alert.trailing_space = true;
                        emit_and_show_smart_alert(alert, &strokes, false, &app_handle);
                        idle_checked = false;
                        continue;
                    }

                    if !word_tainted && !user_dismissed_word && !strokes.is_empty() {
                        if let Some((fg_hwnd, mode, sensitivity)) = get_foreground_ai_mode(&state) {
                            let effective_script = word_script.or_else(|| {
                                win32::get_foreground_primary_lang().and_then(|(_, prim)| {
                                    match prim {
                                        0x01 => Some(ActiveScript::Arabic),
                                        0x09 => Some(ActiveScript::English),
                                        _ => None,
                                    }
                                })
                            });

                            if let Some(script) = effective_script {
                                let (skip_mem, mem_boost) =
                                    check_strokes_smart_memory(&state, script, &strokes, false);

                                if skip_mem {
                                    // Word is permanently learned in Smart Memory for `script`!
                                    if confirmed_script == Some(script) {
                                        confirmed_streak = confirmed_streak.saturating_add(1);
                                    } else {
                                        confirmed_script = Some(script);
                                        confirmed_streak = 1;
                                    }
                                    sentence_history.clear();
                                } else {
                                    let base_streak = if confirmed_script == Some(script) {
                                        confirmed_streak
                                    } else {
                                        0
                                    };
                                    let eff_streak = sensitivity.streak(base_streak, mem_boost);
                                    let mut triggered = false;
                                    if strokes.len() >= 2 {
                                        if let Some(decision) = ai_engine::evaluate_word_with_context(
                                            &strokes, script, eff_streak,
                                        ) {
                                            match mode {
                                                AiMode::SmartAlert => {
                                                    let mut completed_words = collect_retro_strokes(
                                                        script,
                                                        decision.target_script,
                                                        &mut sentence_history,
                                                    );
                                                    completed_words.push(strokes.clone());
                                                    strokes.clear();
                                                    let alert = PendingSmartAlert {
                                                        fg_hwnd: fg_hwnd.0 as isize,
                                                        current_script: script,
                                                        target_script: decision.target_script,
                                                        completed_words,
                                                        trailing_space: true,
                                                    };
                                                    emit_and_show_smart_alert(
                                                        &alert,
                                                        &strokes,
                                                        true,
                                                        &app_handle,
                                                    );
                                                    active_alert = Some(alert);
                                                    triggered = true;
                                                }
                                                AiMode::AutoReplace => {
                                                    let orig_typed =
                                                        strokes_to_script_word(&strokes, script);
                                                    if let Some(new_script) =
                                                        apply_sentence_correction(
                                                            fg_hwnd,
                                                            active_input_focus,
                                                            last_sequence,
                                                            &orig_typed,
                                                            &decision,
                                                            script,
                                                            &mut sentence_history,
                                                            true,
                                                            &app_handle,
                                                            &state,
                                                        )
                                                    {
                                                        last_auto_replaced = Some((
                                                            orig_typed,
                                                            script,
                                                            Instant::now(),
                                                        ));
                                                        recent_forced_script = Some((
                                                            win32::get_root_hwnd(fg_hwnd).0
                                                                as isize,
                                                            new_script,
                                                            Instant::now(),
                                                        ));
                                                        confirmed_script = Some(new_script);
                                                        confirmed_streak = 1;
                                                        triggered = true;
                                                    }
                                                }
                                            }
                                        }
                                    }

                                    if !triggered {
                                        let opposite_script = match script {
                                            ActiveScript::Arabic => ActiveScript::English,
                                            ActiveScript::English => ActiveScript::Arabic,
                                        };
                                        if ai_engine::is_strongly_confirmed_in_script(
                                            &strokes, script,
                                        ) {
                                            if confirmed_script == Some(script) {
                                                confirmed_streak =
                                                    confirmed_streak.saturating_add(1);
                                            } else {
                                                confirmed_script = Some(script);
                                                confirmed_streak = 1;
                                            }
                                            if !ai_engine::is_plausible_in_script(
                                                &strokes,
                                                opposite_script,
                                            ) {
                                                sentence_history.clear();
                                            }
                                        }

                                        if ai_engine::is_plausible_in_script(
                                            &strokes,
                                            opposite_script,
                                        ) {
                                            let en_word: String =
                                                strokes.iter().map(|k| k.en).collect();
                                            let ar_word: String =
                                                strokes.iter().map(|k| k.ar).collect();
                                            let typed_char_count = match script {
                                                ActiveScript::English => en_word.chars().count(),
                                                ActiveScript::Arabic => ar_word.chars().count(),
                                            };
                                            if sentence_history.len() >= 10 {
                                                sentence_history.remove(0);
                                            }
                                            sentence_history.push(CompletedWord {
                                                strokes: strokes.clone(),
                                                script,
                                                typed_char_count,
                                                en_word,
                                                ar_word,
                                            });
                                        } else {
                                            sentence_history.clear();
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        // A second space or a dismissed word breaks the contiguous phrase.
                        sentence_history.clear();
                    }

                    strokes.clear();
                    word_tainted = false;
                    user_dismissed_word = false;
                    idle_checked = false;
                    word_script = None;
                    continue;
                }

                // Mapped bilingual character key
                if let Some(mapped) = ai_engine::map_vk_to_bilingual(vk, shift_effective) {
                    if let Some(ref mut alert) = active_alert {
                        let (_, _, cur_bs, _) = build_alert_state_strings(alert, &strokes);
                        if cur_bs < 140 && strokes.len() < 48 {
                            alert.trailing_space = false;
                            strokes.push(mapped);
                            // If continuing to type turns the word into a learned Smart Memory word, auto-hide the alert!
                            let (is_now_locked, _) = check_strokes_smart_memory(
                                &state,
                                alert.current_script,
                                &strokes,
                                false,
                            );
                            if is_now_locked {
                                let sc = alert.current_script;
                                hide_smart_alert(&mut active_alert, &app_handle);
                                confirmed_script = Some(sc);
                                confirmed_streak = 2;
                            } else {
                                emit_and_show_smart_alert(alert, &strokes, false, &app_handle);
                            }
                        } else {
                            hide_smart_alert(&mut active_alert, &app_handle);
                            strokes.clear();
                            word_tainted = true;
                        }
                        idle_checked = false;
                        continue;
                    }

                    if word_tainted {
                        continue;
                    }

                    let (fg_hwnd, mode, sensitivity) = if strokes.is_empty() {
                        let Some((fg, m, sensitivity)) = get_foreground_ai_mode(&state) else {
                            word_tainted = true;
                            sentence_history.clear();
                            continue;
                        };
                        let root_raw = win32::get_root_hwnd(fg).0 as isize;
                        if active_ai_hwnd != Some(root_raw) {
                            sentence_history.clear();
                            confirmed_streak = 0;
                            confirmed_script = None;
                        }
                        active_ai_hwnd = Some(root_raw);

                        word_script = recent_forced_script
                            .and_then(|(h, sc, at)| {
                                if h == root_raw && now.duration_since(at) < Duration::from_millis(700)
                                {
                                    Some(sc)
                                } else {
                                    None
                                }
                            })
                            .or_else(|| {
                                win32::get_foreground_primary_lang().and_then(|(_, prim)| {
                                    match prim {
                                        0x01 => Some(ActiveScript::Arabic),
                                        0x09 => Some(ActiveScript::English),
                                        _ => None,
                                    }
                                })
                            });
                        (fg, m, sensitivity)
                    } else {
                        let Some((fg, mode, sensitivity)) = get_foreground_ai_mode(&state) else {
                            word_tainted = true;
                            sentence_history.clear();
                            continue;
                        };
                        if active_ai_hwnd != Some(win32::get_root_hwnd(fg).0 as isize) {
                            word_tainted = true;
                            sentence_history.clear();
                            continue;
                        }
                        (fg, mode, sensitivity)
                    };

                    if strokes.len() < 48 {
                        strokes.push(mapped);
                        idle_checked = false;
                    } else {
                        word_tainted = true;
                        sentence_history.clear();
                        continue;
                    }

                    if !user_dismissed_word && strokes.len() >= 2 {
                        if let Some(script) = word_script {
                            let (skip_mem, mem_boost) =
                                check_strokes_smart_memory(&state, script, &strokes, true);
                            if !skip_mem {
                                let base_streak = if confirmed_script == Some(script) {
                                    confirmed_streak
                                } else {
                                    0
                                };
                                let eff_streak = sensitivity.streak(base_streak, mem_boost);
                                if let Some(decision) = ai_engine::evaluate_realtime_with_context(
                                    &strokes, script, eff_streak,
                                ) {
                                    match mode {
                                        AiMode::SmartAlert => {
                                            let completed_words = collect_retro_strokes(
                                                script,
                                                decision.target_script,
                                                &mut sentence_history,
                                            );
                                            let alert = PendingSmartAlert {
                                                fg_hwnd: fg_hwnd.0 as isize,
                                                current_script: script,
                                                target_script: decision.target_script,
                                                completed_words,
                                                trailing_space: false,
                                            };
                                            emit_and_show_smart_alert(
                                                &alert,
                                                &strokes,
                                                true,
                                                &app_handle,
                                            );
                                            active_alert = Some(alert);
                                        }
                                        AiMode::AutoReplace => {
                                            let orig_typed = strokes_to_script_word(&strokes, script);
                                            if let Some(new_script) = apply_sentence_correction(
                                                fg_hwnd,
                                                active_input_focus,
                                                last_sequence,
                                                &orig_typed,
                                                &decision,
                                                script,
                                                &mut sentence_history,
                                                false,
                                                &app_handle,
                                                &state,
                                            ) {
                                                last_auto_replaced =
                                                    Some((orig_typed, script, Instant::now()));
                                                recent_forced_script = Some((
                                                    win32::get_root_hwnd(fg_hwnd).0 as isize,
                                                    new_script,
                                                    Instant::now(),
                                                ));
                                                confirmed_script = Some(new_script);
                                                confirmed_streak = 1;
                                                strokes.clear();
                                                word_script = Some(new_script);
                                                word_tainted = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    commit_pending_word_memory(
                        &mut pending_word_memory,
                        &strokes,
                        &state,
                        &app_handle,
                    );
                    hide_smart_alert(&mut active_alert, &app_handle);
                    word_tainted = true;
                    sentence_history.clear();
                }
            }
        }
    }
}

pub fn start_ai_keyboard_monitor(app_handle: AppHandle, state: Arc<SharedState>) {
    sync_ai_enabled_flag(&state);

    let (tx, rx) = mpsc::channel::<KeyMsg>();
    let _ = KEY_TX.set(tx);

    thread::spawn(move || {
        run_ai_worker(rx, app_handle, state);
    });

    thread::spawn(move || unsafe {
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_kbd_proc), None, 0) else {
            return;
        };

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnhookWindowsHookEx(hook);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(en: &'static str, ar: &'static str) -> MappedKey {
        MappedKey { en, ar }
    }

    #[test]
    fn backspace_preserves_the_separator_and_previous_word() {
        let mut alert = PendingSmartAlert {
            fg_hwnd: 0,
            current_script: ActiveScript::English,
            target_script: ActiveScript::Arabic,
            completed_words: vec![vec![mk("h", "ا"), mk("i", "ه")]],
            trailing_space: false,
        };
        let mut strokes = vec![mk("b", "لا")];
        alert.backspace(&mut strokes);
        assert_eq!(build_alert_state_strings(&alert, &strokes).2, 3);
        alert.backspace(&mut strokes);
        assert_eq!(build_alert_state_strings(&alert, &strokes).0, "hi");
        assert_eq!(build_alert_state_strings(&alert, &strokes).2, 2);
    }

    #[test]
    fn test_smart_alert_mid_word_and_multi_word_preview() {
        let w1 = vec![
            mk("h", "ا"),
            mk("e", "ث"),
            mk("l", "م"),
            mk("l", "م"),
            mk("o", "خ"),
        ];
        let w2 = vec![
            mk("w", "ص"),
            mk("o", "خ"),
            mk("r", "ق"),
            mk("l", "م"),
            mk("d", "ي"),
        ];

        let alert = PendingSmartAlert {
            fg_hwnd: 0,
            current_script: ActiveScript::Arabic,
            target_script: ActiveScript::English,
            completed_words: vec![w1],
            trailing_space: false,
        };

        let (typed, conv, bs, rep) = build_alert_state_strings(&alert, &w2);
        assert_eq!(typed, "اثممخ صخقمي");
        assert_eq!(conv, "hello world");
        assert_eq!(bs, 11);
        assert_eq!(rep, "hello world");

        let mem_words = extract_alert_memory_words(&alert, &w2);
        assert!(mem_words.contains(&"صخقمي".to_string()));
        assert!(mem_words.contains(&"اثممخ صخقمي".to_string()));
    }

    #[test]
    fn test_smart_alert_trailing_space_and_lam_alef_count() {
        let hi_strokes = vec![mk("h", "ا"), mk("i", "ه")];
        let alert = PendingSmartAlert {
            fg_hwnd: 0,
            current_script: ActiveScript::Arabic,
            target_script: ActiveScript::English,
            completed_words: vec![hi_strokes],
            trailing_space: true,
        };

        let (typed, conv, bs, rep) = build_alert_state_strings(&alert, &[]);
        assert_eq!(typed, "اه");
        assert_eq!(conv, "hi");
        assert_eq!(bs, 3);
        assert_eq!(rep, "hi ");

        let book_strokes = vec![mk("b", "لا"), mk("o", "خ"), mk("o", "خ"), mk("k", "ن")];
        let alert_book = PendingSmartAlert {
            fg_hwnd: 0,
            current_script: ActiveScript::Arabic,
            target_script: ActiveScript::English,
            completed_words: vec![],
            trailing_space: false,
        };
        let (t2, c2, bs2, rep2) = build_alert_state_strings(&alert_book, &book_strokes);
        assert_eq!(t2, "لاخخن");
        assert_eq!(c2, "book");
        assert_eq!(bs2, 5);
        assert_eq!(rep2, "book");
    }
}
