use crate::ai_engine::{self, ActiveScript, CorrectionDecision, MappedKey};
use crate::config::SharedState;
use crate::models::{ActiveWindowEvent, SmartAlertPayload};
use crate::win32;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Special rule marker value indicating Smart AI Auto-Detection & Correction mode.
pub const AI_RULE_VALUE: &str = "AI";

static HAS_ANY_AI_ENABLED: AtomicBool = AtomicBool::new(false);

/// Atomic state shared with the low-level keyboard hook so `Enter`, `Space`, and `Esc`
/// can be intercepted in 0ms when the frosted-glass Smart Alert HUD is visible.
static SMART_ALERT_VISIBLE: AtomicBool = AtomicBool::new(false);
static SMART_ALERT_HAS_TRAILING_SPACE: AtomicBool = AtomicBool::new(false);
static SMART_ALERT_SHOWN_EPOCH_MS: AtomicU64 = AtomicU64::new(0);
static LAST_TYPED_CHAR_EPOCH_MS: AtomicU64 = AtomicU64::new(0);

static SWALLOW_NEXT_RETURN_KEYUP: AtomicBool = AtomicBool::new(false);
static SWALLOW_NEXT_SPACE_KEYUP: AtomicBool = AtomicBool::new(false);
static SWALLOW_NEXT_ESCAPE_KEYUP: AtomicBool = AtomicBool::new(false);

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiMode {
    /// Global Smart Alert Mode: flashes screen & displays glass prompt (`Enter` = convert, `Space` = dismiss)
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
    KeyPress {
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

static KEY_TX: OnceLock<Sender<KeyMsg>> = OnceLock::new();

pub fn notify_window_changed() {
    if let Some(tx) = KEY_TX.get() {
        let _ = tx.send(KeyMsg::ResetBuffer);
    }
}

pub fn sync_ai_enabled_flag(state: &SharedState) {
    let any_ai = state.config.lock().ok().map_or(false, |cfg| {
        if !cfg.settings.enabled {
            return false;
        }
        if cfg.settings.smart_alert_mode {
            return true;
        }
        if cfg
            .settings
            .default_hkl
            .as_deref()
            .map_or(false, |d| d.eq_ignore_ascii_case(AI_RULE_VALUE))
        {
            return true;
        }
        cfg.rules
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

            // Always swallow matching KEYUP if we swallowed its KEYDOWN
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
            }

            if (msg_type == WM_KEYDOWN || msg_type == WM_SYSKEYDOWN)
                && HAS_ANY_AI_ENABLED.load(Ordering::Relaxed)
            {
                let ctrl = GetAsyncKeyState(VK_CONTROL.0 as i32) < 0;
                let alt = GetAsyncKeyState(VK_MENU.0 as i32) < 0;
                let win = GetAsyncKeyState(VK_LWIN.0 as i32) < 0
                    || GetAsyncKeyState(VK_RWIN.0 as i32) < 0;
                let shift_down = GetAsyncKeyState(VK_SHIFT.0 as i32) < 0;

                // Behavioral tracking: detect manual Alt+Shift or Win+Space keyboard layout switch by the user
                let is_alt_shift = (matches!(vk, 0x10 | 0xA0 | 0xA1) && alt)
                    || (matches!(vk, 0x12 | 0xA4 | 0xA5) && shift_down);
                let is_win_space = vk_u16 == VK_SPACE.0 && win;
                if is_alt_shift || is_win_space {
                    if let Some(tx) = KEY_TX.get() {
                        let _ = tx.send(KeyMsg::ManualLayoutSwitch);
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

                    let caps_on = (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0;
                    let is_alpha = (0x41..=0x5A).contains(&vk);
                    let shift_effective = if is_alpha {
                        shift_down ^ caps_on
                    } else {
                        shift_down
                    };

                    if let Some(tx) = KEY_TX.get() {
                        let _ = tx.send(KeyMsg::KeyPress {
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

fn get_foreground_ai_mode(state: &SharedState) -> Option<(HWND, AiMode)> {
    let (fg, _root) = win32::get_foreground_and_root()?;
    let (_path, exe_name, _title) = win32::get_window_exe_info(fg)?;
    if exe_name == "keyswitch.exe" {
        return None;
    }
    let cfg = state.config.lock().ok()?;
    if !cfg.settings.enabled {
        return None;
    }
    if cfg.settings.smart_alert_mode {
        return Some((fg, AiMode::SmartAlert));
    }
    let rule_hkl = cfg.rules.get(&exe_name).map(|r| r.target_hkl.as_str());
    let effective = rule_hkl.or(cfg.settings.default_hkl.as_deref())?;
    if effective.eq_ignore_ascii_case(AI_RULE_VALUE) {
        Some((fg, AiMode::AutoReplace))
    } else {
        None
    }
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
        let t_w: String = match alert.current_script {
            ActiveScript::Arabic => word.iter().map(|k| k.ar).collect(),
            ActiveScript::English => word.iter().map(|k| k.en).collect(),
        };
        let c_w: String = match alert.target_script {
            ActiveScript::Arabic => word.iter().map(|k| k.ar).collect(),
            ActiveScript::English => word.iter().map(|k| k.en).collect(),
        };
        typed_words.push(t_w);
        converted_words.push(c_w);
    }

    if !current_strokes.is_empty() {
        let t_w: String = match alert.current_script {
            ActiveScript::Arabic => current_strokes.iter().map(|k| k.ar).collect(),
            ActiveScript::English => current_strokes.iter().map(|k| k.en).collect(),
        };
        let c_w: String = match alert.target_script {
            ActiveScript::Arabic => current_strokes.iter().map(|k| k.ar).collect(),
            ActiveScript::English => current_strokes.iter().map(|k| k.en).collect(),
        };
        typed_words.push(t_w);
        converted_words.push(c_w);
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
    let (typed_preview, converted_preview, _, _) =
        build_alert_state_strings(alert, current_strokes);
    if typed_preview.is_empty() {
        SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
        SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
        let _ = app_handle.emit("smart-alert-hide", ());
        win32::hide_alert_overlay();
        return;
    }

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
    let _ = app_handle.emit("smart-alert-show", &payload);
}

fn hide_smart_alert(active_alert: &mut Option<PendingSmartAlert>, app_handle: &AppHandle) {
    SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
    SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
    if active_alert.take().is_some() {
        let _ = app_handle.emit("smart-alert-hide", ());
        win32::hide_alert_overlay();
    }
}

/// Applies the correction AND retroactively includes any contiguous preceding words in `sentence_history`
/// that were typed in the same wrong script and are plausible in `decision.target_script`.
fn apply_sentence_correction(
    fg_hwnd: HWND,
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

    let mut full_replacement = String::new();
    for w in &retro_words {
        match decision.target_script {
            ActiveScript::Arabic => full_replacement.push_str(&w.ar_word),
            ActiveScript::English => full_replacement.push_str(&w.en_word),
        }
        full_replacement.push(' ');
    }
    full_replacement.push_str(&decision.corrected_word);
    if append_space {
        full_replacement.push(' ');
    }

    let total_backspaces =
        extra_backspaces + decision.typed_char_count + if append_space { 1 } else { 0 };

    thread::sleep(Duration::from_millis(10));

    let hkl_raw = target_layout.hkl_raw as isize;
    win32::replace_typed_word_and_switch(fg_hwnd, total_backspaces, &full_replacement, hkl_raw);

    sentence_history.clear();

    let fg_raw = fg_hwnd.0 as isize;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(35));
        win32::switch_window_keyboard_layout(HWND(fg_raw as *mut _), hkl_raw);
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
    current_strokes: &[MappedKey],
    app_handle: &AppHandle,
    state: &SharedState,
) -> Option<(isize, ActiveScript)> {
    let (_, _, total_backspaces, full_replacement) =
        build_alert_state_strings(&alert, current_strokes);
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
    let target_fg = match win32::get_foreground_and_root() {
        Some((cur_fg, cur_root)) if cur_root.0 == saved_root.0 => cur_fg,
        _ => saved_hwnd,
    };

    thread::sleep(Duration::from_millis(8));

    let hkl_raw = target_layout.hkl_raw as isize;
    win32::replace_typed_word_and_switch(target_fg, total_backspaces, &full_replacement, hkl_raw);

    let fg_raw = target_fg.0 as isize;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(35));
        win32::switch_window_keyboard_layout(HWND(fg_raw as *mut _), hkl_raw);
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

fn run_ai_worker(
    rx: mpsc::Receiver<KeyMsg>,
    app_handle: AppHandle,
    state: Arc<SharedState>,
) {
    ai_engine::warmup_model();

    let mut strokes: Vec<MappedKey> = Vec::with_capacity(48);
    let mut sentence_history: Vec<CompletedWord> = Vec::with_capacity(10);
    let mut active_alert: Option<PendingSmartAlert> = None;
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
            // Auto-expire an untouched Smart Alert after 10 seconds so Enter is never left intercepted indefinitely
            let elapsed = Instant::now().saturating_duration_since(last_stroke_at);
            let wait = Duration::from_secs(10).saturating_sub(elapsed);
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
                .map_or(420, |c| if c.settings.smart_alert_mode { 260 } else { 420 });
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
            // Timeout fired: either auto-expiring an idle Smart Alert (10s) or evaluating mid-word pause (260ms/420ms)
            if active_alert.is_some() {
                if Instant::now().saturating_duration_since(last_stroke_at) >= Duration::from_secs(10)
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
            if !word_tainted && !user_dismissed_word && strokes.len() >= 2 {
                if let Some((fg_hwnd, mode)) = get_foreground_ai_mode(&state) {
                    if active_ai_hwnd == Some(win32::get_root_hwnd(fg_hwnd).0 as isize) {
                        if let Some(script) = word_script {
                            let eff_streak = if confirmed_script == Some(script) {
                                confirmed_streak
                            } else {
                                0
                            };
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
                                        if let Some(new_script) = apply_sentence_correction(
                                            fg_hwnd,
                                            &decision,
                                            script,
                                            &mut sentence_history,
                                            false,
                                            &app_handle,
                                            &state,
                                        ) {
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
            continue;
        };

        match msg {
            KeyMsg::ResetBuffer => {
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
                SMART_ALERT_VISIBLE.store(false, Ordering::SeqCst);
                SMART_ALERT_HAS_TRAILING_SPACE.store(false, Ordering::SeqCst);
                let _ = app_handle.emit("smart-alert-hide", ());
                win32::hide_alert_overlay();

                if let Some(alert) = active_alert.take() {
                    if let Some((fg_raw, new_script)) =
                        execute_confirmed_smart_alert(alert, &strokes, &app_handle, &state)
                    {
                        let root_raw =
                            win32::get_root_hwnd(HWND(fg_raw as *mut _)).0 as isize;
                        recent_forced_script = Some((root_raw, new_script, Instant::now()));
                        confirmed_script = Some(new_script);
                        confirmed_streak = 2;
                        word_script = Some(new_script);
                    }
                }
                strokes.clear();
                sentence_history.clear();
                word_tainted = false;
                user_dismissed_word = false;
                idle_checked = false;
                last_stroke_at = Instant::now();
            }
            KeyMsg::DismissSmartAlert => {
                let cur_sc = active_alert.as_ref().map(|a| a.current_script);
                hide_smart_alert(&mut active_alert, &app_handle);
                if let Some(sc) = cur_sc {
                    confirmed_script = Some(sc);
                    confirmed_streak = 3;
                }
                if !strokes.is_empty() {
                    user_dismissed_word = true;
                }
                sentence_history.clear();
                last_stroke_at = Instant::now();
            }
            KeyMsg::KeyPress {
                vk,
                shift_effective,
                has_shortcut_mod,
            } => {
                let now = Instant::now();
                if now.duration_since(last_stroke_at) > Duration::from_secs(25) {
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

                // Backspace handling (NEVER taint an empty buffer when user clears an input box with Backspace!)
                if vk as u16 == VK_BACK.0 {
                    if let Some(ref mut alert) = active_alert {
                        if !strokes.is_empty() {
                            strokes.pop();
                        } else if alert.trailing_space {
                            alert.trailing_space = false;
                            if let Some(last_word) = alert.completed_words.pop() {
                                strokes = last_word;
                            }
                        } else if let Some(mut prev_word) = alert.completed_words.pop() {
                            prev_word.pop();
                            strokes = prev_word;
                        }

                        if alert.completed_words.is_empty() && strokes.is_empty() {
                            hide_smart_alert(&mut active_alert, &app_handle);
                            confirmed_streak = 0;
                            word_script = None;
                            user_dismissed_word = false;
                        } else if let Some(ref al) = active_alert {
                            emit_and_show_smart_alert(al, &strokes, false, &app_handle);
                        }
                        idle_checked = false;
                        continue;
                    }

                    if strokes.pop().is_none() {
                        // Buffer was empty (user backed over a space or cleared input box):
                        // If there was a completed word in `sentence_history`, step back into it;
                        // otherwise keep `word_tainted = false` so the very next word typed is tracked 100%!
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
                    // If Smart Alert is already visible and Space reached here, the user was typing fast (<220ms) between words!
                    if let Some(ref mut alert) = active_alert {
                        if !strokes.is_empty() {
                            if ai_engine::is_strongly_confirmed_in_script(
                                &strokes,
                                alert.current_script,
                            ) {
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
                        if let Some((fg_hwnd, mode)) = get_foreground_ai_mode(&state) {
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
                                let eff_streak = if confirmed_script == Some(script) {
                                    confirmed_streak
                                } else {
                                    0
                                };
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
                                                if let Some(new_script) = apply_sentence_correction(
                                                    fg_hwnd,
                                                    &decision,
                                                    script,
                                                    &mut sentence_history,
                                                    true,
                                                    &app_handle,
                                                    &state,
                                                ) {
                                                    recent_forced_script = Some((
                                                        fg_hwnd.0 as isize,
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
                                    if ai_engine::is_strongly_confirmed_in_script(&strokes, script)
                                    {
                                        if confirmed_script == Some(script) {
                                            confirmed_streak = confirmed_streak.saturating_add(1);
                                        } else {
                                            confirmed_script = Some(script);
                                            confirmed_streak = 1;
                                        }
                                        // Only clear retro buffer if the word is completely implausible in the opposite script
                                        if !ai_engine::is_plausible_in_script(
                                            &strokes,
                                            opposite_script,
                                        ) {
                                            sentence_history.clear();
                                        }
                                    }

                                    // Always retain any word that could make sense in the opposite language (e.g. "high"/"اهلا", "اه"/"hi")
                                    if ai_engine::is_plausible_in_script(&strokes, opposite_script)
                                    {
                                        let en_word: String = strokes.iter().map(|k| k.en).collect();
                                        let ar_word: String = strokes.iter().map(|k| k.ar).collect();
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
                    } else if word_tainted {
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
                    // If Smart Alert HUD is already visible, append stroke & live-update the preview!
                    if let Some(ref mut alert) = active_alert {
                        let (_, _, cur_bs, _) = build_alert_state_strings(alert, &strokes);
                        if cur_bs < 140 && strokes.len() < 48 {
                            alert.trailing_space = false;
                            strokes.push(mapped);
                            emit_and_show_smart_alert(alert, &strokes, false, &app_handle);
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

                    let (fg_hwnd, mode) = if strokes.is_empty() {
                        let Some((fg, m)) = get_foreground_ai_mode(&state) else {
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
                        (fg, m)
                    } else if active_ai_hwnd.is_some() {
                        let cur_fg = win32::get_foreground_and_root()
                            .map(|(f, _)| f)
                            .unwrap_or(HWND(active_ai_hwnd.unwrap() as *mut _));
                        let cur_mode = state.config.lock().ok().map_or(AiMode::AutoReplace, |c| {
                            if c.settings.smart_alert_mode {
                                AiMode::SmartAlert
                            } else {
                                AiMode::AutoReplace
                            }
                        });
                        (cur_fg, cur_mode)
                    } else {
                        word_tainted = true;
                        continue;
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
                            let eff_streak = if confirmed_script == Some(script) {
                                confirmed_streak
                            } else {
                                0
                            };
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
                                        if let Some(new_script) = apply_sentence_correction(
                                            fg_hwnd,
                                            &decision,
                                            script,
                                            &mut sentence_history,
                                            false,
                                            &app_handle,
                                            &state,
                                        ) {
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
                } else {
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
    fn test_smart_alert_mid_word_and_multi_word_preview() {
        // User typing "hello world" while keyboard is Arabic -> "اثممخ صخقمي"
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
    }

    #[test]
    fn test_smart_alert_trailing_space_and_lam_alef_count() {
        // User typed "اه " ("hi ") on Arabic keyboard (`trailing_space = true`)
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
        assert_eq!(bs, 3); // 2 Arabic chars + 1 trailing space
        assert_eq!(rep, "hi ");

        // Verify 2-char Arabic ligature 'لا' ('b' key) counts 2 chars for Backspace when typed on Arabic layout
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
        assert_eq!(bs2, 5); // 'ل' + 'ا' + 'خ' + 'خ' + 'ن' = 5 UTF-16 chars!
        assert_eq!(rep2, "book");
    }
}
