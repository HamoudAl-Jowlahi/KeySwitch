use crate::models::KeyboardLayoutInfo;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, HWND,
    LPARAM, MAX_PATH, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SLOCALIZEDDISPLAYNAME, LOCALE_SNATIVELANGUAGENAME,
};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, MonitorFromWindow, ReleaseDC,
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_FLAGS_AND_ATTRIBUTES,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_WRITE, REG_DWORD, REG_EXPAND_SZ, REG_OPEN_CREATE_OPTIONS, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, OpenProcess, QueryFullProcessImageNameW,
    SetEvent, TerminateProcess, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
    PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, SYNCHRONIZATION_ACCESS_RIGHTS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, GetKeyboardLayoutList, SendInput, HKL, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
    VK_BACK, VK_CAPITAL,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, IsUserAnAdmin, SHGetFileInfoW, ShellExecuteW, ShellLink, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DestroyIcon, EnumChildWindows, EnumWindows, FindWindowW,
    GetAncestor, GetForegroundWindow, GetGUIThreadInfo, GetIconInfo, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, MessageBoxW,
    PostMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, ASFW_ANY,
    GA_ROOT, GUITHREADINFO, GWL_EXSTYLE, HWND_TOPMOST, ICONINFO, MB_ICONERROR, MB_OK, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
    WM_CLOSE, WM_INPUTLANGCHANGEREQUEST, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

pub const MAIN_WINDOW_TITLE: &str = "KeySwitch — نظام تبديل لغة الكيبورد الذكي";
pub const LEGACY_MAIN_WINDOW_TITLE: &str = "KeySwitch — تبديل لغة الكيبورد تلقائياً حسب كل تطبيق";
pub const ALERT_OVERLAY_TITLE: &str = "KeySwitchSmartAlertOverlay";

const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\KeySwitch_SingleInstance_Mutex_v1";
const SHOW_WINDOW_EVENT_NAME: &str = "Local\\KeySwitch_ShowWindow_Event_v1";
const SYNCHRONIZE_RIGHT: SYNCHRONIZATION_ACCESS_RIGHTS = SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000);

static SINGLE_INSTANCE_MUTEX_HANDLE: OnceLock<isize> = OnceLock::new();
static SHOW_WINDOW_EVENT_HANDLE: OnceLock<isize> = OnceLock::new();

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Restores and focuses the main KeySwitch window at the Win32 level if it exists.
pub fn bring_main_window_to_front() {
    unsafe {
        let title_w = to_wide_null(MAIN_WINDOW_TITLE);
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
            if !hwnd.0.is_null() {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

/// Signals an already-running KeySwitch instance to restore and focus its Dashboard window,
/// transferring Win32 foreground activation rights so the window pops straight to the front.
pub fn activate_existing_keyswitch_instance() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);

        let event_w = to_wide_null(SHOW_WINDOW_EVENT_NAME);
        if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(event_w.as_ptr())) {
            let _ = SetEvent(ev);
            let _ = CloseHandle(ev);
        }

        // Direct Win32 fallback in case the running window is already created
        bring_main_window_to_front();
    }
}

/// Non-destructively peeks whether another KeySwitch instance already owns the single-instance mutex.
/// If so, activates its window and returns `true` without holding any kernel handles.
pub fn try_activate_if_already_running() -> bool {
    unsafe {
        let mutex_w = to_wide_null(SINGLE_INSTANCE_MUTEX_NAME);
        match OpenMutexW(SYNCHRONIZE_RIGHT, false, PCWSTR(mutex_w.as_ptr())) {
            Ok(h) => {
                let _ = CloseHandle(h);
                activate_existing_keyswitch_instance();
                true
            }
            Err(_) => {
                if GetLastError() == ERROR_ACCESS_DENIED {
                    // An elevated Administrator instance already holds the mutex
                    activate_existing_keyswitch_instance();
                    true
                } else {
                    false
                }
            }
        }
    }
}

