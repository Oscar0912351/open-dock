//! Live lyd-niveauer til afspiller-widgettens equalizer: FFT-spektrum af den
//! afspillende apps proces-loopback (4 bånd), med sessionens peak-meter som
//! fallback når loopback ikke kan startes. Analysen sker lokalt i hukommelsen
//! — intet gemmes eller sendes nogen steder.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;

use crate::providers::worker::{StopToken, Worker};

const TICK: Duration = Duration::from_millis(33);
const RESCAN_EVERY: Duration = Duration::from_secs(2);
/// Stilheds-paddingslængde pr. tick uden samples (~33 ms ved 48 kHz).
const SILENCE_PER_TICK: usize = 1600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MediaLevels {
    pub active: bool,
    pub bands: [u8; 4],
}

struct ActiveWorker {
    target: String,
    _worker: Worker,
}

/// Ejerskab af niveau-tråden: højest én ad gangen, genstartes kun når
/// mål-appen faktisk skifter. `gen` tælles op ved hver ny tråd, så en
/// erstatnet tråd aldrig kan overskrive en nyere tråds events — mens en
/// stoppet (ikke erstatnet) tråd stadig må melde `active: false` til UI.
pub struct MediaLevelsController {
    active: Mutex<Option<ActiveWorker>>,
    gen: Arc<AtomicU64>,
}

