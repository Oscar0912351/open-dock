//! Lyd-analyse delt mellem providers: spektrum (FFT) af proces-loopback og
//! peak-meter på WASAPI-sessioner. Alt sker lokalt i hukommelsen — intet
//! gemmes eller sendes nogen steder.

pub mod session;
pub mod spectrum;

#[cfg(windows)]
pub mod loopback;

#[cfg(not(windows))]
pub mod loopback_stub {
    /// Stub på ikke-Windows: loopback findes kun under Windows WASAPI.
    pub struct ProcessLoopback;

    impl ProcessLoopback {
        pub fn start(_pid: u32) -> Result<Self, String> {
            Err("process loopback kræver Windows".to_string())
        }
    }
}