/// Atomically acquires and retains the Win32 single-instance mutex and window-wakeup event.
/// - On normal duplicate launch (`wait_for_update_exit == false`): activates the existing window and returns `false`
///   instead of killing the running process (zero `taskkill` spawns, zero WebView2 lock collisions).
/// - On self-update restart (`wait_for_update_exit == true`, `--just-updated`): waits up to ~4s for the exiting
///   old process to release the mutex cleanly before taking over.
pub fn acquire_single_instance(wait_for_update_exit: bool) -> bool {
    let mutex_w = to_wide_null(SINGLE_INSTANCE_MUTEX_NAME);
    let event_w = to_wide_null(SHOW_WINDOW_EVENT_NAME);
    let max_attempts = if wait_for_update_exit { 26 } else { 1 };

    for attempt in 0..max_attempts {
        unsafe {
            match CreateMutexW(None, false, PCWSTR(mutex_w.as_ptr())) {
                Ok(h) => {
                    let last_err = GetLastError();
                    if last_err != ERROR_ALREADY_EXISTS {
                        let _ = SINGLE_INSTANCE_MUTEX_HANDLE.set(h.0 as isize);
                        if let Ok(ev) =
                            CreateEventW(None, false, false, PCWSTR(event_w.as_ptr()))
                        {
                            let _ = SHOW_WINDOW_EVENT_HANDLE.set(ev.0 as isize);
                        }
                        return true;
                    }

                    // Another instance currently holds the mutex
                    let _ = CloseHandle(h);

                    if !wait_for_update_exit {
                        activate_existing_keyswitch_instance();
                        return false;
                    }

                    // Self-update handover: give the old exiting process time to close WebView2 cleanly.
                    // Only if still stuck near the end of the 4s window, terminate the old window's PID directly via Win32.
                    if attempt == 20 {
                        let title_w = to_wide_null(MAIN_WINDOW_TITLE);
                        if let Ok(old_hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr()))
                        {
                            if !old_hwnd.0.is_null() {
                                let mut old_pid = 0u32;
                                GetWindowThreadProcessId(old_hwnd, Some(&mut old_pid));
                                if old_pid != 0 && old_pid != std::process::id() {
                                    if let Ok(proc_h) =
                                        OpenProcess(PROCESS_TERMINATE, false, old_pid)
                                    {
                                        let _ = TerminateProcess(proc_h, 0);
                                        let _ = CloseHandle(proc_h);
                                    }
                                }
                            }
                        }
                    }
                }
                Err(_) => {
                    if !wait_for_update_exit {
                        activate_existing_keyswitch_instance();
                        return false;
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    false
}

/// Spawns a zero-CPU background listener thread that waits on the Win32 wakeup event
/// and brings the main Tauri Dashboard window to the foreground whenever a second launch occurs.
pub fn spawn_single_instance_wakeup_listener(app_handle: AppHandle) {
    let Some(&raw_ev) = SHOW_WINDOW_EVENT_HANDLE.get() else {
        return;
    };
    if raw_ev == 0 {
        return;
    }

    std::thread::spawn(move || loop {
        let wait_res = unsafe { WaitForSingleObject(HANDLE(raw_ev as *mut _), INFINITE) };
        if wait_res != WAIT_OBJECT_0 {
            break;
        }
        if let Some(window) = app_handle.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        bring_main_window_to_front();
    });
}

/// Displays a native Windows error dialog if a fatal runtime initialization error ever occurs.
pub fn show_error_message_box(msg: &str) {
    unsafe {
        let title_w = to_wide_null("KeySwitch — خطأ في التشغيل");
        let text_w = to_wide_null(msg);
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(text_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Checks whether Caps Lock is currently toggled ON at the OS level (without modifying it).
pub fn is_caps_lock_on() -> bool {
    unsafe { (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 }
}

/// Applies click-through, non-activating, tool-window extended styles to the Smart Alert overlay
/// right at startup so it never appears in Alt+Tab or steals focus.
pub fn init_alert_overlay_styles() {
    unsafe {
        let title_w = to_wide_null(ALERT_OVERLAY_TITLE);
        if let Ok(alert_hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
            if !alert_hwnd.0.is_null() {
                let ex = GetWindowLongPtrW(alert_hwnd, GWL_EXSTYLE);
                let desired_flags = (WS_EX_LAYERED.0
                    | WS_EX_TRANSPARENT.0
                    | WS_EX_NOACTIVATE.0
                    | WS_EX_TOPMOST.0
                    | WS_EX_TOOLWINDOW.0) as isize;
                let _ = SetWindowLongPtrW(alert_hwnd, GWL_EXSTYLE, ex | desired_flags);
            }
        }
    }
}

/// Configures the Smart Alert overlay window as click-through, topmost, and non-activating (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`),
/// and shows it across the monitor containing `fg_hwnd` without stealing keyboard focus!
pub fn show_alert_overlay_no_activate(fg_hwnd: HWND) {
    unsafe {
        let title_w = to_wide_null(ALERT_OVERLAY_TITLE);
        let Ok(alert_hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) else {
            return;
        };
        if alert_hwnd.0.is_null() {
            return;
        }

        let ex = GetWindowLongPtrW(alert_hwnd, GWL_EXSTYLE);
        let desired_flags = (WS_EX_LAYERED.0
            | WS_EX_TRANSPARENT.0
            | WS_EX_NOACTIVATE.0
            | WS_EX_TOPMOST.0
            | WS_EX_TOOLWINDOW.0) as isize;
        let _ = SetWindowLongPtrW(alert_hwnd, GWL_EXSTYLE, ex | desired_flags);

        // Determine bounds of the monitor where the user is currently typing
        let (mut x, mut y, mut w, mut h) = (
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        );
        if !fg_hwnd.0.is_null() {
            let hmon = MonitorFromWindow(fg_hwnd, MONITOR_DEFAULTTONEAREST);
            if !hmon.0.is_null() {
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    x = mi.rcMonitor.left;
                    y = mi.rcMonitor.top;
                    w = mi.rcMonitor.right - mi.rcMonitor.left;
                    h = mi.rcMonitor.bottom - mi.rcMonitor.top;
                }
            }
        }

        let _ = SetWindowPos(
            alert_hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Hides the Smart Alert overlay window immediately without affecting active window focus.
pub fn hide_alert_overlay() {
    unsafe {
        let title_w = to_wide_null(ALERT_OVERLAY_TITLE);
        if let Ok(alert_hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
            if !alert_hwnd.0.is_null() {
                let _ = ShowWindow(alert_hwnd, SW_HIDE);
            }
        }
    }
}

/// Checks if the current process is running with Administrator privileges.
pub fn is_running_as_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

fn quote_windows_arg(arg: &str) -> String {
    if arg.is_empty() || arg.contains(' ') || arg.contains('\t') || arg.contains('"') {
        format!("\"{}\"", arg.replace('"', "\\\""))
    } else {
        arg.to_string()
    }
}

/// Relaunches the current executable requesting Administrator elevation ("runas").
pub fn relaunch_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != "--elevated-Attempted")
        .chain(std::iter::once("--elevated-Attempted".to_string()))
        .map(|a| quote_windows_arg(&a))
        .collect();
    let joined_args = args.join(" ");

    let verb = to_wide_null("runas");
    let exe_w = to_wide_null(&exe.to_string_lossy());
    let args_w = to_wide_null(&joined_args);

    unsafe {
        let res = ShellExecuteW(
            HWND::default(),
            PCWSTR(verb.as_ptr()),
            PCWSTR(exe_w.as_ptr()),
            PCWSTR(args_w.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (res.0 as isize) > 32
    }
}

/// Returns unique keyboard languages currently installed on Windows, deduplicated by primary language
/// (so e.g. having both ar-SA and ar-YE or Arabic 101/102 shows a single "العربية" option).
pub fn get_installed_keyboard_layouts() -> Vec<KeyboardLayoutInfo> {
    unsafe {
        let count = GetKeyboardLayoutList(None);
        if count <= 0 {
            return Vec::new();
        }
        let mut hkls = vec![HKL::default(); count as usize];
        let actual = GetKeyboardLayoutList(Some(&mut hkls));
        let mut results = Vec::new();
        let mut seen_primary_langs: HashSet<u32> = HashSet::new();
        let mut seen_short_codes: HashSet<String> = HashSet::new();

        for &hkl in hkls.iter().take(actual.max(0) as usize) {
            let raw = hkl.0 as isize as i64;
            let lang_id = (raw as u64 & 0xFFFF) as u32;
            let primary_lang_id = lang_id & 0x03FF;

            // Resolve BCP-47 locale name (e.g. "en-US", "ar-SA")
            let mut locale_buf = [0u16; 85];
            let len = LCIDToLocaleName(lang_id, Some(&mut locale_buf), 0);
            let locale_name = if len > 0 {
                from_wide_slice(&locale_buf)
            } else {
                format!("0x{:04X}", lang_id)
            };

            let short_code = locale_name
                .split('-')
                .next()
                .unwrap_or("??")
                .to_uppercase();

            // Deduplicate by primary language ID & short code so Arabic or English never appears twice
            if primary_lang_id != 0 && !seen_primary_langs.insert(primary_lang_id) {
                continue;
            }
            if !seen_short_codes.insert(short_code.clone()) {
                continue;
            }

            let locale_wide = to_wide_null(&locale_name);

            // Full localized display name
            let mut display_buf = [0u16; 128];
            let d_len = GetLocaleInfoEx(
                PCWSTR(locale_wide.as_ptr()),
                LOCALE_SLOCALIZEDDISPLAYNAME,
                Some(&mut display_buf),
            );
            let display_name = if d_len > 0 {
                from_wide_slice(&display_buf)
            } else {
                locale_name.clone()
            };

            // Native language name (e.g., "العربية", "English")
            let mut native_buf = [0u16; 128];
            let n_len = GetLocaleInfoEx(
                PCWSTR(locale_wide.as_ptr()),
                LOCALE_SNATIVELANGUAGENAME,
                Some(&mut native_buf),
            );
            let native_name = if n_len > 0 {
                from_wide_slice(&native_buf)
            } else {
                display_name.clone()
            };

            let friendly_name = match short_code.as_str() {
                "AR" => "العربية".to_string(),
                "EN" => "English".to_string(),
                _ => native_name,
            };

            let hkl_hex = format!("0x{:08X}", (raw as u64) & 0xFFFF_FFFF);

            results.push(KeyboardLayoutInfo {
                hkl: hkl_hex,
                hkl_raw: raw,
                primary_lang_id,
                locale_name,
                short_code,
                display_name,
                friendly_name,
            });
        }

        results
    }
}

/// Parse a hex HKL string (e.g. "0x04090409") into an isize value suitable for PostMessageW.
pub fn parse_hkl_hex(hkl_hex: &str) -> Option<isize> {
    let trimmed = hkl_hex.trim_start_matches("0x").trim_start_matches("0X");
    u64::from_str_radix(trimmed, 16).ok().map(|v| v as isize)
}

/// Resolves a saved rule's HKL hex against currently installed layouts (matching exact HKL first,
/// then falling back to primary language ID so rules remain valid across Arabic/English regional variants).
pub fn resolve_target_hkl<'a>(
    hkl_hex: &str,
    layouts: &'a [KeyboardLayoutInfo],
) -> Option<(isize, &'a KeyboardLayoutInfo)> {
    let parsed = parse_hkl_hex(hkl_hex)?;
    if let Some(exact) = layouts.iter().find(|l| l.hkl.eq_ignore_ascii_case(hkl_hex)) {
        return Some((exact.hkl_raw as isize, exact));
    }
    let target_primary = (parsed as u64 & 0x03FF) as u32;
    if target_primary != 0 {
        if let Some(by_lang) = layouts.iter().find(|l| l.primary_lang_id == target_primary) {
            return Some((by_lang.hkl_raw as isize, by_lang));
        }
    }
    None
}

/// Returns the current foreground window and its root top-level ancestor HWND.
pub fn get_foreground_and_root() -> Option<(HWND, HWND)> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        let root = GetAncestor(fg, GA_ROOT);
        let effective_root = if root.0.is_null() { fg } else { root };
        Some((fg, effective_root))
    }
}

/// Returns the root top-level ancestor HWND for a given HWND.
pub fn get_root_hwnd(hwnd: HWND) -> HWND {
    unsafe {
        if hwnd.0.is_null() {
            return hwnd;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if root.0.is_null() {
            hwnd
        } else {
            root
        }
    }
}

struct UwpChildSearch {
    host_pid: u32,
    found_pid: u32,
    found_hwnd: HWND,
}

unsafe extern "system" fn enum_uwp_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = &mut *(lparam.0 as *mut UwpChildSearch);
    let mut child_pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut child_pid));
    if child_pid != 0 && child_pid != state.host_pid {
        state.found_pid = child_pid;
        state.found_hwnd = hwnd;
        return BOOL(0); // stop enumerating
    }
    BOOL(1)
}

unsafe fn post_lang_to_thread_gui(thread_id: u32, target_hkl: isize, posted: &mut Vec<isize>) {
    let mut gui_info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if GetGUIThreadInfo(thread_id, &mut gui_info).is_ok() {
        for candidate in [gui_info.hwndFocus, gui_info.hwndActive] {
            if !candidate.0.is_null() && !posted.contains(&(candidate.0 as isize)) {
                let _ = PostMessageW(
                    candidate,
                    WM_INPUTLANGCHANGEREQUEST,
                    WPARAM(0),
                    LPARAM(target_hkl),
                );
                posted.push(candidate.0 as isize);
            }
        }
    }
}

/// Switches the keyboard layout immediately for the target window, its root frame,
/// its focused child control (including cross-thread WinUI3/RichEditD2DPT controls like Windows 11 Notepad!),
/// and any hosted UWP CoreWindow.
pub fn switch_window_keyboard_layout(hwnd: HWND, target_hkl: isize) -> bool {
    unsafe {
        if hwnd.0.is_null() {
            return false;
        }

        let root_hwnd = get_root_hwnd(hwnd);
        let mut posted: Vec<isize> = Vec::with_capacity(8);

        // 0. Query global active foreground GUI thread (`0`) — catches multi-threaded controls like Windows 11 Notepad RichEditD2DPT!
        post_lang_to_thread_gui(0, target_hkl, &mut posted);

        let mut host_pid = 0u32;
        let thread_id = GetWindowThreadProcessId(root_hwnd, Some(&mut host_pid));

        // 1. Focused / active controls on the primary window thread
        if thread_id != 0 {
            post_lang_to_thread_gui(thread_id, target_hkl, &mut posted);
        }

        // 2. Check for UWP child CoreWindow (e.g. WhatsApp, Windows 11 Notepad, Terminal, Calculator)
        if host_pid != 0 {
            let mut search = UwpChildSearch {
                host_pid,
                found_pid: 0,
                found_hwnd: HWND::default(),
            };
            let _ = EnumChildWindows(
                root_hwnd,
                Some(enum_uwp_child_proc),
                LPARAM(&mut search as *mut UwpChildSearch as isize),
            );
            if !search.found_hwnd.0.is_null() {
                let child_thread = GetWindowThreadProcessId(search.found_hwnd, None);
                post_lang_to_thread_gui(child_thread, target_hkl, &mut posted);
                if !posted.contains(&(search.found_hwnd.0 as isize)) {
                    let _ = PostMessageW(
                        search.found_hwnd,
                        WM_INPUTLANGCHANGEREQUEST,
                        WPARAM(0),
                        LPARAM(target_hkl),
                    );
                    posted.push(search.found_hwnd.0 as isize);
                }
            }
        }

        // 3. Target hwnd & root top-level frame hwnd
        for top in [hwnd, root_hwnd] {
            if !top.0.is_null() && !posted.contains(&(top.0 as isize)) {
                let _ = PostMessageW(
                    top,
                    WM_INPUTLANGCHANGEREQUEST,
                    WPARAM(0),
                    LPARAM(target_hkl),
                );
                posted.push(top.0 as isize);
            }
        }

        !posted.is_empty()
    }
}

/// Detects the active primary language ID (e.g. `0x01` = Arabic, `0x09` = English) of the currently focused control/window.
pub fn get_foreground_primary_lang() -> Option<(HWND, u32)> {
    unsafe {
        let (fg, root) = get_foreground_and_root()?;
        let mut host_pid = 0u32;
        let mut target_thread = GetWindowThreadProcessId(root, Some(&mut host_pid));

        // 1. First query global foreground GUI thread (`0`) — accurately finds cross-thread focused editors
        // such as `RichEditD2DPT` inside Windows 11 Notepad, Word, and WinUI3 apps!
        let mut global_gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(0, &mut global_gui).is_ok() {
            let focus_hwnd = if !global_gui.hwndFocus.0.is_null() {
                global_gui.hwndFocus
            } else {
                global_gui.hwndActive
            };
            if !focus_hwnd.0.is_null() {
                let focus_thread = GetWindowThreadProcessId(focus_hwnd, None);
                if focus_thread != 0 {
                    target_thread = focus_thread;
                }
            }
        } else if target_thread != 0 {
            let mut gui_info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(target_thread, &mut gui_info).is_ok()
                && !gui_info.hwndFocus.0.is_null()
            {
                let focus_thread = GetWindowThreadProcessId(gui_info.hwndFocus, None);
                if focus_thread != 0 {
                    target_thread = focus_thread;
                }
            }
        }

        // ONLY unwrap child CoreWindow thread if the host is actually ApplicationFrameHost.exe (UWP)
        if host_pid != 0 {
            let is_uwp_host = get_process_exe_path(host_pid)
                .and_then(|p| Path::new(&p).file_name().map(|n| n.to_string_lossy().to_lowercase()))
                .map_or(false, |n| n == "applicationframehost.exe");

            if is_uwp_host {
                let mut search = UwpChildSearch {
                    host_pid,
                    found_pid: 0,
                    found_hwnd: HWND::default(),
                };
                let _ = EnumChildWindows(
                    root,
                    Some(enum_uwp_child_proc),
                    LPARAM(&mut search as *mut UwpChildSearch as isize),
                );
                if !search.found_hwnd.0.is_null() {
                    let uwp_thread = GetWindowThreadProcessId(search.found_hwnd, None);
                    if uwp_thread != 0 {
                        target_thread = uwp_thread;
                    }
                }
            }
        }

        if target_thread == 0 {
            return None;
        }

        let hkl = GetKeyboardLayout(target_thread);
        let primary = ((hkl.0 as usize) & 0x03FF) as u32;
        Some((fg, primary))
    }
}

/// Erases `backspaces` characters in the active control, injects `replacement_text` via Unicode `SendInput`,
/// and immediately switches the active window's keyboard layout to `target_hkl`.
pub fn replace_typed_word_and_switch(
    hwnd: HWND,
    backspaces: usize,
    replacement_text: &str,
    target_hkl: isize,
) {
    unsafe {
        if backspaces > 0 {
            let mut bs_inputs: Vec<INPUT> = Vec::with_capacity(backspaces * 2);
            for _ in 0..backspaces {
                bs_inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_BACK,
                            wScan: 0,
                            dwFlags: KEYBD_EVENT_FLAGS(0),
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
                bs_inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_BACK,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
            let _ = SendInput(&bs_inputs, std::mem::size_of::<INPUT>() as i32);
            // Brief 6ms gap ensures Chromium/Electron/React text editors finish deleting before Unicode insertion
            std::thread::sleep(std::time::Duration::from_millis(6));
        }

        let utf16: Vec<u16> = replacement_text.encode_utf16().collect();
        if !utf16.is_empty() {
            let mut text_inputs: Vec<INPUT> = Vec::with_capacity(utf16.len() * 2);
            for code_unit in utf16 {
                text_inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: code_unit,
                            dwFlags: KEYEVENTF_UNICODE,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
                text_inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: code_unit,
                            dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                });
            }
            let _ = SendInput(&text_inputs, std::mem::size_of::<INPUT>() as i32);
        }

        switch_window_keyboard_layout(hwnd, target_hkl);
    }
}

/// Query full executable path from a Windows process ID.
pub fn get_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let res = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(handle);
        if res.is_ok() && size > 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }
}

/// Resolves the effective PID for a window (ONLY unwrapping ApplicationFrameHost.exe for UWP apps).
pub fn get_effective_window_pid(hwnd: HWND) -> u32 {
    unsafe {
        if hwnd.0.is_null() {
            return 0;
        }
        let root = get_root_hwnd(hwnd);
        let mut pid = 0u32;
        GetWindowThreadProcessId(root, Some(&mut pid));
        if pid == 0 {
            return 0;
        }

        let is_uwp_host = get_process_exe_path(pid)
            .and_then(|p| Path::new(&p).file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .map_or(false, |n| n == "applicationframehost.exe");

        if is_uwp_host {
            let mut search = UwpChildSearch {
                host_pid: pid,
                found_pid: 0,
                found_hwnd: HWND::default(),
            };
            let _ = EnumChildWindows(
                root,
                Some(enum_uwp_child_proc),
                LPARAM(&mut search as *mut UwpChildSearch as isize),
            );
            if search.found_pid != 0 {
                return search.found_pid;
            }
        }
        pid
    }
}

/// Returns (exe_path, exe_name_lowercase, window_title) for a given HWND.
/// Handles UWP / Microsoft Store apps hosted inside ApplicationFrameHost.exe.
pub fn get_window_exe_info(hwnd: HWND) -> Option<(String, String, String)> {
    unsafe {
        if hwnd.0.is_null() {
            return None;
        }
        let root = get_root_hwnd(hwnd);
        let mut pid = 0u32;
        GetWindowThreadProcessId(root, Some(&mut pid));
        if pid == 0 {
            return None;
        }

        let mut exe_path = get_process_exe_path(pid)?;
        let mut exe_name = Path::new(&exe_path)
            .file_name()?
            .to_string_lossy()
            .to_lowercase();

        // If this is a UWP host frame, find the real child app process
        if exe_name == "applicationframehost.exe" {
            let mut search = UwpChildSearch {
                host_pid: pid,
                found_pid: 0,
                found_hwnd: HWND::default(),
            };
            let _ = EnumChildWindows(
                root,
                Some(enum_uwp_child_proc),
                LPARAM(&mut search as *mut UwpChildSearch as isize),
            );
            if search.found_pid != 0 {
                if let Some(real_path) = get_process_exe_path(search.found_pid) {
                    if let Some(real_name) = Path::new(&real_path).file_name() {
                        exe_name = real_name.to_string_lossy().to_lowercase();
                        exe_path = real_path;
                    }
                }
            }
        }

        let mut title_buf = [0u16; 256];
        let title_len = GetWindowTextW(root, &mut title_buf);
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        Some((exe_path, exe_name, title))
    }
}

/// Lists all currently running applications with visible top-level windows (including elevated Admin windows).
/// Returns Vec<(exe_path, window_title)>.
pub fn get_running_window_apps() -> Vec<(String, String)> {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() {
            let list = &mut *(lparam.0 as *mut Vec<(String, String)>);
            if let Some((path, _name, title)) = get_window_exe_info(hwnd) {
                if !title.trim().is_empty() {
                    list.push((path, title));
                }
            }
        }
        BOOL(1)
    }

    let mut apps: Vec<(String, String)> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut apps as *mut Vec<(String, String)> as isize),
        );
    }
    apps
}

