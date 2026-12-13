use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        LazyLock,
    },
};

use parking_lot::Mutex;
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE},
};

const REASON_USER_PRIVACY: u8 = 1;
const REASON_LIVE_GLASS_CAPTURE: u8 = 1 << 1;

static INCLUDE_IN_CAPTURE: AtomicBool = AtomicBool::new(false);
static REGISTRY_REVISION: AtomicU64 = AtomicU64::new(0);
static WINDOWS: LazyLock<Mutex<HashMap<isize, CaptureWindowState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureWindowRole {
    Widget,
    Backdrop,
}

impl CaptureWindowRole {
    fn label(self) -> &'static str {
        match self {
            Self::Widget => "widget",
            Self::Backdrop => "backdrop",
        }
    }
}

#[derive(Debug)]
struct CaptureWindowState {
    role: CaptureWindowRole,
    reasons: u8,
    excluded: bool,
}

fn with_reason(reasons: u8, reason: u8, enabled: bool) -> u8 {
    if enabled {
        reasons | reason
    } else {
        reasons & !reason
    }
}

fn excludes_from_capture(reasons: u8) -> bool {
    reasons != 0
}

fn set_display_affinity(hwnd: HWND, excluded: bool) -> windows_core::Result<()> {
    let affinity = if excluded {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    unsafe { SetWindowDisplayAffinity(hwnd, affinity) }
}

fn sync_locked(hwnd: HWND, state: &mut CaptureWindowState) -> windows_core::Result<()> {
    let want_excluded = excludes_from_capture(state.reasons);
    if want_excluded == state.excluded {
        return Ok(());
    }
    set_display_affinity(hwnd, want_excluded)?;
    state.excluded = want_excluded;
    Ok(())
}

fn set_reason_locked(
    hwnd: HWND,
    state: &mut CaptureWindowState,
    reason: u8,
    enabled: bool,
) -> windows_core::Result<()> {
    state.reasons = with_reason(state.reasons, reason, enabled);
    sync_locked(hwnd, state)
}

fn log_sync_error(hwnd: HWND, role: CaptureWindowRole, context: &str, error: &windows_core::Error) {
    log::warn!(
        "Capturebeskyttelse kunne ikke opdateres for {} {} ({}): {error}",
        role.label(),
        hwnd.0 as isize,
        context
    );
}

pub fn include_in_capture() -> bool {
    INCLUDE_IN_CAPTURE.load(Ordering::Acquire)
}

pub fn capture_d2d_allowed() -> bool {
    !include_in_capture()
}

fn register(hwnd: HWND, role: CaptureWindowRole) {
    let mut windows = WINDOWS.lock();
    let mut state = CaptureWindowState {
        role,
        reasons: if include_in_capture() {
            0
        } else {
            REASON_USER_PRIVACY
        },
        excluded: false,
    };
    if let Err(error) = sync_locked(hwnd, &mut state) {
        log_sync_error(hwnd, role, "registrering", &error);
    }
    windows.insert(hwnd.0 as isize, state);
    REGISTRY_REVISION.fetch_add(1, Ordering::AcqRel);
}

pub fn register_widget(hwnd: HWND) {
    register(hwnd, CaptureWindowRole::Widget);
}

pub fn register_backdrop(hwnd: HWND) {
    register(hwnd, CaptureWindowRole::Backdrop);
}

pub fn unregister(hwnd: HWND) {
    if WINDOWS.lock().remove(&(hwnd.0 as isize)).is_some() {
        REGISTRY_REVISION.fetch_add(1, Ordering::AcqRel);
    }
}

pub fn registry_revision() -> u64 {
    REGISTRY_REVISION.load(Ordering::Acquire)
}

pub(super) fn backdrop_shown() {
    // WGC can accept a hidden HWND before DWM has a visual to exclude.
    // Rebind the list on show, without changing global display affinity.
    REGISTRY_REVISION.fetch_add(1, Ordering::AcqRel);
}

pub fn registered_hwnds() -> Vec<HWND> {
    WINDOWS.lock().keys().map(|raw| HWND(*raw as _)).collect()
}

pub fn set_include_in_capture(include: bool) {
    let mut windows = WINDOWS.lock();
    INCLUDE_IN_CAPTURE.store(include, Ordering::Release);
    for (raw, state) in windows.iter_mut() {
        let hwnd = HWND(*raw as _);
        if let Err(error) = set_reason_locked(hwnd, state, REASON_USER_PRIVACY, !include) {
            log_sync_error(hwnd, state.role, "brugerindstilling", &error);
        }
    }
}

pub fn set_live_glass_required(hwnd: HWND, required: bool) -> windows_core::Result<()> {
    let mut windows = WINDOWS.lock();
    let Some(state) = windows.get_mut(&(hwnd.0 as isize)) else {
        log::warn!(
            "Capturebeskyttelse: live-glas-tilstand for ukendt vindue {}",
            hwnd.0 as isize
        );
        return Err(windows_core::Error::new(
            windows_core::HRESULT(0x80070057u32 as i32),
            "vinduet er ikke registreret til capturebeskyttelse",
        ));
    };
    set_reason_locked(hwnd, state, REASON_LIVE_GLASS_CAPTURE, required)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_reasons_are_independent() {
        let mut reasons = 0;
        reasons = with_reason(reasons, REASON_USER_PRIVACY, true);
        reasons = with_reason(reasons, REASON_LIVE_GLASS_CAPTURE, true);
        assert!(excludes_from_capture(reasons));

        reasons = with_reason(reasons, REASON_LIVE_GLASS_CAPTURE, false);
        assert!(excludes_from_capture(reasons));
        assert_ne!(reasons & REASON_USER_PRIVACY, 0);

        reasons = with_reason(reasons, REASON_USER_PRIVACY, false);
        assert!(!excludes_from_capture(reasons));
    }

    #[test]
    fn live_glass_reason_survives_user_inclusion() {
        let mut reasons = 0;
        reasons = with_reason(reasons, REASON_LIVE_GLASS_CAPTURE, true);
        reasons = with_reason(reasons, REASON_USER_PRIVACY, true);
        reasons = with_reason(reasons, REASON_USER_PRIVACY, false);
        assert!(excludes_from_capture(reasons));
        assert_ne!(reasons & REASON_LIVE_GLASS_CAPTURE, 0);
    }
}
