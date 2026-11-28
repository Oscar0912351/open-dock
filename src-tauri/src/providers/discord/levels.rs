//! Live tale-niveauer til Discord-widgettens speak-bars: peak-meter på
//! Discords egne audio-sessioner — capture-sessionen (mikrofon) for en selv,
//! render-sessionen (det man hører) for de andre. Discord RPC eksponerer ingen
//! per-bruger-niveauer, så dette er den tætteste lokale måling. Alt bliver i
//! hukommelsen; intet gemmes eller sendes.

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
const IDLE_WAIT: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DiscordLevels {
    pub active: bool,
    pub self_level: u8,
    pub others_level: u8,
}

/// Hvem taler lige nu ifølge Discord RPC — deles med niveau-tråden.
type SpeakingState = Arc<Mutex<(bool, bool)>>;

struct ActiveWorker {
    speaking: SpeakingState,
    _worker: Worker,
}

/// Ejerskab af niveau-tråden: lever mens brugeren er i et call. `gen` tælles
/// op ved hver ny tråd, så en erstatnet tråd aldrig kan overskrive en nyere
/// tråds events — mens en stoppet (ikke erstatnet) tråd stadig må melde
/// `active: false` til UI.
pub struct DiscordLevelsController {
    active: Mutex<Option<ActiveWorker>>,
    gen: Arc<AtomicU64>,
}

impl Default for DiscordLevelsController {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscordLevelsController {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
            gen: Arc::new(AtomicU64::new(0)),
        }
    }

    /// `provider_token` er discord-providerens eget stop-token: er provideren
    /// stoppet, ignoreres kaldet helt (tjekket mens controllerens mutex
    /// holdes, så ingen ny tråd kan nå at starte efter stop).
    pub fn update(
        &self,
        app: &AppHandle,
        in_call: bool,
        self_speaking: bool,
        others_speaking: bool,
        provider_token: &StopToken,
    ) {
        let mut guard = self.active.lock();
        if provider_token.is_stopped() {
            return;
        }
        if !in_call {
            *guard = None;
            return;
        }
        if let Some(active) = guard.as_ref() {
            *active.speaking.lock() = (self_speaking, others_speaking);
            return;
        }
        let speaking: SpeakingState = Arc::new(Mutex::new((self_speaking, others_speaking)));
        let thread_speaking = Arc::clone(&speaking);
        let app_handle = app.clone();
        let my_gen = self.gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        let gen = Arc::clone(&self.gen);
        if let Some(worker) = Worker::spawn("od-discord-levels", "provider:discord", move |stop| {
            run_levels_thread(app_handle, thread_speaking, stop, gen, my_gen);
        }) {
            log::info!(target: "provider:discord", "Starter discord-niveau-måling (od-discord-levels)");
            *guard = Some(ActiveWorker {
                speaking,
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
    use windows::Win32::Media::Audio::{eCapture, eRender};
    use windows::Win32::System::Com::COINIT_MULTITHREADED;

    use crate::providers::audio::session::{id_contains_exe, AudioSessions, SessionEntry};
    use crate::providers::audio::spectrum::{peak_to_level, LevelSmoother};
    use crate::providers::scheduler::ProviderKind;

    use super::super::wasapi::DISCORD_EXES;

    fn is_discord_session(identifier: &str) -> bool {
        let id = identifier.to_ascii_lowercase();
        DISCORD_EXES.iter().any(|exe| id_contains_exe(&id, exe))
    }

    /// Højeste peak på tværs af sessionerne — Discord kan have flere
    /// render-sessioner (fx en pr. endpoint eller stream-type).
    fn max_peak(entries: &[SessionEntry]) -> f32 {
        entries
            .iter()
            .filter(|e| is_discord_session(&e.identifier))
            .map(|e| e.peak())
            .fold(0.0f32, f32::max)
    }

    fn has_discord_session(entries: &[SessionEntry]) -> bool {
        entries.iter().any(|e| is_discord_session(&e.identifier))
    }

    fn emit_levels(app: &AppHandle, payload: DiscordLevels) {
        if let Some(scheduler) = app.try_state::<crate::providers::scheduler::Scheduler>() {
            scheduler.emit_to_subscribers(
                ProviderKind::Discord,
                None,
                &crate::events::ProviderDiscordLevels(payload),
            );
        }
    }

    pub(super) fn run(
        app: AppHandle,
        speaking: SpeakingState,
        stop: StopToken,
        gen: Arc<AtomicU64>,
        my_gen: u64,
    ) {
        let _com = crate::util::ComGuard::init(COINIT_MULTITHREADED);
        if !_com.is_ok() {
            log::warn!(target: "provider:discord", "COM-init fejlede på od-discord-levels");
        }

        // Er vi erstattet af en nyere tråd må der ikke emitteres noget som helst.
        let current = move || gen.load(Ordering::Acquire) == my_gen;

        let mut sessions = AudioSessions::default();
        let mut render_entries: Vec<SessionEntry> = Vec::new();
        let mut capture_entries: Vec<SessionEntry> = Vec::new();
        let mut next_rescan = Instant::now();
        let mut self_smoother = LevelSmoother::new();
        let mut others_smoother = LevelSmoother::new();
        let mut last_emitted: Option<DiscordLevels> = None;

        while !stop.is_stopped() {
            let (self_speaking, others_speaking) = *speaking.lock();
            if !self_speaking && !others_speaking {
                // Ingen taler: sov og emit ingenting — søjlerne vises alligevel
                // kun i UI mens RPC siger speaking, og de er 0 uden tale.
                if stop.wait(IDLE_WAIT) {
                    break;
                }
                continue;
            }

            let now = Instant::now();
            if now >= next_rescan {
                next_rescan = now + RESCAN_EVERY;
                render_entries = sessions.scan(eRender);
                capture_entries = sessions.scan(eCapture);
            }

            let self_peak = if self_speaking {
                max_peak(&capture_entries)
            } else {
                0.0
            };
            let others_peak = if others_speaking {
                max_peak(&render_entries)
            } else {
                0.0
            };

            let self_level = (self_smoother.tick(peak_to_level(self_peak)) * 100.0).round() as u8;
            let others_level =
                (others_smoother.tick(peak_to_level(others_peak)) * 100.0).round() as u8;
            let active =
                has_discord_session(&render_entries) || has_discord_session(&capture_entries);

            let payload = DiscordLevels {
                active,
                self_level,
                others_level,
            };
            if last_emitted != Some(payload) && !stop.is_stopped() && current() {
                emit_levels(&app, payload);
                last_emitted = Some(payload);
            }

            if stop.wait(TICK) {
                break;
            }
        }

        // Kun en stoppet (ikke erstattet) tråd må melde inactive til UI.
        if current() {
            emit_levels(
                &app,
                DiscordLevels {
                    active: false,
                    self_level: 0,
                    others_level: 0,
                },
            );
        }
    }
}

#[cfg(windows)]
fn run_levels_thread(
    app: AppHandle,
    speaking: SpeakingState,
    stop: StopToken,
    gen: Arc<AtomicU64>,
    my_gen: u64,
) {
    imp::run(app, speaking, stop, gen, my_gen);
}

#[cfg(not(windows))]
fn run_levels_thread(
    _app: AppHandle,
    _speaking: SpeakingState,
    _stop: StopToken,
    _gen: Arc<AtomicU64>,
    _my_gen: u64,
) {
}
