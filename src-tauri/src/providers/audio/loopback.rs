//! Proces-loopback capture (Windows 11): optager lyden fra ÉN proces og dens
//! børneprocesser, så equalizeren kan vise spektret af netop den app der
//! afspiller — ikke hele systemets lydmiks. Alt bliver i hukommelsen lokalt.

use std::sync::Arc;

use parking_lot::{Condvar, Mutex};
use windows::core::{implement, Interface};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
    IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
    WAVEFORMATEX, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{IAgileObject, IAgileObject_Impl, BLOB};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const BITS_PER_SAMPLE: u16 = 16;

// COM-operationen deles mellem completion-callback og worker-tråd udelukkende
// gennem mutexen, så adgangen er serialiseret — wrapperen dokumenterer den
// invariant for compileren (COM-typen er ikke Send/Sync af sig selv).
#[derive(Clone)]
struct SyncOperation(IActivateAudioInterfaceAsyncOperation);
unsafe impl Send for SyncOperation {}
unsafe impl Sync for SyncOperation {}

/// Completion-handler til `ActivateAudioInterfaceAsync`. Signalerer en condvar
/// når activationen er færdig, så worker-tråden kan hente resultatet.
#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ActivationHandler {
    state: Arc<(Mutex<Option<SyncOperation>>, Condvar)>,
}

impl IAgileObject_Impl for ActivationHandler_Impl {}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        activateoperation: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let (lock, cvar) = &*self.state;
        *lock.lock() = activateoperation.clone().map(SyncOperation);
        cvar.notify_all();
        Ok(())
    }
}

/// Aktiv proces-loopback capture: event-drevet PCM 48 kHz stereo 16-bit,
/// downmixes til mono f32 ved læsning.
pub struct ProcessLoopback {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: HANDLE,
}

// COM-interface pointers er ikke automatisk Send/Sync i brugerens kode, men
// windows-cratet markerer dem allerede Send+Sync; HANDLE er en rå handle ejet
// eksklusivt af denne struct, og alt tilgang sker fra worker-tråden.
unsafe impl Send for ProcessLoopback {}

impl ProcessLoopback {
    /// Starter loopback capture af `pid` inkl. børneprocesser.
    /// Skal kaldes fra en MTA-COM-initialiseret tråd.
    pub fn start(pid: u32) -> windows::core::Result<Self> {
        let activation_params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: windows::Win32::Media::Audio::AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };

        // ActivateAudioInterfaceAsync kræver vt = VT_BLOB med blobben pegende
        // direkte på AUDIOCLIENT_ACTIVATION_PARAMS. InitPropVariantFromBuffer
        // kan ikke bruges: den producerer VT_VECTOR|VT_UI1, som mmdevapi
        // afviser med E_INVALIDARG. Blobben peger på stak-hukommelse, så den
        // må ALDRIG røres af PropVariantClear — begge dele holdes levende i
        // denne funktion til activationen er fuldført (eller timet ud).
        let mut propvariant = PROPVARIANT::default();
        unsafe {
            let inner = &mut *propvariant.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB {
                cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                pBlobData: (&activation_params) as *const _ as *mut u8,
            };
        }