/// Reads a specific `StringFileInfo` field (such as `"ProductName"`, `"ProductVersion"`, or `"FileDescription"`)
/// from an `.exe` file's compiled Win32 PE VersionInfo resource.
pub fn get_exe_version_field(exe_path: &str, field: &str) -> Option<String> {
    unsafe {
        let wide_path = to_wide_null(exe_path);
        let size = GetFileVersionInfoSizeW(PCWSTR(wide_path.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        GetFileVersionInfoW(
            PCWSTR(wide_path.as_ptr()),
            0,
            size,
            buf.as_mut_ptr() as *mut _,
        )
        .ok()?;

        let trans_query = to_wide_null("\\VarFileInfo\\Translation");
        let mut trans_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut trans_len = 0u32;

        let mut lang_cp_pairs = Vec::new();
        if VerQueryValueW(
            buf.as_ptr() as *const _,
            PCWSTR(trans_query.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
            && !trans_ptr.is_null()
            && trans_len >= 4
        {
            let words =
                std::slice::from_raw_parts(trans_ptr as *const u16, (trans_len / 2) as usize);
            for pair in words.chunks_exact(2) {
                lang_cp_pairs.push(format!("{:04x}{:04x}", pair[0], pair[1]));
            }
        }
        lang_cp_pairs.push("040904b0".to_string());
        lang_cp_pairs.push("040904e4".to_string());
        lang_cp_pairs.push("000004b0".to_string());

        for lcp in &lang_cp_pairs {
            let query = to_wide_null(&format!("\\StringFileInfo\\{}\\{}", lcp, field));
            let mut val_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
            let mut val_len = 0u32;
            if VerQueryValueW(
                buf.as_ptr() as *const _,
                PCWSTR(query.as_ptr()),
                &mut val_ptr,
                &mut val_len,
            )
            .as_bool()
                && !val_ptr.is_null()
                && val_len > 1
            {
                let slice = std::slice::from_raw_parts(val_ptr as *const u16, val_len as usize);
                let text = from_wide_slice(slice).trim().to_string();
                if !text.is_empty() && !text.eq_ignore_ascii_case("TODO: <File description>") {
                    return Some(text);
                }
            }
        }
        None
    }
}

/// Reads the localized `FileDescription` or `ProductName` from an `.exe` file's version resource.
pub fn get_exe_friendly_name(exe_path: &str) -> Option<String> {
    get_exe_version_field(exe_path, "FileDescription")
        .or_else(|| get_exe_version_field(exe_path, "ProductName"))
}

/// Verifies via compiled Win32 PE VersionInfo that a file on disk is genuinely a KeySwitch executable
/// before replacing or cleaning up an outdated copy.
pub fn is_verified_keyswitch_exe(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let s = path.to_string_lossy();
    if let Some(prod) = get_exe_version_field(&s, "ProductName") {
        if prod.to_ascii_lowercase().contains("keyswitch") {
            return true;
        }
    }
    if let Some(desc) = get_exe_version_field(&s, "FileDescription") {
        if desc.to_ascii_lowercase().contains("keyswitch") {
            return true;
        }
    }
    false
}

/// Creates or updates a Windows `.lnk` shortcut pointing cleanly to `target_exe`.
pub fn create_shortcut(lnk_path: &Path, target_exe: &Path, description: &str) -> bool {
    if let Some(parent) = lnk_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let work_dir = target_exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_string_lossy()
        .to_string();
    let exe_str = target_exe.to_string_lossy().to_string();

    unsafe {
        let com_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let ok = (|| -> Option<()> {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let exe_w = to_wide_null(&exe_str);
            let dir_w = to_wide_null(&work_dir);
            let desc_w = to_wide_null(description);

            link.SetPath(PCWSTR(exe_w.as_ptr())).ok()?;
            let _ = link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()));
            let _ = link.SetDescription(PCWSTR(desc_w.as_ptr()));
            let _ = link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0);

            let persist: IPersistFile = link.cast().ok()?;
            let lnk_w = to_wide_null(&lnk_path.to_string_lossy());
            persist.Save(PCWSTR(lnk_w.as_ptr()), true).ok()?;
            Some(())
        })()
        .is_some();

        if com_init.is_ok() {
            CoUninitialize();
        }
        ok
    }
}

/// Resolves a Windows `.lnk` shortcut file to its target executable path using COM IShellLinkW.
pub fn resolve_shortcut(lnk_path: &Path) -> Option<String> {
    unsafe {
        let com_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> Option<String> {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let persist: IPersistFile = link.cast().ok()?;
            let wide_lnk = to_wide_null(&lnk_path.to_string_lossy());
            persist.Load(PCWSTR(wide_lnk.as_ptr()), STGM_READ).ok()?;

            // Flag 0 resolves standard paths and environment variables properly
            let mut target_buf = [0u16; MAX_PATH as usize * 2];
            if link
                .GetPath(&mut target_buf, std::ptr::null_mut(), 0)
                .is_ok()
            {
                let target = expand_env_vars(&from_wide_slice(&target_buf));
                if !target.is_empty() && !target.to_lowercase().contains("\\windows\\installer\\") {
                    return Some(target);
                }
            }

            None
        })();

        if com_init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

fn expand_env_vars(raw: &str) -> String {
    let mut out = raw.trim().trim_matches('"').to_string();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "LOCALAPPDATA", "APPDATA", "SystemRoot", "windir", "USERPROFILE"] {
        let token = format!("%{}%", var);
        if out.to_lowercase().contains(&token.to_lowercase()) {
            if let Ok(val) = std::env::var(var) {
                // Case-insensitive replace
                let lower = out.to_lowercase();
                let tok_lower = token.to_lowercase();
                if let Some(idx) = lower.find(&tok_lower) {
                    out.replace_range(idx..idx + token.len(), &val);
                }
            }
        }
    }
    out
}

/// Cleans a registry executable or DisplayIcon string like `"C:\Program Files\App\app.exe",0` into `C:\Program Files\App\app.exe`.
fn clean_exe_reference(raw: &str) -> Option<String> {
    let mut s = expand_env_vars(raw);
    if s.is_empty() {
        return None;
    }
    // Strip trailing icon index like `,0` or `,-101`
    if let Some(comma_idx) = s.rfind(',') {
        let tail = s[comma_idx + 1..].trim();
        if tail.parse::<i32>().is_ok() {
            s.truncate(comma_idx);
        }
    }
    s = s.trim().trim_matches('"').to_string();
    let lower = s.to_lowercase();
    if let Some(exe_pos) = lower.find(".exe") {
        s.truncate(exe_pos + 4);
        return Some(s);
    }
    None
}

unsafe fn read_reg_string(hkey: HKEY, value_name: Option<&str>) -> Option<String> {
    let val_w = value_name.map(to_wide_null);
    let val_ptr = val_w
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());

    let mut reg_type = REG_VALUE_TYPE::default();
    let mut byte_len = 0u32;
    if RegQueryValueExW(
        hkey,
        val_ptr,
        None,
        Some(&mut reg_type),
        None,
        Some(&mut byte_len),
    )
    .is_err()
        || byte_len == 0
    {
        return None;
    }
    if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
        return None;
    }

    let mut buf = vec![0u16; (byte_len as usize / 2) + 2];
    if RegQueryValueExW(
        hkey,
        val_ptr,
        None,
        Some(&mut reg_type),
        Some(buf.as_mut_ptr() as *mut u8),
        Some(&mut byte_len),
    )
    .is_ok()
    {
        let s = from_wide_slice(&buf).trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    } else {
        None
    }
}

