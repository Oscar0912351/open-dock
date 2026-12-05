//! Præcis pacing-timer til live-capture-workeren. parking_lot Condvar::wait_for
//! runder op til Windows' 15,6 ms timer-tick, hvilket gav jitter i glas-
//! opdateringshastigheden; en waitable timer i high-resolution-mode sover
//! præcist ned til under millisekunden.

use std::time::Duration;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};

/// Waitable timer i high-resolution-mode. Falder tilbage til thread::sleep
/// hvis Windows ikke kunne oprette den.
pub struct PreciseTimer {
    handle: HANDLE,
}

// HANDLE ejes eksklusivt af denne struct og bruges kun fra worker-tråden.
unsafe impl Send for PreciseTimer {}

impl PreciseTimer {
    /// Opretter timeren. Fejler oprettelsen logges det én gang pr. tråd af
    /// kalderen — `None` betyder at pacing bruger thread::sleep i stedet.
    pub fn create() -> Option<Self> {
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        };
        match handle {
            Ok(handle) if !handle.is_invalid() => Some(Self { handle }),
            _ => None,
        }
    }

    /// Sover `dur` med millisekund-præcision.
    pub fn sleep(&self, dur: Duration) {
        if dur.is_zero() {
            return;
        }
        // Negativ relativ due-time i 100 ns-enheder.
        let due = -((dur.as_nanos().min(i64::MAX as u128 / 100) as i64) / 100);
        let armed = unsafe { SetWaitableTimer(self.handle, &due, 0, None, None, false) };
        if armed.is_err() {
            std::thread::sleep(dur);
            return;
        }
        unsafe {
            let _ = WaitForSingleObject(self.handle, INFINITE);
        }
    }
}

impl Drop for PreciseTimer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Måler præcisionen på den rigtige maskine — ikke en del af den normale
    /// testkørsel fordi timing er maskinafhængig.
    /// Kør: cargo test --lib precise_timer -- --ignored --nocapture
    #[test]
    #[ignore]
    fn precise_timer_sleeps_accurately() {
        let Some(timer) = PreciseTimer::create() else {
            panic!("high-resolution timer kunne ikke oprettes");
        };
        let target = Duration::from_millis(3);
        let mut total = Duration::ZERO;
        let mut max = Duration::ZERO;
        for _ in 0..20 {
            let start = Instant::now();
            timer.sleep(target);
            let elapsed = start.elapsed();
            total += elapsed;
            max = max.max(elapsed);
        }
        let avg = total / 20;
        eprintln!("precise timer 3ms x20: avg {avg:?}, max {max:?}");
        assert!(
            avg < Duration::from_millis(6),
            "avg skal være præcis: {avg:?}"
        );
    }
}
