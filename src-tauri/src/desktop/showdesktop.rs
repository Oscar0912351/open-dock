use std::{
    mem::size_of,
    sync::atomic::{AtomicIsize, AtomicU64, Ordering},
    thread,
    time::Duration,
};

use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::{
                GetMonitorInfoW, MonitorFromRect, MonitorFromWindow, MONITORINFO,
                MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL,
            },
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            WindowsAndMessaging::{
                FindWindowExW, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetTopWindow,
                GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic,
                IsWindowVisible, IsZoomed, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
                EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART,
                GUITHREADINFO, GUI_INMOVESIZE, GWL_EXSTYLE, GWL_STYLE, GW_HWNDNEXT,
                WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST,
            },
        },
    },
};

use super::zorder;

static FOREGROUND_GENERATION: AtomicU64 = AtomicU64::new(0);
static HOOK: AtomicIsize = AtomicIsize::new(0);
// A window that is moved, minimised or restored can free or cover a monitor
// without changing the foreground window.
static LAYOUT_HOOK: AtomicIsize = AtomicIsize::new(0);

pub fn install() -> windows::core::Result<()> {
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            flags,
        )
    };
    if hook.0.is_null() {
        return Err(windows::core::Error::from_thread());
    }
    HOOK.store(hook.0 as isize, Ordering::Release);
    let layout = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_MOVESIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            None,
            Some(on_layout),
            0,
            0,
            flags,
        )
    };
    if layout.0.is_null() {
        // The periodic check still finds the change, only later.
        log::warn!(
            "Kunne ikke lytte efter flyttede vinduer: {}",
            windows::core::Error::from_thread()
        );
    } else {
        LAYOUT_HOOK.store(layout.0 as isize, Ordering::Release);
    }
    Ok(())
}

pub fn shutdown() {
    for hook in [&HOOK, &LAYOUT_HOOK] {
        let raw = hook.swap(0, Ordering::AcqRel);
        if raw == 0 {
            continue;
        }
        unsafe {
            if let Err(error) = UnhookWinEvent(HWINEVENTHOOK(raw as _)).ok() {
                log::warn!("Kunne ikke frigive Windows' foreground-hook: {error}");
            }
        }
    }
}

#[derive(Clone, Copy)]
enum DesktopScan {
    WinD,
    Scene { control: Option<HWND> },
}

pub fn desktop_is_front() -> bool {
    blockers(DesktopScan::WinD, true).is_some_and(|found| found.is_empty())
}

/// Bounds of every app window in front of the desktop, so each monitor can be
/// judged on its own. Unlike the Win+D z-order workaround, the scene must
/// count topmost apps and our own Control Center. Widget HWNDs and shell
/// furniture do not count. `None` when the desktop was never reached.
pub fn scene_blockers(control: Option<HWND>) -> Option<Vec<RECT>> {
    blockers(DesktopScan::Scene { control }, false)
}

fn blockers(scan: DesktopScan, first_only: bool) -> Option<Vec<RECT>> {
    let mut hwnd = match unsafe { GetTopWindow(None) } {
        Ok(hwnd) => hwnd,
        Err(error) => {
            log::warn!("Kunne ikke læse Windows' z-orden: {error}");
            return None;
        }
    };

    let mut found = Vec::new();
    while !hwnd.0.is_null() {
        if is_desktop_host(hwnd) {
            return Some(found);
        }
        if is_blocking_app_window(hwnd, scan) {
            found.push(window_bounds(hwnd).unwrap_or_default());
            if first_only {
                return Some(found);
            }
        }
        hwnd = match unsafe { GetWindow(hwnd, GW_HWNDNEXT) } {
            Ok(next) => next,
            Err(_) => break,
        };
    }
    None
}

/// True while the user drags or resizes the foreground window. Asked fresh
/// each time, so a missed end-of-move event cannot leave it stuck.
pub fn move_in_progress() -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok() && info.flags.contains(GUI_INMOVESIZE)
}

pub fn foreground_is_desktop() -> bool {
    is_desktop_host(unsafe { GetForegroundWindow() })
}

pub fn foreground_is_shell_or_own() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return true;
    }
    let mut process_id = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    }
    if process_id == std::process::id() {
        return true;
    }
    is_shell_or_system_window(hwnd)
}

pub fn foreground_monitor_and_rect() -> Option<(isize, Option<RECT>)> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let rect = window_bounds(hwnd);
    Some((monitor.0 as isize, rect))
}

fn window_bounds(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            size_of::<RECT>() as u32,
        )
    }
    .is_ok()
        || unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok();
    if ok {
        Some(rect)
    } else {
        None
    }
}