unsafe fn read_reg_dword(hkey: HKEY, value_name: &str) -> Option<u32> {
    let val_w = to_wide_null(value_name);
    let mut reg_type = REG_VALUE_TYPE::default();
    let mut data = 0u32;
    let mut len = std::mem::size_of::<u32>() as u32;
    if RegQueryValueExW(
        hkey,
        PCWSTR(val_w.as_ptr()),
        None,
        Some(&mut reg_type),
        Some(&mut data as *mut u32 as *mut u8),
        Some(&mut len),
    )
    .is_ok()
        && reg_type == REG_DWORD
    {
        Some(data)
    } else {
        None
    }
}

/// Discovers installed desktop apps from Windows Registry (`App Paths` + `Uninstall` keys in HKLM & HKCU).
/// Returns Vec<(display_name, exe_path)>.
pub fn discover_registry_apps() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();

    unsafe {
        // 1. Scan `App Paths` (catches Visual Studio devenv.exe, Photoshop.exe, AutoCAD acad.exe, Office, browsers, etc.)
        let app_paths_roots = [
            (HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths"),
            (HKEY_CURRENT_USER, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths"),
        ];

        for (root, subkey_str) in app_paths_roots {
            let subkey_w = to_wide_null(subkey_str);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey).is_ok() {
                let mut idx = 0u32;
                loop {
                    let mut name_buf = [0u16; 260];
                    let mut name_len = name_buf.len() as u32;
                    if RegEnumKeyExW(
                        hkey,
                        idx,
                        PWSTR(name_buf.as_mut_ptr()),
                        &mut name_len,
                        None,
                        PWSTR::null(),
                        None,
                        None,
                    )
                    .is_err()
                    {
                        break;
                    }
                    idx += 1;

                    let sub_name = from_wide_slice(&name_buf[..name_len as usize]);
                    if !sub_name.to_lowercase().ends_with(".exe") {
                        continue;
                    }

                    let child_w = to_wide_null(&sub_name);
                    let mut child_key = HKEY::default();
                    if RegOpenKeyExW(hkey, PCWSTR(child_w.as_ptr()), 0, KEY_READ, &mut child_key)
                        .is_ok()
                    {
                        if let Some(raw_default) = read_reg_string(child_key, None) {
                            if let Some(exe_path) = clean_exe_reference(&raw_default) {
                                if Path::new(&exe_path).exists() {
                                    let nice_name = get_exe_friendly_name(&exe_path)
                                        .unwrap_or_else(|| {
                                            sub_name
                                                .strip_suffix(".exe")
                                                .or_else(|| sub_name.strip_suffix(".EXE"))
                                                .unwrap_or(&sub_name)
                                                .to_string()
                                        });
                                    found.push((nice_name, exe_path));
                                }
                            }
                        }
                        let _ = RegCloseKey(child_key);
                    }
                }
                let _ = RegCloseKey(hkey);
            }
        }

        // 2. Scan `Uninstall` keys (64-bit HKLM, 32-bit WOW6432Node HKLM, and HKCU)
        let uninstall_roots = [
            (HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            (HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
            (HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
        ];

        for (root, subkey_str) in uninstall_roots {
            let subkey_w = to_wide_null(subkey_str);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey).is_ok() {
                let mut idx = 0u32;
                loop {
                    let mut name_buf = [0u16; 260];
                    let mut name_len = name_buf.len() as u32;
                    if RegEnumKeyExW(
                        hkey,
                        idx,
                        PWSTR(name_buf.as_mut_ptr()),
                        &mut name_len,
                        None,
                        PWSTR::null(),
                        None,
                        None,
                    )
                    .is_err()
                    {
                        break;
                    }
                    idx += 1;

                    let sub_name = from_wide_slice(&name_buf[..name_len as usize]);
                    let child_w = to_wide_null(&sub_name);
                    let mut child_key = HKEY::default();
                    if RegOpenKeyExW(hkey, PCWSTR(child_w.as_ptr()), 0, KEY_READ, &mut child_key)
                        .is_ok()
                    {
                        let sys_comp = read_reg_dword(child_key, "SystemComponent").unwrap_or(0);
                        let release_type = read_reg_string(child_key, Some("ReleaseType")).unwrap_or_default();
                        if sys_comp != 1 && !release_type.to_lowercase().contains("update") {
                            if let Some(display_name) = read_reg_string(child_key, Some("DisplayName")) {
                                // Try DisplayIcon first if it points directly to the app's .exe
                                let mut resolved_exe: Option<String> = None;
                                if let Some(icon_raw) = read_reg_string(child_key, Some("DisplayIcon")) {
                                    if let Some(exe_candidate) = clean_exe_reference(&icon_raw) {
                                        let lower = exe_candidate.to_lowercase();
                                        if !lower.contains("\\windows\\installer\\")
                                            && !lower.contains("unins")
                                            && !lower.ends_with("msiexec.exe")
                                            && Path::new(&exe_candidate).exists()
                                        {
                                            resolved_exe = Some(exe_candidate);
                                        }
                                    }
                                }

                                // Fallback: check InstallLocation for the primary .exe
                                if resolved_exe.is_none() {
                                    if let Some(install_loc) = read_reg_string(child_key, Some("InstallLocation")) {
                                        let dir = PathBuf::from(install_loc.trim().trim_matches('"'));
                                        if dir.is_dir() {
                                            resolved_exe = find_primary_exe_in_dir(&dir);
                                        }
                                    }
                                }

                                if let Some(exe_path) = resolved_exe {
                                    found.push((display_name, exe_path));
                                }
                            }
                        }
                        let _ = RegCloseKey(child_key);
                    }
                }
                let _ = RegCloseKey(hkey);
            }
        }
    }

    found
}

fn find_primary_exe_in_dir(dir: &Path) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(u64, String)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension() else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("exe") {
            continue;
        }
        let fname = path
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if fname.contains("unins")
            || fname.contains("crash")
            || fname.contains("update")
            || fname.contains("helper")
            || fname.contains("redist")
            || fname.contains("vcredist")
        {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if best.as_ref().map_or(true, |(best_sz, _)| size > *best_sz) {
            best = Some((size, path.to_string_lossy().to_string()));
        }
    }
    best.map(|(_, p)| p)
}

/// Extracts the associated Windows icon for an `.exe` file and encodes it as a base64 PNG data URL.
pub fn extract_icon_base64(exe_path: &str) -> Option<String> {
    if exe_path.is_empty() {
        return None;
    }

    unsafe {
        let wide_path = to_wide_null(exe_path);
        let mut shfi = SHFILEINFOW::default();
        let res = SHGetFileInfoW(
            PCWSTR(wide_path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.0.is_null() {
            return None;
        }

        let hicon = shfi.hIcon;
        let mut icon_info = ICONINFO::default();
        if GetIconInfo(hicon, &mut icon_info).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let mut bmp = BITMAP::default();
        let got_obj = if !icon_info.hbmColor.0.is_null() {
            GetObjectW(
                HGDIOBJ(icon_info.hbmColor.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut BITMAP as *mut _),
            )
        } else {
            0
        };

        let png_b64 = if got_obj > 0 && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
            let width = bmp.bmWidth as u32;
            let height = bmp.bmHeight as u32;
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bmp.bmWidth,
                    biHeight: -bmp.bmHeight, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bgra = vec![0u8; (width * height * 4) as usize];
            let hdc = GetDC(HWND::default());
            let lines = GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                height,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(HWND::default(), hdc);

            if lines > 0 {
                let has_alpha = bgra.chunks_exact(4).any(|p| p[3] != 0);
                let mut rgba = Vec::with_capacity(bgra.len());
                for chunk in bgra.chunks_exact(4) {
                    rgba.push(chunk[2]); // R
                    rgba.push(chunk[1]); // G
                    rgba.push(chunk[0]); // B
                    rgba.push(if has_alpha { chunk[3] } else { 255 }); // A
                }

                let mut png_bytes = Vec::new();
                {
                    let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
                    encoder.set_color(png::ColorType::Rgba);
                    encoder.set_depth(png::BitDepth::Eight);
                    if let Ok(mut writer) = encoder.write_header() {
                        let _ = writer.write_image_data(&rgba);
                    }
                }
                if !png_bytes.is_empty() {
                    Some(format!("data:image/png;base64,{}", BASE64.encode(&png_bytes)))
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        if !icon_info.hbmColor.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
        }
        if !icon_info.hbmMask.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
        }
        let _ = DestroyIcon(hicon);

        png_b64
    }
}

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APP_VALUE_NAME: &str = "KeySwitch";
const SCHTASKS_NAME: &str = "KeySwitchAutoStart";

/// Checks whether KeySwitch is registered in Windows Startup (Task Scheduler XML file or HKCU Run key)
/// without spawning any external child processes (`schtasks.exe`) on startup.
pub fn is_autostart_enabled() -> bool {
    if let Ok(windir) = std::env::var("SystemRoot") {
        let task_file = PathBuf::from(windir)
            .join("System32")
            .join("Tasks")
            .join(SCHTASKS_NAME);
        if task_file.exists() {
            return true;
        }
    }

    unsafe {
        let subkey = to_wide_null(RUN_KEY_PATH);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let val_name = to_wide_null(APP_VALUE_NAME);
        let exists = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            None,
            None,
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

/// Enables or disables automatic elevated startup with Windows via Task Scheduler (`/RL HIGHEST`).
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    set_autostart_for_exe(enabled, &exe)
}

pub fn set_autostart_for_exe(enabled: bool, exe: &Path) -> Result<(), String> {
    // Always clean up legacy non-elevated Run registry value so Windows doesn't block requireAdministrator
    unsafe {
        let subkey = to_wide_null(RUN_KEY_PATH);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .is_ok()
        {
            let val_name = to_wide_null(APP_VALUE_NAME);
            let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
    }

    if enabled {
        let tr = format!("\"{}\" --autostart", exe.to_string_lossy());
        let output = Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                SCHTASKS_NAME,
                "/TR",
                &tr,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to invoke schtasks: {}", e))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Failed to register startup task: {}", stderr.trim()));
        }
        Ok(())
    } else {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/TN", SCHTASKS_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        Ok(())
    }
}

const UNINSTALL_PARENT_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const UNINSTALL_KEY_NAME: &str = "KeySwitch";

unsafe fn reg_set_sz(hkey: HKEY, name: &str, value: &str) {
    let name_w = to_wide_null(name);
    let val_w = to_wide_null(value);
    let bytes = std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2);
    let _ = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_SZ, Some(bytes));
}