        let state: Arc<(Mutex<Option<SyncOperation>>, Condvar)> =
            Arc::new((Mutex::new(None), Condvar::new()));
        let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
            state: Arc::clone(&state),
        }
        .into();

        // Hvert trin logges med navn og HRESULT, så en fejl kan diagnosticeres
        // fra brugerens log — start kaldes højst én gang pr. pid (caller
        // falder tilbage til session-meteret), så det spammer ikke.
        if let Err(err) = unsafe {
            ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&propvariant as *const _),
                &handler,
            )
        } {
            log::info!(target: "provider:media", "loopback pid {pid}: ActivateAudioInterfaceAsync fejlede ({err})");
            return Err(err);
        }

        // Vent max 2 s på completion-callbacken.
        let (lock, cvar) = &*state;
        let mut guard = lock.lock();
        if guard.is_none() {
            let timeout = cvar
                .wait_for(&mut guard, std::time::Duration::from_secs(2))
                .timed_out();
            if timeout {
                log::info!(target: "provider:media", "loopback pid {pid}: activation timed ud efter 2 s");
                return Err(windows::core::Error::from_hresult(
                    windows::core::HRESULT::from_win32(1460), // ERROR_TIMEOUT
                ));
            }
        }
        let operation = guard
            .clone()
            .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        drop(guard);

        let mut hr = windows::core::HRESULT::default();
        let mut unknown: Option<windows::core::IUnknown> = None;
        if let Err(err) = unsafe { operation.0.GetActivateResult(&mut hr, &mut unknown) } {
            log::info!(target: "provider:media", "loopback pid {pid}: GetActivateResult fejlede ({err})");
            return Err(err);
        }
        if let Err(err) = hr.ok() {
            log::info!(target: "provider:media", "loopback pid {pid}: activation-hresult fejlede ({err})");
            return Err(err);
        }
        let client: IAudioClient = match unknown.and_then(|u| u.cast::<IAudioClient>().ok()) {
            Some(client) => client,
            None => {
                log::info!(target: "provider:media", "loopback pid {pid}: activation gav ikke en IAudioClient");
                return Err(windows::core::Error::from(E_FAIL));
            }
        };

        let block_align = CHANNELS * (BITS_PER_SAMPLE / 8);
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * block_align as u32,
            nBlockAlign: block_align,
            wBitsPerSample: BITS_PER_SAMPLE,
            cbSize: 0,
        };

        if let Err(err) = unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                2_000_000,
                0,
                &fmt,
                None,
            )
        } {
            log::info!(target: "provider:media", "loopback pid {pid}: Initialize fejlede ({err})");
            return Err(err);
        }

        let event = unsafe { CreateEventW(None, false, false, None)? };
        if let Err(err) = unsafe { client.SetEventHandle(event) } {
            log::info!(target: "provider:media", "loopback pid {pid}: SetEventHandle fejlede ({err})");
            unsafe {
                let _ = CloseHandle(event);
            }
            return Err(err);
        }

        let capture = match unsafe { client.GetService::<IAudioCaptureClient>() } {
            Ok(c) => c,
            Err(err) => {
                log::info!(target: "provider:media", "loopback pid {pid}: GetService fejlede ({err})");
                unsafe {
                    let _ = CloseHandle(event);
                }
                return Err(err);
            }
        };

        if let Err(err) = unsafe { client.Start() } {
            log::info!(target: "provider:media", "loopback pid {pid}: Start fejlede ({err})");
            unsafe {
                let _ = CloseHandle(event);
            }
            return Err(err);
        }

        Ok(Self {
            client,
            capture,
            event,
        })
    }

    /// Venter på capture-eventet i op til `timeout_ms` millisekunder.
    /// Returnerer true hvis der er data klar.
    pub fn wait(&self, timeout_ms: u32) -> bool {
        let result = unsafe { WaitForSingleObject(self.event, timeout_ms) };
        result != WAIT_TIMEOUT
    }

    /// Tømmer alle tilgængelige pakker og downmixer stereo i16 til mono f32.
    /// Stille-pakker (AUDCLNT_BUFFERFLAGS_SILENT) bliver til nuller.
    pub fn read_mono(&mut self, out: &mut Vec<f32>) -> windows::core::Result<()> {
        loop {
            let frames_available = unsafe { self.capture.GetNextPacketSize()? };
            if frames_available == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            unsafe {
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?
            };
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                out.resize(out.len() + frames as usize, 0.0);
            } else {
                let count = frames as usize * CHANNELS as usize;
                let samples = unsafe { std::slice::from_raw_parts(data as *const i16, count) };
                for pair in samples.as_chunks::<{ CHANNELS as usize }>().0 {
                    let mono = (pair[0] as f32 + pair[1] as f32) * 0.5 / 32768.0;
                    out.push(mono);
                }
            }
            unsafe { self.capture.ReleaseBuffer(frames)? };
        }
        Ok(())
    }
}

impl Drop for ProcessLoopback {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.event);
        }
    }
}
