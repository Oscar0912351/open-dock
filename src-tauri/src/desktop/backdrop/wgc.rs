use std::{
    ffi::c_void,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use windows::{
    core::{Interface, Param, RuntimeType, HSTRING},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            Dxgi::IDXGIDevice,
            Gdi::{MonitorFromRect, HMONITOR, MONITOR_DEFAULTTONULL},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RoGetActivationFactory, RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED,
        },
    },
    UI::WindowId,
};
use windows_collections::IIterable;

use super::{
    capture::{fail_pending_replies, rect_dims, remove_worker_if_same, WorkerControl},
    capture_protection,
    duplication::{
        clear_draw_failure, draw_retry_pending, is_device_reset_hr, note_draw_failure,
        post_luma_to_widget, post_swapchain_to_ui, should_log_draw_error, MonitorGpuPipeline,
    },
};

const POLL_INTERVAL: Duration = Duration::from_millis(8);
const LUMA_MIN_INTERVAL: Duration = Duration::from_millis(180);
const LUMA_EMIT_DELTA: f32 = 0.035;

#[repr(transparent)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IDisplayGraphicsCaptureSession(windows_core::IUnknown);

unsafe impl Interface for IDisplayGraphicsCaptureSession {
    type Vtable = IDisplayGraphicsCaptureSession_Vtbl;
    // Match the GuidAttribute in Windows.Graphics.winmd (IDisplayGraphicsCaptureSession).
    const IID: windows_core::GUID =
        windows_core::GUID::from_values(3146905115, 8586, 22653, [133, 128, 39, 1, 167, 76, 5, 37]);
}

impl RuntimeType for IDisplayGraphicsCaptureSession {
    const SIGNATURE: windows_core::imp::ConstBuffer =
        windows_core::imp::ConstBuffer::for_interface::<Self>();
}

#[repr(C)]
#[allow(non_snake_case)]
pub struct IDisplayGraphicsCaptureSession_Vtbl {
    pub base__: windows_core::IInspectable_Vtbl,
    // WinRT-metoderne er lagt ud manuelt fordi windows 0.62 endnu ikke kender
    // den nye display-session. Rækkefølgen følger SDK'ets metadata: setter før getter.
    pub SetWindowExclusionList:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u64) -> windows_core::HRESULT,
    pub GetWindowExclusionList:
        unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> windows_core::HRESULT,
}

impl IDisplayGraphicsCaptureSession {
    unsafe fn set_window_exclusion_list<P0>(&self, windows: P0) -> windows_core::Result<u64>
    where
        P0: Param<IIterable<WindowId>>,
    {
        let mut result = 0_u64;
        unsafe {
            (Interface::vtable(self).SetWindowExclusionList)(
                Interface::as_raw(self),
                windows.param().abi(),
                &mut result,
            )
            .map(|| result)
        }
    }
}

struct WgcCapture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    display_session: IDisplayGraphicsCaptureSession,
    _device: IDirect3DDevice,
    _item: GraphicsCaptureItem,
    exclusion_revision: u64,
}

fn monitor_handle(rect: RECT) -> Result<HMONITOR, String> {
    let hmon = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    if hmon.0.is_null() {
        Err("MonitorFromRect fandt ingen skærm".into())
    } else {
        Ok(hmon)
    }
}

fn exclusion_iterable() -> IIterable<WindowId> {
    capture_protection::registered_hwnds()
        .into_iter()
        .filter_map(|hwnd| u64::try_from(hwnd.0 as isize).ok())
        .map(|value| WindowId { Value: value })
        .collect::<Vec<_>>()
        .into()
}