unsafe fn reg_set_dword(hkey: HKEY, name: &str, value: u32) {
    let name_w = to_wide_null(name);
    let bytes = value.to_le_bytes();
    let _ = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_DWORD, Some(&bytes));
}

/// Ensures Windows "Installed Apps" (`HKCU\...\Uninstall`) contains ONLY ONE single `KeySwitch` entry,
/// removing any duplicate version-suffixed keys and updating `DisplayVersion` & paths in-place!
pub fn sync_single_windows_uninstall_entry(active_exe: &Path, version: &str) {
    unsafe {
        // 1. Clean up any duplicate KeySwitch* subkeys under HKCU Uninstall (keeping only exact "KeySwitch")
        let parent_w = to_wide_null(UNINSTALL_PARENT_KEY);
        let mut parent_hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(parent_w.as_ptr()),
            0,
            KEY_READ | KEY_WRITE,
            &mut parent_hkey,
        )
        .is_ok()
        {
            let mut stale_subkeys = Vec::new();
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                if RegEnumKeyExW(
                    parent_hkey,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                )
                .is_err()
                {
                    break;
                }
                idx += 1;
                let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                if sub_name != UNINSTALL_KEY_NAME
                    && sub_name.to_ascii_lowercase().starts_with("keyswitch")
                {
                    stale_subkeys.push(sub_name);
                }
            }
            for stale in stale_subkeys {
                let stale_w = to_wide_null(&stale);
                let _ = RegDeleteKeyW(parent_hkey, PCWSTR(stale_w.as_ptr()));
            }
            let _ = RegCloseKey(parent_hkey);
        }

        // 2. Write/overwrite the single canonical `HKCU\...\Uninstall\KeySwitch` entry in-place
        let full_subkey = format!("{}\\{}", UNINSTALL_PARENT_KEY, UNINSTALL_KEY_NAME);
        let full_w = to_wide_null(&full_subkey);
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(full_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPEN_CREATE_OPTIONS(0),
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
        {
            let exe_str = active_exe.to_string_lossy().to_string();
            let install_dir = active_exe
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let uninstall_cmd = format!("\"{}\" --uninstall", exe_str);
            let icon_ref = format!("{},0", exe_str);

            reg_set_sz(hkey, "DisplayName", MAIN_WINDOW_TITLE);
            reg_set_sz(hkey, "DisplayVersion", version);
            reg_set_sz(hkey, "Publisher", "Hamoud Al-Jowlahi");
            reg_set_sz(hkey, "DisplayIcon", &icon_ref);
            reg_set_sz(hkey, "InstallLocation", &install_dir);
            reg_set_sz(hkey, "UninstallString", &uninstall_cmd);
            reg_set_sz(hkey, "QuietUninstallString", &uninstall_cmd);
            reg_set_sz(
                hkey,
                "URLInfoAbout",
                "https://github.com/HamoudAl-Jowlahi/KeySwitch",
            );
            reg_set_dword(hkey, "NoModify", 1);
            reg_set_dword(hkey, "NoRepair", 1);
            if let Ok(meta) = std::fs::metadata(active_exe) {
                reg_set_dword(hkey, "EstimatedSize", (meta.len() / 1024) as u32);
            }

            let _ = RegCloseKey(hkey);
        }
    }
}