pub fn foreground_is_borderless_fullscreen() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() || is_desktop_host(hwnd) || is_shell_or_system_window(hwnd) {
        return false;
    }
    let mut process_id = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    }
    if process_id == std::process::id() {
        return false;
    }
    if unsafe { IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() } {
        return false;
    }
    let mut cloaked = 0_u32;
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0
    {
        return false;
    }
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return false;
    }
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
    if unsafe { IsZoomed(hwnd).as_bool() } && (style & WS_CAPTION.0) == WS_CAPTION.0 {
        return false;
    }
    let Some(rect) = window_bounds(hwnd) else {
        return false;
    };
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info).as_bool() } {
        return false;
    }
    let mon = info.rcMonitor;
    let covers_monitor = rect.left <= mon.left + 1
        && rect.top <= mon.top + 1
        && rect.right >= mon.right - 1
        && rect.bottom >= mon.bottom - 1;
    if !covers_monitor {
        return false;
    }
    let work = info.rcWork;
    !(work != mon && rect == work)
}

fn is_shell_or_system_window(hwnd: HWND) -> bool {
    matches!(
        window_class(hwnd).as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "Xaml_WindowedPopupClass"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
            | "ApplicationManager_DesktopShellWindow"
            | "TaskListThumbnailWnd"
            | "Shell_InputSwitchTopLevelWindow"
            | "#32768"
    )
}

pub(crate) fn is_desktop_host(hwnd: HWND) -> bool {
    let class = window_class(hwnd);
    if class != "Progman" && class != "WorkerW" {
        return false;
    }
    unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None).is_ok() }
}

fn is_blocking_app_window(hwnd: HWND, scan: DesktopScan) -> bool {
    if !unsafe { IsWindowVisible(hwnd).as_bool() } || unsafe { IsIconic(hwnd).as_bool() } {
        return false;
    }
    let mut cloaked = 0_u32;
    if unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && cloaked != 0
    {
        return false;
    }
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    let is_control = matches!(scan, DesktopScan::Scene { control: Some(c) } if c == hwnd);
    if ex_style & WS_EX_TOOLWINDOW.0 != 0 && !is_control
        || ex_style & WS_EX_TOPMOST.0 != 0 && matches!(scan, DesktopScan::WinD)
    {
        return false;
    }
    let mut process_id = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));
    }
    if process_id == std::process::id() {
        return is_control;
    }
    let shell = match scan {
        DesktopScan::Scene { .. } => is_shell_or_system_window(hwnd),
        DesktopScan::WinD => matches!(
            window_class(hwnd).as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ),
    };
    if shell {
        return false;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err()
        || rect.right <= rect.left
        || rect.bottom <= rect.top
    {
        return false;
    }
    !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }
        .0
        .is_null()
}

fn window_class(hwnd: HWND) -> String {
    let mut buffer = [0_u16; 256];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..length])
}

unsafe extern "system" fn on_layout(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _object_id: i32,
    _child_id: i32,
    _thread_id: u32,
    _time: u32,
) {
    if matches!(
        event,
        EVENT_SYSTEM_MOVESIZESTART
            | EVENT_SYSTEM_MOVESIZEEND
            | EVENT_SYSTEM_MINIMIZESTART
            | EVENT_SYSTEM_MINIMIZEEND
    ) {
        super::fullscreen::trigger_check();
    }
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object_id: i32,
    _child_id: i32,
    _thread_id: u32,
    _time: u32,
) {
    if !is_desktop_host(hwnd) {
        FOREGROUND_GENERATION.fetch_add(1, Ordering::AcqRel);
        zorder::set_show_desktop(false);
        zorder::ensure_topmost();
        crate::wallpaper::engine::mark_occlusion_dirty();
        super::fullscreen::trigger_check();
        if zorder::game_overlay() {
            let _ = thread::Builder::new()
                .name("opendock-overlay-z".into())
                .spawn(|| {
                    thread::sleep(Duration::from_millis(60));
                    if zorder::game_overlay() {
                        zorder::reassert_game_overlay();
                    }
                });
        }
        return;
    }

    crate::wallpaper::engine::mark_occlusion_dirty();
    super::fullscreen::trigger_check();

    let generation = FOREGROUND_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    match thread::Builder::new()
        .name("opendock-win-d".into())
        .spawn(move || {
            thread::sleep(Duration::from_millis(150));
            // Decided on the UI thread, where the foreground hook counts: a
            // window picked in between must not leave Vis skrivebord stuck on.
            let confirm = move || {
                if generation == FOREGROUND_GENERATION.load(Ordering::Acquire) && desktop_is_front()
                {
                    zorder::set_show_desktop(true);
                    log::debug!(
                        "Vis skrivebord registreret; desktop-widgets er midlertidigt løftet"
                    );
                }
            };
            match super::app_handle() {
                Some(app) => {
                    if let Err(error) = app.run_on_main_thread(confirm) {
                        log::warn!("Kunne ikke bekræfte Vis skrivebord på UI-tråden: {error}");
                    }
                }
                None => confirm(),
            }
        }) {
        Ok(_) => {}
        Err(error) => log::error!("Kunne ikke starte Vis skrivebord-detektion: {error}"),
    }
}
