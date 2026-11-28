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
use windows::Win32::System::Com::{CoTaskMemAlloc, IAgileObject, IAgileObject_Impl, BLOB};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const BITS_PER_SAMPLE: u16 = 16;

/// Hukommelsen mmdevapi læser under den asynkrone activation: params og den
/// PROPVARIANT hvis blob peger ind i dem. Ligger på heapen med stabile adresser.
struct ActivationMemory {
    propvariant: PROPVARIANT,
}

/// Completion-handler til `ActivateAudioInterfaceAsync`. Signalerer en condvar
/// når activationen er færdig, så worker-tråden kan hente resultatet.
///
/// Handleren ejer activation-hukommelsen: mmdevapi holder en reference til
/// handleren mens activationen står på, så hukommelsen er garanteret levende
/// i hele den periode hvor mmdevapi kan læse den — også hvis start() er
/// returneret i timeout inden completion.
#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ActivationHandler {
    signal: Arc<(Mutex<bool>, Condvar)>,
    _memory: Box<ActivationMemory>,
}

impl IAgileObject_Impl for ActivationHandler_Impl {}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
    fn ActivateCompleted(
        &self,
        _activateoperation: windows::core::Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let (lock, cvar) = &*self.signal;
        *lock.lock() = true;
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
        // ActivateAudioInterfaceAsync kræver vt = VT_BLOB med blobben pegende
        // direkte på params — InitPropVariantFromBuffer kan ikke bruges: den
        // producerer VT_VECTOR|VT_UI1, som mmdevapi afviser med E_INVALIDARG.
        // windows-cratets PROPVARIANT kalder PropVariantClear i sin Drop, og
        // for VT_BLOB frigiver den pBlobData med CoTaskMemFree — blobben skal
        // derfor EJES af varianten som en ægte CoTaskMem-allokering. Peger den
        // på almindelig heap/stak korrumperer frigørelsen heapen
        // (STATUS_HEAP_CORRUPTION ved handlerens drop efter activationen).
        let params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: windows::Win32::Media::Audio::AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: pid,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let params_size = size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>();
        let blob_mem = unsafe { CoTaskMemAlloc(params_size) };
        if blob_mem.is_null() {
            log::info!(target: "provider:media", "loopback pid {pid}: CoTaskMemAlloc fejlede");
            return Err(windows::core::Error::from(E_FAIL));
        }
        unsafe {
            core::ptr::write(blob_mem as *mut AUDIOCLIENT_ACTIVATION_PARAMS, params);
        }
        let mut memory = Box::new(ActivationMemory {
            propvariant: PROPVARIANT::default(),
        });
        unsafe {
            let inner = &mut *memory.propvariant.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB {
                cbSize: params_size as u32,
                pBlobData: blob_mem as *mut u8,
            };
        }
        // Heap-adressen er stabil selv når boksen flyttes ind i handleren.
        let propvariant_ptr: *const PROPVARIANT = &memory.propvariant;

        let signal: Arc<(Mutex<bool>, Condvar)> = Arc::new((Mutex::new(false), Condvar::new()));
        let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
            signal: Arc::clone(&signal),
            _memory: memory,
        }
        .into();

        // Hvert trin logges med navn og HRESULT, så en fejl kan diagnosticeres
        // fra brugerens log — start kaldes højst én gang pr. pid (caller
        // falder tilbage til session-meteret), så det spammer ikke.
        // VIGTIGT: operationen skal beholdes levende til efter GetActivateResult —
        // mmdevapis asynkrone activation skriver ind i den undervejs, og blev den
        // droppet med det samme (som koden tidligere gjorde) skrev mmdevapi i
        // frigjort hukommelse: heap-korruption og hårdt crash uden panic.log.
        let operation = match unsafe {
            ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(propvariant_ptr),
                &handler,
            )
        } {
            Ok(operation) => operation,
            Err(err) => {
                log::info!(target: "provider:media", "loopback pid {pid}: ActivateAudioInterfaceAsync fejlede ({err})");
                return Err(err);
            }
        };

        // Vent max 2 s på completion-callbacken.
        let (lock, cvar) = &*signal;
        let mut guard = lock.lock();
        if !*guard {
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
        drop(guard);

        let mut hr = windows::core::HRESULT::default();
        let mut unknown: Option<windows::core::IUnknown> = None;
        if let Err(err) = unsafe { operation.GetActivateResult(&mut hr, &mut unknown) } {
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

/// Bisect-hjælper (kun tests): kører activation-pipelinen i etaper for at
/// finde hvilket trin der korrumperer heapen.
/// stage: 1=kun activation+GetActivateResult, 2=+Initialize, 3=+event+GetService,
/// 4=+Start, 5=+read/stop.
#[cfg(all(test, windows))]
fn bisect_stage(pid: u32, stage: u32) -> windows::core::Result<()> {
    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
        WAVE_FORMAT_PCM,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: windows::Win32::Media::Audio::AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let params_size = size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>();
    let blob_mem = unsafe { CoTaskMemAlloc(params_size) };
    if blob_mem.is_null() {
        return Err(windows::core::Error::from(E_FAIL));
    }
    unsafe {
        core::ptr::write(blob_mem as *mut AUDIOCLIENT_ACTIVATION_PARAMS, params);
    }
    let mut memory = Box::new(ActivationMemory {
        propvariant: PROPVARIANT::default(),
    });
    unsafe {
        let inner = &mut *memory.propvariant.Anonymous.Anonymous;
        inner.vt = VT_BLOB;
        inner.Anonymous.blob = BLOB {
            cbSize: params_size as u32,
            pBlobData: blob_mem as *mut u8,
        };
    }
    let propvariant_ptr: *const PROPVARIANT = &memory.propvariant;
    let signal: Arc<(Mutex<bool>, Condvar)> = Arc::new((Mutex::new(false), Condvar::new()));
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
        signal: Arc::clone(&signal),
        _memory: memory,
    }
    .into();
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(propvariant_ptr),
            &handler,
        )?
    };
    let (lock, cvar) = &*signal;
    let mut guard = lock.lock();
    if !*guard {
        let _ = cvar.wait_for(&mut guard, std::time::Duration::from_secs(2));
    }
    drop(guard);
    let mut hr = windows::core::HRESULT::default();
    let mut unknown: Option<windows::core::IUnknown> = None;
    unsafe { operation.GetActivateResult(&mut hr, &mut unknown) }?;
    hr.ok()?;
    let client: IAudioClient = unknown
        .and_then(|u| u.cast::<IAudioClient>().ok())
        .ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    if stage == 1 {
        return Ok(());
    }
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
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            2_000_000,
            0,
            &fmt,
            None,
        )?
    };
    if stage == 2 {
        return Ok(());
    }
    let event = unsafe { CreateEventW(None, false, false, None)? };
    unsafe { client.SetEventHandle(event)? };
    let capture = unsafe { client.GetService::<IAudioCaptureClient>()? };
    if stage == 3 {
        return Ok(());
    }
    unsafe { client.Start()? };
    if stage == 4 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        unsafe { client.Stop()? };
        return Ok(());
    }
    let mut pcm_buf: Vec<f32> = Vec::new();
    for _ in 0..3 {
        let _ = unsafe { WaitForSingleObject(event, 20) };
        loop {
            let frames_available = unsafe { capture.GetNextPacketSize()? };
            if frames_available == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
            pcm_buf.resize(pcm_buf.len() + frames as usize, 0.0);
            unsafe { capture.ReleaseBuffer(frames)? };
        }
    }
    unsafe { client.Stop()? };
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Bisect-test: hvilken etape korrumperer heapen.
    /// Kør: LOOPBACK_BISECT_STAGE=1..5 cargo test --lib loopback_bisect -- --ignored --nocapture
    #[test]
    #[ignore]
    fn loopback_bisect_stages_silent() {
        let com =
            crate::util::ComGuard::init(windows::Win32::System::Com::COINIT_MULTITHREADED);
        assert!(com.is_ok(), "MTA COM-init fejlede");
        let stage: u32 = std::env::var("LOOPBACK_BISECT_STAGE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(5);
        let pid = std::process::id();
        for round in 0..20 {
            if let Err(err) = super::bisect_stage(pid, stage) {
                panic!("stage {stage} runde {round}: {err}");
            }
            if round % 5 == 0 {
                eprintln!("stage {stage} runde {round} ok");
            }
        }
        eprintln!("stage {stage}: 20 runder uden crash");
    }

    /// Stresstest for activation-livscyklussen: 50 x start/læs/drop mod test-
    /// processens egen pid. Ingen lyd afspilles — capturen leverer blot
    /// stilhed eller ingen pakker, og pointen er at activation og teardown
    /// ikke korrumperer heapen. Ignoreret i normal testkørsel.
    /// Kør: cargo test --lib loopback_activation_stress -- --ignored --nocapture
    #[test]
    #[ignore]
    fn loopback_activation_stress_silent() {
        use super::*;

        let com =
            crate::util::ComGuard::init(windows::Win32::System::Com::COINIT_MULTITHREADED);
        assert!(com.is_ok(), "MTA COM-init fejlede");

        let pid = std::process::id();
        for round in 0..50 {
            let mut loopback = match ProcessLoopback::start(pid) {
                Ok(lb) => lb,
                Err(err) => panic!("runde {round}: start fejlede: {err}"),
            };
            let mut pcm_buf: Vec<f32> = Vec::new();
            for _ in 0..3 {
                loopback.wait(20);
                if let Err(err) = loopback.read_mono(&mut pcm_buf) {
                    panic!("runde {round}: read_mono fejlede: {err}");
                }
            }
            drop(loopback);
            if round % 10 == 0 {
                eprintln!("runde {round} ok");
            }
        }
        eprintln!("50 runder uden crash");
    }

    /// Crash-regressionstest for proces-loopback: attacher til en allerede
    /// EKSISTERENDE audio-session på maskinen og kører samme læse-loop som
    /// media-niveau-tråden. Starter aldrig selv noget der afspiller lyd —
    /// findes ingen session, springes testen over. Ignoreret i normal
    /// testkørsel fordi den afhænger af maskinens tilstand.
    /// Kør: cargo test --lib loopback_attach -- --ignored --nocapture
    #[test]
    #[ignore]
    fn loopback_attach_to_existing_session() {
        use super::*;
        use std::time::Instant;

        let com =
            crate::util::ComGuard::init(windows::Win32::System::Com::COINIT_MULTITHREADED);
        assert!(com.is_ok(), "MTA COM-init fejlede");

        let mut sessions =
            crate::providers::audio::session::AudioSessions::default();
        let entries = sessions.scan(windows::Win32::Media::Audio::eRender);
        let Some(entry) = entries.iter().find(|e| e.active).or(entries.first()) else {
            eprintln!("ingen eksisterende audio-sessioner — springer over");
            return;
        };
        let pid = entry.pid;
        eprintln!("attacher til pid {pid} ({})", entry.identifier);

        let mut loopback = match ProcessLoopback::start(pid) {
            Ok(lb) => lb,
            Err(err) => panic!("ProcessLoopback::start fejlede: {err}"),
        };
        eprintln!("start ok");

        let mut analyzer = crate::providers::audio::spectrum::SpectrumAnalyzer::new(48_000);
        let mut pcm_buf: Vec<f32> = Vec::new();
        let mut total_samples = 0usize;
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        while Instant::now() < deadline {
            let next_tick = Instant::now() + std::time::Duration::from_millis(33);
            pcm_buf.clear();
            loop {
                let now = Instant::now();
                if now >= next_tick {
                    break;
                }
                let wait_ms = next_tick
                    .saturating_duration_since(now)
                    .as_millis()
                    .max(1) as u32;
                loopback.wait(wait_ms);
                if let Err(err) = loopback.read_mono(&mut pcm_buf) {
                    panic!("read_mono fejlede: {err}");
                }
            }
            total_samples += pcm_buf.len();
            let _ = analyzer.tick();
        }
        drop(loopback);
        eprintln!("færdig uden crash: {total_samples} samples læst");
    }
}