impl Default for MediaLevelsController {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaLevelsController {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            gen: Arc::new(AtomicU64::new(0)),
        }
    }

    /// `target` er den rå AUMID på den session GSMTC har valgt. Samme target
    /// igen er et no-op; `None` stopper tråden. `provider_token` er media-
    /// providerens eget stop-token: er provideren stoppet, ignoreres kaldet
    /// helt (tjekket mens controllerens mutex holdes, så ingen ny tråd kan
    /// nå at starte efter stop).
    pub fn set_target(&self, app: &AppHandle, target: Option<String>, provider_token: &StopToken) {
        let mut guard = self.active.lock();
        if provider_token.is_stopped() {
            return;
        }
        let current = guard.as_ref().map(|w| w.target.clone());
        if current == target {
            return;
        }
        *guard = None;
        let Some(aumid) = target.filter(|t| !t.trim().is_empty()) else {
            return;
        };
        let app_handle = app.clone();
        let aumid_label = aumid.clone();
        let my_gen = self.gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let gen = Arc::clone(&self.gen);
        if let Some(worker) = Worker::spawn("od-media-levels", "provider:media", move |stop| {
            run_levels_thread(app_handle, aumid, stop, gen, my_gen);
        }) {
            log::info!(target: "provider:media", "Starter niveau-måling for {aumid_label}");
            *guard = Some(ActiveWorker {
                target: aumid_label,
                _worker: worker,
            });
        }
    }

    pub fn stop(&self) {
        *self.active.lock() = None;
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use tauri::Manager;
    use windows::Win32::Media::Audio::eRender;
    use windows::Win32::System::Com::COINIT_MULTITHREADED;

    use crate::providers::audio::loopback::ProcessLoopback;
    use crate::providers::audio::session::{aumid_matches_session, AudioSessions, SessionEntry};
    use crate::providers::audio::spectrum::{MeterBandShaper, SpectrumAnalyzer};
    use crate::providers::scheduler::ProviderKind;

    /// Den valgte session: enten spektrum via proces-loopback eller
    /// peak-meter som fallback. `entry` holdes levende for sit meter-interface.
    struct Capture {
        loopback: Option<ProcessLoopback>,
        entry: SessionEntry,
    }

    fn emit_levels(app: &AppHandle, payload: MediaLevels) {
        if let Some(scheduler) = app.try_state::<crate::providers::scheduler::Scheduler>() {
            scheduler.emit_to_subscribers(
                ProviderKind::Media,
                None,
                &crate::events::ProviderMediaLevels(payload),
            );
        }
    }

    /// Index af bedste match: foretræk aktive sessioner, derefter højeste peak.
    fn best_match_index(entries: &[SessionEntry], aumid: &str) -> Option<usize> {
        let mut best: Option<(usize, bool, u32)> = None;
        for (i, entry) in entries.iter().enumerate() {
            if !aumid_matches_session(aumid, &entry.identifier) {
                continue;
            }
            let key = (entry.active, (entry.peak() * 1000.0) as u32);
            let better = best
                .as_ref()
                .map(|(_, active, peak)| (key.0, key.1) > (*active, *peak))
                .unwrap_or(true);
            if better {
                best = Some((i, key.0, key.1));
            }
        }
        best.map(|(i, _, _)| i)
    }

    pub(super) fn run(
        app: AppHandle,
        aumid: String,
        stop: StopToken,
        gen: Arc<AtomicU64>,
        my_gen: u64,
    ) {
        let _com = crate::util::ComGuard::init(COINIT_MULTITHREADED);
        if !_com.is_ok() {
            log::warn!(target: "provider:media", "COM-init fejlede på od-media-levels");
        }

        // Er vi erstattet af en nyere tråd må der ikke emitteres noget som helst.
        let current = move || gen.load(Ordering::Acquire) == my_gen;

        let mut sessions = AudioSessions::default();
        let mut analyzer = SpectrumAnalyzer::new(48_000);
        let mut shaper = MeterBandShaper::new();
        let mut capture: Option<Capture> = None;
        let mut loopback_failed_pid: Option<u32> = None;
        let mut next_rescan = Instant::now();
        let mut next_tick = Instant::now() + TICK;
        let mut last_emitted: Option<MediaLevels> = None;
        let mut pcm_buf: Vec<f32> = Vec::with_capacity(4096);

        while !stop.is_stopped() {
            let now = Instant::now();
            if now >= next_rescan {
                next_rescan = now + RESCAN_EVERY;
                let mut entries = sessions.scan(eRender);
                match best_match_index(&entries, &aumid) {
                    Some(idx) => {
                        let pid = entries[idx].pid;
                        let same = capture.as_ref().is_some_and(|c| c.entry.pid == pid);
                        if !same {
                            let entry = entries.swap_remove(idx);
                            let loopback = if loopback_failed_pid == Some(pid) {
                                None
                            } else {
                                match ProcessLoopback::start(pid) {
                                    Ok(lb) => {
                                        log::info!(target: "provider:media", "Proces-loopback startet for pid {pid}");
                                        analyzer = SpectrumAnalyzer::new(48_000);
                                        Some(lb)
                                    }
                                    Err(err) => {
                                        log::info!(target: "provider:media", "Proces-loopback for pid {pid} fejlede ({err}) — bruger session-meter");
                                        loopback_failed_pid = Some(pid);
                                        None
                                    }
                                }
                            };
                            shaper = MeterBandShaper::new();
                            capture = Some(Capture { loopback, entry });
                        }
                    }
                    None => {
                        capture = None;
                        loopback_failed_pid = None;
                    }
                }
            }

            let bands: [u8; 4];
            let active: bool;
            match capture.as_mut() {
                Some(cap) => {
                    active = true;
                    if let Some(lb) = cap.loopback.as_mut() {
                        // Spektrum-stien: capture-eventet fyrrer ~hvert 10 ms,
                        // men FFT og release-glatningen er timet til ét 33 ms
                        // tick — så drain pakker indtil tick'et er nået, push
                        // én gang og tick én gang.
                        pcm_buf.clear();
                        loop {
                            let now = Instant::now();
                            if now >= next_tick || stop.is_stopped() {
                                break;
                            }
                            let wait_ms =
                                next_tick.saturating_duration_since(now).as_millis().max(1) as u32;
                            lb.wait(wait_ms);
                            if let Err(err) = lb.read_mono(&mut pcm_buf) {
                                log::debug!(target: "provider:media", "loopback-læsning fejlede: {err}");
                                break;
                            }
                        }
                        if pcm_buf.is_empty() {
                            analyzer.push_silence(SILENCE_PER_TICK);
                        } else {
                            analyzer.push(&pcm_buf);
                        }
                        bands = analyzer.tick();
                    } else {
                        bands = shaper.tick(cap.entry.peak());
                        let wait = next_tick.saturating_duration_since(Instant::now());
                        if stop.wait(wait) {
                            break;
                        }
                    }
                }
                None => {
                    active = false;
                    bands = [0; 4];
                }
            }

            let payload = MediaLevels { active, bands };
            if last_emitted != Some(payload) && !stop.is_stopped() && current() {
                emit_levels(&app, payload);
                last_emitted = Some(payload);
            }

            // Uden en matchende session kan niveauerne først ændres ved næste WASAPI-scan.
            if !active {
                if stop.wait(next_rescan.saturating_duration_since(Instant::now())) {
                    break;
                }
                next_tick = Instant::now() + TICK;
                continue;
            }

            next_tick += TICK;
            // Hvis vi er bagud (fx meter-tick der sov for længe), så indhent
            // ikke — fortsæt bare fra nu.
            if next_tick < Instant::now() {
                next_tick = Instant::now() + TICK;
            }
        }

        // Afslut med inactive én gang, så widgetten falder tilbage til
        // CSS-animationen — men kun hvis vi blev stoppet, ikke erstattet:
        // en erstatnet tråd må aldrig overskrive den nye tråds events.
        if current() {
            emit_levels(
                &app,
                MediaLevels {
                    active: false,
                    bands: [0; 4],
                },
            );
        }
    }
}

#[cfg(windows)]
fn run_levels_thread(
    app: AppHandle,
    aumid: String,
    stop: StopToken,
    gen: Arc<AtomicU64>,
    my_gen: u64,
) {
    imp::run(app, aumid, stop, gen, my_gen);
}

#[cfg(not(windows))]
fn run_levels_thread(
    _app: AppHandle,
    _aumid: String,
    _stop: StopToken,
    _gen: Arc<AtomicU64>,
    _my_gen: u64,
) {
}
