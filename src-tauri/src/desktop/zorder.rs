use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering},
        Arc, LazyLock,
    },
};

use parking_lot::Mutex;
use tauri::Manager;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion, SetWindowRgn, RGN_ERROR,
        RGN_OR,
    },
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GetWindowLongPtrW,
            GetWindowRect, IsWindowVisible, SetForegroundWindow, SetWindowPos, GWL_EXSTYLE,
            HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WINDOWPOS, WM_MOUSEACTIVATE, WM_NCDESTROY,
            WM_SHOWWINDOW, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WS_EX_TOPMOST,
        },
    },
};

use super::styles;
pub use crate::config::schema::Layer;

const SUBCLASS_ID: usize = 0xD61A55;
static SHOW_DESKTOP: AtomicBool = AtomicBool::new(false);
static REGISTRY: LazyLock<Mutex<HashMap<isize, Arc<HwndState>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct HwndState {
    id: String,
    label: String,
    layer: AtomicU8,
    activatable: AtomicBool,
    click_through: AtomicBool,
    idle_hidden: AtomicBool,
    minimized: AtomicBool,
    scene: AtomicBool,
    /// Counts every switch between dock and scene. The view quotes it when
    /// it has drawn the new look, so a late answer cannot undo a newer one.
    look: AtomicU32,
    /// Nothing of the window shows until the view has drawn the new look.
    veiled: AtomicBool,
    overlay_active: AtomicBool,
    fullscreen_hidden: AtomicBool,
}

impl HwndState {
    fn new(id: String, label: String, layer: Layer) -> Self {
        Self {
            id,
            label,
            layer: AtomicU8::new(layer as u8),
            activatable: AtomicBool::new(false),
            click_through: AtomicBool::new(false),
            idle_hidden: AtomicBool::new(false),
            minimized: AtomicBool::new(false),
            scene: AtomicBool::new(false),
            look: AtomicU32::new(0),
            veiled: AtomicBool::new(false),
            overlay_active: AtomicBool::new(false),
            fullscreen_hidden: AtomicBool::new(false),
        }
    }

    fn layer(&self) -> Layer {
        Layer::from_u8(self.layer.load(Ordering::Acquire))
    }

    /// A scene is part of the wallpaper: app windows lie on top of it,
    /// whatever layer the dock itself is kept on.
    fn placed_layer(&self) -> Layer {
        if self.scene.load(Ordering::Acquire) {
            Layer::Desktop
        } else {
            self.layer()
        }
    }
}

/// # Safety
///
/// `hwnd` skal være et gyldigt Win32-vindueshandle oprettet på UI-tråden og ikke allerede subclasset med `SUBCLASS_ID`.
pub unsafe fn attach(
    hwnd: HWND,
    layer: Layer,
    id: String,
    label: String,
) -> windows::core::Result<()> {
    let state = Arc::new(HwndState::new(id, label, layer));
    let callback_state = Arc::into_raw(state.clone());
    if let Err(error) = SetWindowSubclass(
        hwnd,
        Some(widget_proc),
        SUBCLASS_ID,
        callback_state as usize,
    )
    .ok()
    {
        drop(Arc::from_raw(callback_state));
        return Err(error);
    }
    REGISTRY.lock().insert(hwnd.0 as isize, state);
    super::capture_protection::register_widget(hwnd);
    Ok(())
}