/// Finds any OTHER running KeySwitch processes (`pid != my_pid`) via active/hidden window titles
/// and `%APPDATA%\KeySwitch\installation.json`, returning `Vec<(pid, Option<exe_path>)>`.
pub fn find_other_running_keyswitch_processes() -> Vec<(u32, Option<String>)> {
    let my_pid = std::process::id();
    let mut found: Vec<(u32, Option<String>)> = Vec::new();

    unsafe {
        for title in [
            MAIN_WINDOW_TITLE,
            LEGACY_MAIN_WINDOW_TITLE,
            ALERT_OVERLAY_TITLE,
        ] {
            let title_w = to_wide_null(title);
            if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
                if !hwnd.0.is_null() {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    if pid != 0 && pid != my_pid && !found.iter().any(|(p, _)| *p == pid) {
                        found.push((pid, get_process_exe_path(pid)));
                    }
                }
            }
        }
    }

    let rec = crate::config::load_installation_record();
    if rec.pid != 0 && rec.pid != my_pid && !found.iter().any(|(p, _)| *p == rec.pid) {
        if let Some(path) = get_process_exe_path(rec.pid) {
            let lower = path.to_ascii_lowercase();
            if lower.contains("keyswitch")
                || is_verified_keyswitch_exe(Path::new(&path))
            {
                found.push((rec.pid, Some(path)));
            }
        }
    }

    found
}

/// Cleanly closes and terminates older running KeySwitch instances via pure Win32 APIs (zero `taskkill.exe` spawns)
/// and waits for their handles to exit so hooks, tray icon, mutex, and executable locks are released.
pub fn stop_other_keyswitch_processes(procs: &[(u32, Option<String>)]) {
    let my_pid = std::process::id();
    unsafe {
        for title in [
            MAIN_WINDOW_TITLE,
            LEGACY_MAIN_WINDOW_TITLE,
            ALERT_OVERLAY_TITLE,
        ] {
            let title_w = to_wide_null(title);
            if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title_w.as_ptr())) {
                if !hwnd.0.is_null() {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    if pid != 0 && pid != my_pid {
                        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }

        let access = PROCESS_ACCESS_RIGHTS(PROCESS_TERMINATE.0 | 0x0010_0000);
        for &(pid, _) in procs {
            if pid == 0 || pid == my_pid {
                continue;
            }
            if let Ok(h) = OpenProcess(access, false, pid) {
                let _ = TerminateProcess(h, 0);
                let _ = WaitForSingleObject(h, 2500);
                let _ = CloseHandle(h);
            } else if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(h, 0);
                let _ = CloseHandle(h);
                std::thread::sleep(std::time::Duration::from_millis(350));
            }
        }
    }
}

pub fn is_single_instance_mutex_held() -> bool {
    unsafe {
        let mutex_w = to_wide_null(SINGLE_INSTANCE_MUTEX_NAME);
        match OpenMutexW(SYNCHRONIZE_RIGHT, false, PCWSTR(mutex_w.as_ptr())) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => GetLastError() == ERROR_ACCESS_DENIED,
        }
    }
}

/// Returns the single canonical per-user installation path (`%LOCALAPPDATA%\Programs\KeySwitch\KeySwitch.exe`),
/// matching modern Windows single-instance desktop apps like VS Code.
pub fn canonical_install_exe_path() -> Option<PathBuf> {
    let local_app = std::env::var_os("LOCALAPPDATA").or_else(|| dirs::data_local_dir().map(|p| p.into_os_string()))?;
    Some(
        PathBuf::from(local_app)
            .join("Programs")
            .join("KeySwitch")
            .join("KeySwitch.exe"),
    )
}