impl WgcCapture {
    fn create(pipeline: &MonitorGpuPipeline, mon_rect: RECT) -> Result<Self, String> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err("Windows Graphics Capture er ikke understøttet".into());
        }
        let hmon = monitor_handle(mon_rect)?;
        let interop: IGraphicsCaptureItemInterop = unsafe {
            RoGetActivationFactory(&HSTRING::from(
                "Windows.Graphics.Capture.GraphicsCaptureItem",
            ))
        }
        .map_err(|e| format!("WGC activation factory: {e}"))?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(hmon) }
            .map_err(|e| format!("WGC CreateForMonitor: {e}"))?;

        let dxgi_device: IDXGIDevice = pipeline
            .d3d_device()
            .cast()
            .map_err(|e| format!("IDXGIDevice til WGC: {e}"))?;
        let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device) }
            .map_err(|e| format!("CreateDirect3D11DeviceFromDXGIDevice: {e}"))?;
        let device: IDirect3DDevice = inspectable
            .cast()
            .map_err(|e| format!("IDirect3DDevice: {e}"))?;

        let (width, height) = rect_dims(mon_rect);
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            SizeInt32 {
                Width: width as i32,
                Height: height as i32,
            },
        )
        .map_err(|e| format!("WGC frame pool: {e}"))?;
        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|e| format!("WGC capture-session: {e}"))?;
        let display_session: IDisplayGraphicsCaptureSession = session.cast().map_err(|e| {
            format!("IDisplayGraphicsCaptureSession understøttes ikke på denne Windows-build: {e}")
        })?;

        let capture = Self {
            pool,
            session,
            display_session,
            _device: device,
            _item: item,
            exclusion_revision: 0,
        };
        capture.update_exclusions()?;
        let _ = capture.session.SetIsBorderRequired(false);
        let _ = capture.session.SetIsCursorCaptureEnabled(false);
        capture
            .session
            .StartCapture()
            .map_err(|e| format!("WGC StartCapture: {e}"))?;
        log::info!("CaptureWgc aktiv med per-session window exclusion");
        Ok(capture)
    }

    fn update_exclusions(&self) -> Result<(), String> {
        let list = exclusion_iterable();
        let iteration = unsafe { self.display_session.set_window_exclusion_list(&list) }
            .map_err(|e| format!("SetWindowExclusionList: {e}"))?;
        log::debug!("WGC exclusion-list opdateret (iteration {iteration})");
        Ok(())
    }

    fn refresh_exclusions(&mut self) {
        let revision = capture_protection::registry_revision();
        if revision != self.exclusion_revision {
            match self.update_exclusions() {
                Ok(()) => self.exclusion_revision = revision,
                Err(err) => log::warn!("WGC exclusion-list kunne ikke opdateres: {err}"),
            }
        }
    }
}

fn frame_texture(
    frame: &windows::Graphics::Capture::Direct3D11CaptureFrame,
) -> Result<ID3D11Texture2D, windows_core::Error> {
    let surface = frame.Surface()?;
    let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
    unsafe { access.GetInterface() }
}