unsafe extern "system" fn widget_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let state = &*(data as *const HwndState);
    match msg {
        WM_WINDOWPOSCHANGING if lp.0 != 0 => {
            let pos = &mut *(lp.0 as *mut WINDOWPOS);
            if state.placed_layer() == Layer::Desktop
                && !SHOW_DESKTOP.load(Ordering::Acquire)
                && !state.overlay_active.load(Ordering::Acquire)
                && !pos.flags.contains(SWP_NOZORDER)
            {
                pos.hwndInsertAfter = HWND_BOTTOM;
            }
        }
        WM_MOUSEACTIVATE if !state.activatable.load(Ordering::Acquire) => {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        WM_SHOWWINDOW => {
            super::backdrop::set_window_visible(hwnd, wp.0 != 0);
        }
        WM_WINDOWPOSCHANGED => {
            let res = DefSubclassProc(hwnd, msg, wp, lp);
            super::backdrop::sync_from_widget(hwnd);
            return res;
        }
        WM_NCDESTROY => {
            super::backdrop::detach(hwnd);
            super::capture_protection::unregister(hwnd);
            let _ = RemoveWindowSubclass(hwnd, Some(widget_proc), id);
            REGISTRY.lock().remove(&(hwnd.0 as isize));
            drop(Arc::from_raw(data as *const HwndState));
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

pub fn show_without_activation(hwnd: HWND) -> windows::core::Result<()> {
    let Some(state) = state_for(hwnd) else {
        return Err(windows::core::Error::from_thread());
    };
    place(hwnd, state.layer())
}

pub fn set_layer(hwnd: HWND, layer: Layer) -> windows::core::Result<()> {
    let Some(state) = state_for(hwnd) else {
        return Err(windows::core::Error::from_thread());
    };
    state.layer.store(layer as u8, Ordering::Release);
    place(hwnd, layer)
}

pub fn set_activatable(hwnd: HWND, yes: bool) -> windows::core::Result<()> {
    set_widget_activatable(hwnd, yes, yes)
}

pub fn set_widget_activatable(hwnd: HWND, yes: bool, focus: bool) -> windows::core::Result<()> {
    let Some(state) = state_for(hwnd) else {
        return Err(windows::core::Error::from_thread());
    };
    unsafe {
        styles::set_activatable(hwnd, yes)?;
        state.activatable.store(yes, Ordering::Release);
        if yes && focus && !SetForegroundWindow(hwnd).as_bool() {
            log::warn!("Windows tillod ikke aktivering af {}", state.label);
        }
    }
    Ok(())
}

pub fn set_window_rect(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) -> windows::core::Result<()> {
    if let Some(backdrop_hwnd) = super::backdrop::backdrop_hwnd_for(hwnd) {
        let batched = unsafe {
            (|| -> windows::core::Result<()> {
                let hdwp = BeginDeferWindowPos(2)?;
                let hdwp =
                    DeferWindowPos(hdwp, hwnd, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER)?;
                let hdwp =
                    DeferWindowPos(hdwp, backdrop_hwnd, Some(hwnd), x, y, w, h, SWP_NOACTIVATE)?;
                EndDeferWindowPos(hdwp)
            })()
        };
        if batched.is_ok() {
            return Ok(());
        }
    }
    unsafe { SetWindowPos(hwnd, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER) }
}

pub fn reapply_all() {
    let widgets = registry_snapshot();
    for (hwnd, state) in widgets {
        if let Err(error) = place(hwnd, state.layer()) {
            log::error!("Kunne ikke genanvende z-orden på {}: {error}", state.label);
        }
    }
    if let Some(app) = super::app_handle() {
        if app
            .state::<crate::state::AppState>()
            .edit_mode
            .load(Ordering::Acquire)
        {
            crate::windows::overlay::send_grids_to_bottom(app);
        }
    }
    log::debug!("Windows-skrivebordslaget er genanvendt");
}

pub fn set_show_desktop(show: bool) {
    let previous = SHOW_DESKTOP.swap(show, Ordering::AcqRel);
    if previous == show {
        return;
    }
    reapply_all();
}

pub fn show_desktop() -> bool {
    SHOW_DESKTOP.load(Ordering::Acquire)
}

pub fn set_click_through(hwnd: HWND, yes: bool) -> windows::core::Result<()> {
    let Some(state) = state_for(hwnd) else {
        return Err(windows::core::Error::from_thread());
    };
    state.click_through.store(yes, Ordering::Release);
    unsafe { styles::set_click_through(hwnd, yes) }
}

pub fn set_idle_hidden(hwnd: HWND, hidden: bool) {
    if let Some(state) = state_for(hwnd) {
        state.idle_hidden.store(hidden, Ordering::Release);
    }
}

pub fn is_idle_hidden(hwnd: HWND) -> bool {
    state_for(hwnd)
        .map(|s| s.idle_hidden.load(Ordering::Acquire))
        .unwrap_or(false)
}

/// Moves the window between the dock's own layer and the wallpaper's.
pub fn set_scene(hwnd: HWND, on: bool) {
    let Some(state) = state_for(hwnd) else {
        return;
    };
    if state.scene.swap(on, Ordering::AcqRel) == on {
        return;
    }
    if let Err(error) = place(hwnd, state.layer()) {
        log::error!(
            "Kunne ikke flytte {} mellem dock og tapet: {error}",
            state.label
        );
    }
}

pub fn in_scene(hwnd: HWND) -> bool {
    state_for(hwnd).is_some_and(|s| s.scene.load(Ordering::Acquire))
}

pub fn look(hwnd: HWND) -> u32 {
    state_for(hwnd).map_or(0, |s| s.look.load(Ordering::Acquire))
}

/// A new look is on its way. With `veil`, the window shows nothing until the
/// view has drawn it: no squeezed scene in the dock's box, no dock stretched
/// across the monitor. Returns the number the view must answer with.
pub fn begin_look(hwnd: HWND, veil: bool) -> u32 {
    let Some(state) = state_for(hwnd) else {
        return 0;
    };
    if veil {
        state.veiled.store(true, Ordering::Release);
        set_region(hwnd, true);
    }
    state.look.fetch_add(1, Ordering::AcqRel).wrapping_add(1)
}

/// The dock is drawn (or the view never answered): show the whole window and
/// let its glass fade in with it. False when there was nothing to show.
pub fn show_dock(hwnd: HWND, look: u32, fade_ms: u32) -> bool {
    let Some(state) = state_for(hwnd) else {
        return false;
    };
    if state.look.load(Ordering::Acquire) != look
        || state.scene.load(Ordering::Acquire)
        || !state.veiled.swap(false, Ordering::AcqRel)
    {
        return false;
    }
    set_region(hwnd, false);
    super::backdrop::set_veiled(hwnd, false, fade_ms);
    true
}

/// A widget that stays in place on the wallpaper has its whole window back
/// at once; there is nothing to wait for.
pub fn clear_scene_region(hwnd: HWND) {
    if state_for(hwnd).is_some_and(|s| !s.veiled.load(Ordering::Acquire)) {
        set_region(hwnd, false);
    }
}

fn set_region(hwnd: HWND, hidden: bool) {
    unsafe {
        let region = hidden.then(|| CreateRectRgn(0, 0, 0, 0));
        if region.is_some_and(|r| r.is_invalid()) || SetWindowRgn(hwnd, region, true) == 0 {
            if let Some(r) = region.filter(|r| !r.is_invalid()) {
                let _ = DeleteObject(r.into());
            }
            log::warn!("Kunne ikke sætte widgettens vinduesområde");
        }
    }
}

/// Windows owns the combined region after success. Empty space between
/// wallpaper modules must still belong to Explorer (icons, marquee, menus).
pub fn scene_regions(hwnd: HWND, look: u32, rects: &[[i32; 4]]) -> windows::core::Result<()> {
    let Some(state) = state_for(hwnd) else {
        return Ok(());
    };
    if state.look.load(Ordering::Acquire) != look || !state.scene.load(Ordering::Acquire) {
        return Ok(());
    }
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        for &[l, t, r, b] in rects {
            let rect = CreateRectRgn(l, t, r, b);
            let ok = !rect.is_invalid()
                && CombineRgn(Some(region), Some(region), Some(rect), RGN_OR) != RGN_ERROR;
            if !rect.is_invalid() {
                let _ = DeleteObject(rect.into());
            }
            if !ok {
                let _ = DeleteObject(region.into());
                return Err(windows::core::Error::from_thread());
            }
        }
        if SetWindowRgn(hwnd, Some(region), true) == 0 {
            let _ = DeleteObject(region.into());
            return Err(windows::core::Error::from_thread());
        }
    }
    state.veiled.store(false, Ordering::Release);
    Ok(())
}

/// A scene window spans its monitor, but only its islands are the widget.
pub fn point_on_widget(hwnd: HWND, x: i32, y: i32) -> bool {
    if !in_scene(hwnd) {
        return true;
    }
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_invalid() {
            return true;
        }
        let mut rect = RECT::default();
        // No region at all: a widget left in place, whole as it stands.
        let hit = GetWindowRgn(hwnd, region) == RGN_ERROR
            || (GetWindowRect(hwnd, &mut rect).is_ok()
                && PtInRegion(region, x - rect.left, y - rect.top).as_bool());
        let _ = DeleteObject(region.into());
        hit
    }
}

// Minimering følger vinduet og forsvinder automatisk ved WM_NCDESTROY.
pub fn set_minimized(hwnd: HWND, minimized: bool) -> windows::core::Result<()> {
    let state = state_for(hwnd).ok_or_else(windows::core::Error::from_thread)?;
    state.minimized.store(minimized, Ordering::Release);
    Ok(())
}

pub fn is_minimized(hwnd: HWND) -> bool {
    state_for(hwnd).is_some_and(|s| s.minimized.load(Ordering::Acquire))
}

pub fn minimized_labels() -> HashSet<String> {
    REGISTRY
        .lock()
        .values()
        .filter(|s| s.minimized.load(Ordering::Acquire))
        .map(|s| s.label.clone())
        .collect()
}

pub fn set_fullscreen_hidden(hwnd: HWND, hidden: bool) {
    if let Some(state) = state_for(hwnd) {
        state.fullscreen_hidden.store(hidden, Ordering::Release);
    }
}

pub fn set_widget_game_overlay(hwnd: HWND, active: bool) -> bool {
    let Some(state) = state_for(hwnd) else {
        return false;
    };
    let previous = state.overlay_active.swap(active, Ordering::AcqRel);
    if previous != active {
        if let Err(error) = place(hwnd, state.layer()) {
            log::error!(
                "Kunne ikke opdatere spil-overlay z-orden på {}: {error}",
                state.label
            );
        }
        super::backdrop::set_game_overlay(hwnd.0 as isize, active);
        return true;
    }
    false
}

pub fn is_widget_game_overlay(hwnd: HWND) -> bool {
    state_for(hwnd)
        .map(|s| s.overlay_active.load(Ordering::Acquire))
        .unwrap_or(false)
}

pub fn game_overlay() -> bool {
    REGISTRY
        .lock()
        .values()
        .any(|state| state.overlay_active.load(Ordering::Acquire))
}

pub fn reassert_game_overlay() {
    let visible = super::app_handle()
        .map(|app| {
            app.state::<crate::state::AppState>()
                .widgets_visible
                .load(Ordering::Acquire)
        })
        .unwrap_or(true);
    if !visible {
        return;
    }
    for (hwnd, state) in registry_snapshot() {
        if !state.overlay_active.load(Ordering::Acquire)
            || state.minimized.load(Ordering::Acquire)
            || state.fullscreen_hidden.load(Ordering::Acquire)
        {
            continue;
        }
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

pub fn widget_labels() -> Vec<(String, String)> {
    registry_snapshot()
        .into_iter()
        .map(|(_, state)| (state.id.clone(), state.label.clone()))
        .collect()
}

pub fn layer_for_label(label: &str) -> Option<Layer> {
    REGISTRY
        .lock()
        .values()
        .find(|state| state.label == label)
        .map(|state| state.layer())
}

pub fn label_for_hwnd(hwnd: isize) -> Option<String> {
    REGISTRY.lock().get(&hwnd).map(|state| state.label.clone())
}

fn state_for(hwnd: HWND) -> Option<Arc<HwndState>> {
    REGISTRY.lock().get(&(hwnd.0 as isize)).cloned()
}

fn registry_snapshot() -> Vec<(HWND, Arc<HwndState>)> {
    REGISTRY
        .lock()
        .iter()
        .map(|(hwnd, state)| (HWND(*hwnd as _), state.clone()))
        .collect()
}

/// Every placement runs on the UI thread and reads the state when it runs.
/// A decision made on another thread could land after a newer one and leave
/// an "always on top" widget at the bottom.
fn place(hwnd: HWND, layer: Layer) -> windows::core::Result<()> {
    if let Some(app) = super::app_handle().filter(|_| !super::is_ui_thread()) {
        let raw = hwnd.0 as isize;
        match app.run_on_main_thread(move || {
            if let Err(error) = place_now(HWND(raw as _), layer) {
                log::error!("Kunne ikke placere widget i z-ordenen: {error}");
            }
        }) {
            Ok(()) => return Ok(()),
            Err(error) => log::warn!("Kunne ikke sende z-orden til UI-tråden: {error}"),
        }
    }
    place_now(hwnd, layer)
}

/// Windows or a stray call can leave a widget below its layer. Asked only
/// when the user switches window: one style read per widget.
pub fn ensure_topmost() {
    for (hwnd, state) in registry_snapshot() {
        let layer = state.placed_layer();
        let want_top = state.overlay_active.load(Ordering::Acquire)
            || layer == Layer::Top
            || (layer == Layer::Desktop && show_desktop());
        if !want_top || !unsafe { IsWindowVisible(hwnd).as_bool() } {
            continue;
        }
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex & WS_EX_TOPMOST.0) != 0 {
            continue;
        }
        log::warn!(
            "{} var faldet ud af altid øverst; lægger den øverst igen",
            state.label
        );
        if let Err(error) = place(hwnd, state.layer()) {
            log::error!("Kunne ikke lægge {} øverst igen: {error}", state.label);
        }
    }
}

fn place_now(hwnd: HWND, layer: Layer) -> windows::core::Result<()> {
    let state = state_for(hwnd);
    let layer = state.as_ref().map_or(layer, |s| s.placed_layer());
    let overlay = state
        .as_ref()
        .map(|s| s.overlay_active.load(Ordering::Acquire))
        .unwrap_or(false);
    let hidden = state.as_ref().is_some_and(|s| {
        s.fullscreen_hidden.load(Ordering::Acquire) || s.minimized.load(Ordering::Acquire)
    });
    let always_on_top =
        overlay || layer == Layer::Top || (layer == Layer::Desktop && show_desktop());
    let insert_after = if overlay {
        Some(HWND_TOPMOST)
    } else {
        match layer {
            Layer::Desktop if show_desktop() => Some(HWND_TOPMOST),
            Layer::Desktop => Some(HWND_BOTTOM),
            Layer::Top => Some(HWND_TOPMOST),
        }
    };
    // A hidden widget (Bruger valgte "Skjul alle") must stay hidden when the
    // desktop layer is reapplied: only re-show it when widgets are meant visible.
    let show = !hidden
        && super::app_handle()
            .map(|app| {
                app.state::<crate::state::AppState>()
                    .widgets_visible
                    .load(Ordering::Acquire)
            })
            .unwrap_or(true);
    unsafe {
        styles::apply_widget_styles(hwnd)?;
        if let Some(ref state) = state {
            styles::set_activatable(hwnd, state.activatable.load(Ordering::Acquire))?;
            styles::set_click_through(hwnd, state.click_through.load(Ordering::Acquire))?;
        }
        if !always_on_top && insert_after == Some(HWND_BOTTOM) {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            if (ex & WS_EX_TOPMOST.0) != 0 {
                SetWindowPos(
                    hwnd,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )?;
            }
        }
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if show {
            flags |= SWP_SHOWWINDOW;
        }
        SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, flags)?;
    }
    super::backdrop::sync_from_widget(hwnd);
    if layer == Layer::Desktop {
        if let Some(app) = super::app_handle() {
            if app
                .state::<crate::state::AppState>()
                .edit_mode
                .load(Ordering::Acquire)
            {
                crate::windows::overlay::send_grids_to_bottom(app);
            }
        }
    }
    Ok(())
}