pub fn start_menu_shortcut_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("KeySwitch.lnk"),
    )
}

pub fn desktop_dir_path() -> Option<PathBuf> {
    dirs::desktop_dir().or_else(|| std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join("Desktop")))
}

pub fn same_file_path(a: &Path, b: &Path) -> bool {
    let na = a
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let nb = b
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    na == nb
}

/// Detects whether `exe_path` resides directly inside the KeySwitch Rust/Tauri developer repository
/// (`Cargo.toml` + `tauri.conf.json` present) so dev builds in `e:\Projects\keySwitch\` are never deleted.
pub fn is_dev_project_build_path(exe_path: &Path) -> bool {
    let Some(dir) = exe_path.parent() else {
        return false;
    };
    dir.join("Cargo.toml").is_file() && dir.join("tauri.conf.json").is_file()
}

pub enum StartupInstanceDecision {
    /// Same (or newer) version is already running; its window was restored to the foreground -> exit cleanly.
    ExitActivatedExisting,
    /// Installed/upgraded into canonical `%LOCALAPPDATA%\Programs\KeySwitch\KeySwitch.exe` and spawned it -> exit installer copy.
    ExitRelocatedToCanonical,
    /// Proceed as the single active KeySwitch instance on the system (carries any stopped old `.exe` paths for cleanup).
    ContinueAsPrimary { stopped_old_paths: Vec<PathBuf> },
}

/// Coordinates single-instance activation vs. version upgrade & canonical installation:
/// - Opening the **same version** while KeySwitch is already running restores the existing window instead of killing it.
/// - Opening an **updated/newer version** automatically stops the old running version, replaces the canonical
///   system executable (`%LOCALAPPDATA%\Programs\KeySwitch\KeySwitch.exe`), and schedules removal of old `.exe` copies
///   so ONLY the new version remains on the system!
pub fn reconcile_version_and_single_instance(
    just_updated_ver: Option<&str>,
    just_installed_from: Option<&str>,
    no_relocate: bool,
) -> StartupInstanceDecision {
    let cur_exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => {
            return StartupInstanceDecision::ContinueAsPrimary {
                stopped_old_paths: Vec::new(),
            }
        }
    };

    let install_rec = crate::config::load_installation_record();
    let running_procs = find_other_running_keyswitch_processes();
    let mutex_held = is_single_instance_mutex_held();
    let mut stopped_old_paths: Vec<PathBuf> = Vec::new();

    if mutex_held || !running_procs.is_empty() {
        // Determine the version of the currently running KeySwitch process
        let running_ver = running_procs
            .iter()
            .find_map(|(_, p)| p.as_deref())
            .and_then(|exe_s| get_exe_version_field(exe_s, "ProductVersion"))
            .or_else(|| {
                if !install_rec.version.is_empty() {
                    Some(install_rec.version.clone())
                } else {
                    None
                }
            });

        let is_explicit_handoff = just_updated_ver.is_some() || just_installed_from.is_some();
        let this_is_newer = match running_ver.as_deref() {
            Some(rv) if !rv.is_empty() => {
                crate::updater::is_newer_version(rv, crate::updater::APP_VERSION)
            }
            _ => true,
        };

        if !is_explicit_handoff && !this_is_newer {
            // Same (or newer) version is already running -> wake its window and exit!
            activate_existing_keyswitch_instance();
            return StartupInstanceDecision::ExitActivatedExisting;
        }

        // Newer version launched! Stop the older running process cleanly before upgrading on disk.
        for (_, p_opt) in &running_procs {
            if let Some(p_str) = p_opt {
                stopped_old_paths.push(PathBuf::from(p_str));
            }
        }
        stop_other_keyswitch_processes(&running_procs);
    }

    // Relocate standalone user downloads/desktop copies into the single canonical system location
    // `%LOCALAPPDATA%\Programs\KeySwitch\KeySwitch.exe` so multiple `.exe` versions never accumulate!
    if let Some(canonical_exe) = canonical_install_exe_path() {
        let is_dev_build = is_dev_project_build_path(&cur_exe);
        let already_canonical = same_file_path(&cur_exe, &canonical_exe);

        if !is_dev_build && !already_canonical && !no_relocate {
            // Guard against accidentally overwriting a newer installed canonical version with an older file
            let canonical_is_strictly_newer = canonical_exe.is_file()
                && get_exe_version_field(&canonical_exe.to_string_lossy(), "ProductVersion")
                    .map_or(false, |cv| {
                        crate::updater::is_newer_version(crate::updater::APP_VERSION, &cv)
                    });

            if canonical_is_strictly_newer {
                let _ = Command::new(&canonical_exe)
                    .arg("--no-relocate")
                    .arg("--just-installed-from")
                    .arg(&cur_exe)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                return StartupInstanceDecision::ExitRelocatedToCanonical;
            }

            if let Some(parent) = canonical_exe.parent() {
                let _ = std::fs::create_dir_all(parent);
            }

            let mut copied_ok = false;
            for _ in 0..12 {
                if std::fs::copy(&cur_exe, &canonical_exe).is_ok() {
                    copied_ok = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }

            if copied_ok {
                // If user launched directly from Desktop\KeySwitch.exe, leave a clean Desktop\KeySwitch.lnk shortcut
                if let Some(desk) = desktop_dir_path() {
                    if cur_exe.parent().map_or(false, |p| same_file_path(p, &desk)) {
                        let _ = create_shortcut(
                            &desk.join("KeySwitch.lnk"),
                            &canonical_exe,
                            MAIN_WINDOW_TITLE,
                        );
                    }
                }

                let _ = Command::new(&canonical_exe)
                    .arg("--no-relocate")
                    .arg("--just-installed-from")
                    .arg(&cur_exe)
                    .arg("--just-updated")
                    .arg(crate::updater::APP_VERSION)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                return StartupInstanceDecision::ExitRelocatedToCanonical;
            }
        }
    }

    StartupInstanceDecision::ContinueAsPrimary { stopped_old_paths }
}