pub(super) fn wgc_worker_loop(ctrl: Arc<WorkerControl>) {
    let ro_ok = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let mon_key = ctrl.mon_key;
    let mon_rect = RECT::from(mon_key);
    let mut pipeline: Option<MonitorGpuPipeline> = None;
    let mut capture: Option<WgcCapture> = None;
    let mut last_log: Option<Instant> = None;

    loop {
        // Luk hurtigt når coordinatoren markerer shutdown.
        if ctrl.state.lock().shutdown {
            break;
        }

        // Ingen ser på og ingen venter på swapchain: slip capture-sessionen og
        // sov på condvar'en indtil et target vises, resizes eller skifter
        // tilstand — samme mønster som Dxgi-workeren.
        {
            let mut st = ctrl.state.lock();
            let idle = !st.targets.is_empty()
                && !st.display_dirty
                && st.targets.values().all(|t| t.spec.paused)
                && st.targets.values().all(|t| !t.needs_swapchain);
            if idle {
                let taken = capture.take();
                if taken.is_some() {
                    drop(st);
                    drop(taken);
                    st = ctrl.state.lock();
                }
                ctrl.cv.wait_while(&mut st, |s| {
                    !s.shutdown
                        && !s.targets.is_empty()
                        && !s.display_dirty
                        && s.targets.values().all(|t| t.spec.paused)
                        && s.targets.values().all(|t| !t.needs_swapchain)
                });
                drop(st);
                continue;
            }
        }

        if pipeline.is_none() {
            match MonitorGpuPipeline::create(mon_key) {
                Ok(p) => pipeline = Some(p),
                Err(err) => {
                    if last_log.is_none_or(|at| at.elapsed() > Duration::from_secs(5)) {
                        log::warn!("CaptureWgc GPU-pipeline kunne ikke oprettes: {err}");
                        last_log = Some(Instant::now());
                    }
                    thread::sleep(Duration::from_millis(250));
                    continue;
                }
            }
        }
        if capture.is_none() {
            let Some(pipe) = pipeline.as_ref() else {
                continue;
            };
            match WgcCapture::create(pipe, mon_rect) {
                Ok(c) => capture = Some(c),
                Err(err) => {
                    log::warn!("CaptureWgc kunne ikke startes: {err}");
                    fail_pending_replies(&ctrl, &err);
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }
            }
        }

        // Hent kun frames når mindst ét aktivt target faktisk vil tegne; et
        // target i fejl-backoff holdes ude indtil dets naeste forsoeg er due.
        let pump_now = Instant::now();
        let any_wants_frame = {
            let st = ctrl.state.lock();
            st.targets
                .values()
                .any(|t| !t.spec.paused && !draw_retry_pending(t.draw_retry_at, pump_now))
        };
        if any_wants_frame {
            if let Some(cap) = capture.as_mut() {
                cap.refresh_exclusions();
                if let Ok(frame) = cap.pool.TryGetNextFrame() {
                    if let Ok(size) = frame.ContentSize() {
                        let (mw, mh) = rect_dims(mon_rect);
                        if size.Width != mw as i32 || size.Height != mh as i32 {
                            ctrl.state.lock().display_dirty = true;
                        }
                    }
                    match frame_texture(&frame) {
                        Ok(tex) => {
                            let mut desc = Default::default();
                            unsafe { tex.GetDesc(&mut desc) };
                            if let Some(pipe) = pipeline.as_mut() {
                                if let Err(err) = pipe.ingest_desktop_frame(&tex, &desc, &[], true)
                                {
                                    log::warn!("WGC frame kunne ikke indlæses: {err}");
                                }
                                let mut st = ctrl.state.lock();
                                for target in st.targets.values_mut() {
                                    if !target.spec.paused {
                                        target.needs_redraw = true;
                                    }
                                }
                            }
                        }
                        Err(err) => log::warn!("WGC frame-surface kunne ikke læses: {err}"),
                    }
                }
            }
        }

        let swapchain_jobs: Vec<(isize, u32, u32, u64)> = {
            let st = ctrl.state.lock();
            st.targets
                .iter()
                .filter_map(|(&hwnd, t)| {
                    (t.needs_swapchain && !t.spec.paused).then_some((
                        hwnd,
                        t.phys_w,
                        t.phys_h,
                        t.swapchain_gen,
                    ))
                })
                .collect()
        };
        for (hwnd, width, height, gen_id) in swapchain_jobs {
            let Some(pipe) = pipeline.as_mut() else { break };
            let result = pipe.create_widget_swapchain(width, height);
            let mut st = ctrl.state.lock();
            if let Some(t) = st.targets.get_mut(&hwnd) {
                if t.swapchain_gen == gen_id {
                    match result {
                        Ok(sc) => {
                            t.swap_chain = Some(sc.clone());
                            clear_draw_failure(t);
                            t.needs_swapchain = false;
                            t.needs_redraw = true;
                            post_swapchain_to_ui(hwnd, gen_id, sc.clone());
                            if let Some(tx) = t.pending_reply.take() {
                                let _ = tx.send(Ok(super::capture::SendSwapChain(sc)));
                            }
                        }
                        Err(err) => {
                            t.needs_swapchain = false;
                            if let Some(tx) = t.pending_reply.take() {
                                let _ = tx.send(Err(err.to_string()));
                            }
                        }
                    }
                }
            }
        }

        let now = Instant::now();
        let draw_jobs: Vec<(isize, u64)> = {
            let st = ctrl.state.lock();
            st.targets
                .iter()
                .filter_map(|(&hwnd, t)| {
                    (!t.spec.paused
                        && t.needs_redraw
                        && t.swap_chain.is_some()
                        && !draw_retry_pending(t.draw_retry_at, now))
                    .then_some((hwnd, t.swapchain_gen))
                })
                .collect()
        };
        if !draw_jobs.is_empty() {
            if let Some(pipe) = pipeline.as_mut() {
                pipe.prepare_for_draw();
            }
        }
        let mut reset = false;
        for (hwnd, gen_id) in draw_jobs {
            let job = {
                let st = ctrl.state.lock();
                st.targets.get(&hwnd).and_then(|t| {
                    if t.swapchain_gen == gen_id {
                        t.swap_chain
                            .clone()
                            .map(|sc| (sc, t.spec, t.phys_w, t.phys_h))
                    } else {
                        None
                    }
                })
            };
            let Some((sc, spec, pw, ph)) = job else {
                continue;
            };
            let Some(pipe) = pipeline.as_mut() else { break };
            let result = pipe.draw_target(&spec, pw, ph, &sc);
            let mut st = ctrl.state.lock();
            if let Some(t) = st.targets.get_mut(&hwnd) {
                match result {
                    Ok(()) => {
                        t.needs_redraw = false;
                        t.last_redraw_at = Some(now);
                        t.luma_dirty = true;
                        t.last_draw_err = None;
                        clear_draw_failure(t);
                    }
                    Err(hr) => {
                        if is_device_reset_hr(hr) {
                            reset = true;
                            if should_log_draw_error(&mut t.last_draw_err, hr) {
                                log::warn!("CaptureWgc draw fejlede for widget {hwnd}: {hr:?}");
                            }
                        } else {
                            note_draw_failure(t, hr, now, "CaptureWgc", hwnd);
                        }
                    }
                }
            }
        }
        if reset {
            pipeline = None;
            capture = None;
            ctrl.state.lock().display_dirty = true;
            continue;
        }

        let luma_jobs: Vec<(isize, RECT, u64)> = {
            let st = ctrl.state.lock();
            st.targets
                .iter()
                .filter_map(|(&hwnd, t)| {
                    (!t.spec.paused
                        && t.luma_dirty
                        && t.last_luma_at
                            .is_none_or(|at| at.elapsed() >= LUMA_MIN_INTERVAL))
                    .then_some((hwnd, t.spec.rect, t.swapchain_gen))
                })
                .collect()
        };
        if !luma_jobs.is_empty() {
            if let Some(pipe) = pipeline.as_mut() {
                pipe.prepare_for_draw();
            }
        }
        for (hwnd, rect, gen_id) in luma_jobs {
            let Some(pipe) = pipeline.as_mut() else { break };
            let measured = pipe.measure_luma(rect);
            let mut emit = None;
            {
                let mut st = ctrl.state.lock();
                if let Some(t) = st.targets.get_mut(&hwnd) {
                    if t.swapchain_gen == gen_id {
                        t.luma_dirty = false;
                        t.last_luma_at = Some(Instant::now());
                        if let Some(luma) = measured {
                            if t.last_luma_sent
                                .is_none_or(|last| (luma - last).abs() >= LUMA_EMIT_DELTA)
                            {
                                t.last_luma_sent = Some(luma);
                                emit = Some(luma);
                            }
                        }
                    }
                }
            }
            if let Some(luma) = emit {
                post_luma_to_widget(hwnd, luma);
            }
        }

        let mut st = ctrl.state.lock();
        if st.display_dirty {
            st.display_dirty = false;
            drop(st);
            pipeline = None;
            capture = None;
            continue;
        }
        if st.shutdown {
            break;
        }
        ctrl.cv.wait_for(&mut st, POLL_INTERVAL);
        drop(st);
    }

    drop(capture);
    drop(pipeline);
    if ro_ok {
        unsafe { RoUninitialize() };
    }
    remove_worker_if_same(&ctrl);
}