/// Runs in the background right after primary startup to:
/// 1. Sync `%LOCALAPPDATA%\Programs\KeySwitch\KeySwitch.exe` (even when launched from the dev repo),
/// 2. Remove ALL outdated/duplicate `KeySwitch*.exe` files (`KeySwitch.old_ver.exe`, downloaded installer source,
///    old shortcut targets, old `Desktop\KeySwitch.exe` — replacing old Desktop `.exe` with a clean `.lnk` shortcut),
/// 3. Point Start Menu shortcut, Windows Startup task (if enabled), and the single Windows `Uninstall\KeySwitch`
///    registry entry exclusively to the active new version.
pub fn spawn_post_startup_cleanup_and_system_sync(
    just_installed_from: Option<String>,
    stopped_old_paths: Vec<PathBuf>,
) {
    std::thread::spawn(move || {
        let Ok(cur_exe) = std::env::current_exe() else {
            return;
        };

        let mut prev_rec = crate::config::load_installation_record();
        let canonical_opt = canonical_install_exe_path();
        let is_dev = is_dev_project_build_path(&cur_exe);

        // If running from dev repo (`E:\Projects\keySwitch\KeySwitch.exe`), keep canonical copy updated too
        let mut system_target_exe = cur_exe.clone();
        if let Some(ref canonical_exe) = canonical_opt {
            if is_dev && !same_file_path(&cur_exe, canonical_exe) {
                if let Some(parent) = canonical_exe.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if std::fs::copy(&cur_exe, canonical_exe).is_ok() {
                    system_target_exe = canonical_exe.clone();
                }
            } else if same_file_path(&cur_exe, canonical_exe) {
                system_target_exe = canonical_exe.clone();
            }
        }

        // Gather all candidate old `.exe` files from previous installs, shortcuts, Desktop, and installer source
        let mut stale_candidates: Vec<PathBuf> = Vec::new();
        if let Some(src) = just_installed_from {
            stale_candidates.push(PathBuf::from(src));
        }
        stale_candidates.extend(stopped_old_paths);
        if !prev_rec.exe_path.is_empty() {
            stale_candidates.push(PathBuf::from(&prev_rec.exe_path));
        }
        for kp in &prev_rec.known_paths {
            if !kp.is_empty() {
                stale_candidates.push(PathBuf::from(kp));
            }
        }
        if let Some(sm_lnk) = start_menu_shortcut_path() {
            if sm_lnk.is_file() {
                if let Some(old_target) = resolve_shortcut(&sm_lnk) {
                    stale_candidates.push(PathBuf::from(old_target));
                }
            }
        }
        if let Some(desk) = desktop_dir_path() {
            let desk_exe = desk.join("KeySwitch.exe");
            if desk_exe.is_file() {
                stale_candidates.push(desk_exe);
            }
            let desk_lnk = desk.join("KeySwitch.lnk");
            if desk_lnk.is_file() {
                if let Some(old_target) = resolve_shortcut(&desk_lnk) {
                    stale_candidates.push(PathBuf::from(old_target));
                }
            }
        }

        // Retry loop (up to ~4s) to delete leftover `.old_ver.exe` / `.update.tmp` and verified old `KeySwitch*.exe` copies
        let desktop_opt = desktop_dir_path();
        let mut had_desktop_icon = desktop_opt
            .as_ref()
            .map_or(false, |d| d.join("KeySwitch.lnk").is_file());

        for _attempt in 0..12 {
            // 1. Leftover self-updater temp files next to cur_exe & system_target_exe
            for base_exe in [&cur_exe, &system_target_exe] {
                if let Some(parent) = base_exe.parent() {
                    for tmp_name in ["KeySwitch.old_ver.exe", "KeySwitch.update.tmp"] {
                        let p = parent.join(tmp_name);
                        if p.exists() {
                            let _ = std::fs::remove_file(&p);
                        }
                    }
                }
            }

            // 2. Stale old `KeySwitch*.exe` copies outside canonical & dev repo
            let mut any_remaining = false;
            for cand in &stale_candidates {
                if !cand.exists() {
                    continue;
                }
                if same_file_path(cand, &cur_exe)
                    || same_file_path(cand, &system_target_exe)
                    || is_dev_project_build_path(cand)
                {
                    continue;
                }
                if !is_verified_keyswitch_exe(cand) {
                    continue;
                }
                if let Some(ref desk) = desktop_opt {
                    if cand.parent().map_or(false, |p| same_file_path(p, desk)) {
                        had_desktop_icon = true;
                    }
                }
                if std::fs::remove_file(cand).is_err() {
                    any_remaining = true;
                }
            }

            if !any_remaining {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(350));
        }

        // Update Start Menu shortcut (& Desktop shortcut if user had a Desktop copy/shortcut) to the single new binary
        if let Some(sm_lnk) = start_menu_shortcut_path() {
            let _ = create_shortcut(&sm_lnk, &system_target_exe, MAIN_WINDOW_TITLE);
        }
        if had_desktop_icon {
            if let Some(desk) = desktop_opt {
                let _ = create_shortcut(
                    &desk.join("KeySwitch.lnk"),
                    &system_target_exe,
                    MAIN_WINDOW_TITLE,
                );
            }
        }

        // If Windows Startup is enabled, ensure the Scheduled Task points to the latest canonical executable
        if is_autostart_enabled() && !same_file_path(&PathBuf::from(&prev_rec.exe_path), &system_target_exe) {
            let _ = set_autostart_for_exe(true, &system_target_exe);
        }

        // Update single Windows "Installed Apps" Uninstall entry in-place (never duplicate entries!)
        sync_single_windows_uninstall_entry(&system_target_exe, crate::updater::APP_VERSION);

        // Persist updated InstallationRecord
        let cur_str = cur_exe.to_string_lossy().to_string();
        let sys_str = system_target_exe.to_string_lossy().to_string();
        let mut known = Vec::new();
        known.push(sys_str.clone());
        if !same_file_path(&cur_exe, &system_target_exe) {
            known.push(cur_str);
        }
        prev_rec.version = crate::updater::APP_VERSION.to_string();
        prev_rec.exe_path = sys_str;
        prev_rec.pid = std::process::id();
        prev_rec.known_paths = known;
        crate::config::save_installation_record(&prev_rec);
    });
}

/// Performs a complete uninstallation when invoked via Windows "Installed Apps" (`KeySwitch.exe --uninstall`).
pub fn perform_full_uninstall() {
    let running = find_other_running_keyswitch_processes();
    stop_other_keyswitch_processes(&running);

    let _ = set_autostart(false);

    if let Some(sm_lnk) = start_menu_shortcut_path() {
        let _ = std::fs::remove_file(sm_lnk);
    }
    if let Some(desk) = desktop_dir_path() {
        let _ = std::fs::remove_file(desk.join("KeySwitch.lnk"));
    }

    unsafe {
        let parent_w = to_wide_null(UNINSTALL_PARENT_KEY);
        let mut parent_hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(parent_w.as_ptr()),
            0,
            KEY_WRITE,
            &mut parent_hkey,
        )
        .is_ok()
        {
            let key_w = to_wide_null(UNINSTALL_KEY_NAME);
            let _ = RegDeleteKeyW(parent_hkey, PCWSTR(key_w.as_ptr()));
            let _ = RegCloseKey(parent_hkey);
        }
    }

    if let Ok(cur_exe) = std::env::current_exe() {
        if !is_dev_project_build_path(&cur_exe) {
            let script_path = std::env::temp_dir().join("keyswitch_uninstall_cleanup.cmd");
            let dir_str = cur_exe
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let script = format!(
                "@echo off\r\ntimeout /t 1 /nobreak >nul\r\ndel /F /Q \"{}\" >nul 2>&1\r\nrmdir \"{}\" >nul 2>&1\r\ndel \"%~f0\"\r\n",
                cur_exe.to_string_lossy(),
                dir_str
            );
            if std::fs::write(&script_path, script).is_ok() {
                let _ = Command::new("cmd")
                    .args(["/C", &script_path.to_string_lossy()])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_installed_keyboard_layouts_no_duplicates() {
        let layouts = get_installed_keyboard_layouts();
        assert!(!layouts.is_empty(), "Expected at least one Windows keyboard layout");
        let mut codes = HashSet::new();
        for l in &layouts {
            assert!(l.hkl.starts_with("0x"));
            assert!(parse_hkl_hex(&l.hkl).is_some());
            assert!(
                codes.insert(l.short_code.clone()),
                "Duplicate language short_code returned: {}",
                l.short_code
            );
        }
    }

    #[test]
    fn test_parse_hkl_hex() {
        assert_eq!(parse_hkl_hex("0x04090409"), Some(0x04090409));
        assert_eq!(parse_hkl_hex("0x04010401"), Some(0x04010401));
        assert_eq!(parse_hkl_hex("invalid"), None);
    }

    #[test]
    fn test_quote_windows_arg() {
        assert_eq!(quote_windows_arg("--minimized"), "--minimized");
        assert_eq!(
            quote_windows_arg("C:\\Users\\Hamoud KJ\\KeySwitch.exe"),
            "\"C:\\Users\\Hamoud KJ\\KeySwitch.exe\""
        );
        assert_eq!(quote_windows_arg(""), "\"\"");
    }

    #[test]
    fn test_win32_named_mutex_and_wakeup_event() {
        unsafe {
            let m_name = to_wide_null(&format!(
                "Local\\KeySwitch_TestMutex_{}",
                std::process::id()
            ));
            let e_name = to_wide_null(&format!(
                "Local\\KeySwitch_TestEvent_{}",
                std::process::id()
            ));

            // 1. First instance acquires mutex cleanly
            let h1 = CreateMutexW(None, false, PCWSTR(m_name.as_ptr())).expect("CreateMutexW #1");
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);

            let ev = CreateEventW(None, false, false, PCWSTR(e_name.as_ptr()))
                .expect("CreateEventW");

            // 2. Second instance sees ERROR_ALREADY_EXISTS and signals the wakeup event instead of killing #1
            let h2 = CreateMutexW(None, false, PCWSTR(m_name.as_ptr())).expect("CreateMutexW #2");
            assert_eq!(GetLastError(), ERROR_ALREADY_EXISTS);
            let _ = CloseHandle(h2);

            let ev2 = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(e_name.as_ptr()))
                .expect("OpenEventW");
            SetEvent(ev2).expect("SetEvent");
            let _ = CloseHandle(ev2);

            // 3. First instance immediately receives the latched wakeup signal
            let wait_res = WaitForSingleObject(ev, 200);
            assert_eq!(wait_res, WAIT_OBJECT_0);

            let _ = CloseHandle(ev);
            let _ = CloseHandle(h1);
        }
    }

    #[test]
    fn test_canonical_upgrade_path_helpers() {
        assert!(same_file_path(
            Path::new("C:\\Users\\Test\\Programs\\KeySwitch\\KeySwitch.exe"),
            Path::new("c:/users/test/programs/keyswitch/keyswitch.exe")
        ));
        assert!(is_dev_project_build_path(Path::new(
            "E:\\Projects\\keySwitch\\KeySwitch.exe"
        )));
        assert!(!is_dev_project_build_path(Path::new(
            "C:\\Users\\Test\\Downloads\\KeySwitch (1).exe"
        )));
        assert!(canonical_install_exe_path().is_some());
    }
}
