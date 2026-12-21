// Standalone benchmark for the real spectrum analyzer in Open Dock.
// It compiles the app source file directly (no copy), so the measured code is
// exactly src-tauri/src/providers/audio/spectrum.rs.
//
// Build: rustc --edition 2021 -C opt-level=3 bench.rs -o bench
// Run:   bench.exe --warmup 200 --ticks 20000

#[path = "../../../src-tauri/src/providers/audio/spectrum.rs"]
mod spectrum;

use spectrum::{SpectrumAnalyzer, FFT_SIZE};
use std::env;
use std::time::Instant;

const SAMPLE_RATE: u32 = 48_000;
const PUSH_SAMPLES: usize = 1600;
const FREQS: [u32; 4] = [110, 440, 1760, 6600];
const PHASE_START: [u32; 4] = [0, 0x4000_0000, 0x8000_0000, 0xC000_0000];
const WEIGHTS: [f32; 4] = [0.375, 0.25, 0.125, 0.0625];
const TRACE_TICKS: usize = 100;

fn tri(phase: u32) -> f32 {
    let x = (phase >> 16) as i32;
    let v = if x < 32768 { x } else { 65535 - x };
    (2 * v - 32768) as f32 / 32768.0
}

struct Signal {
    phases: [u32; 4],
    inc: [u32; 4],
    lcg: u32,
    tick_index: u32,
}

impl Signal {
    fn new() -> Self {
        let mut inc = [0u32; 4];
        for i in 0..4 {
            inc[i] = (((FREQS[i] as u64) << 32) / SAMPLE_RATE as u64) as u32;
        }
        Self {
            phases: PHASE_START,
            inc,
            lcg: 0x1234_5678,
            tick_index: 0,
        }
    }

    /// Deterministic, bit-identical across languages: integer phases and an
    /// integer LCG, scaled only by powers of two.
    fn generate(&mut self, out: &mut [f32]) {
        let amp = if (self.tick_index / 40) % 2 == 0 {
            1.0f32
        } else {
            0.25f32
        };
        for slot in out.iter_mut() {
            let mut s = 0.0f32;
            for i in 0..4 {
                self.phases[i] = self.phases[i].wrapping_add(self.inc[i]);
                s += WEIGHTS[i] * tri(self.phases[i]);
            }
            self.lcg = self.lcg.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (((self.lcg >> 8) as f32) / 8388608.0 - 1.0) * (1.0 / 64.0);
            *slot = amp * s + noise;
        }
        self.tick_index = self.tick_index.wrapping_add(1);
    }
}

fn percentile(sorted: &[u64], q: usize) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    sorted[(sorted.len() - 1) * q / 100]
}

fn main() {
    let mut warmup: usize = 200;
    let mut ticks: usize = 5_000;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--warmup" => {
                if let Some(v) = args.next().and_then(|v| v.parse().ok()) {
                    warmup = v;
                }
            }
            "--ticks" => {
                if let Some(v) = args.next().and_then(|v| v.parse().ok()) {
                    ticks = v;
                }
            }
            _ => {}
        }
    }

    let mut analyzer = SpectrumAnalyzer::new(SAMPLE_RATE);
    let mut signal = Signal::new();
    let mut chunk = vec![0.0f32; PUSH_SAMPLES];
    debug_assert_eq!(FFT_SIZE, 2048);

    for _ in 0..warmup {
        signal.generate(&mut chunk);
        analyzer.push(&chunk);
        let _ = analyzer.tick();
    }

    let mut durations_ns: Vec<u64> = Vec::with_capacity(ticks);
    let mut trace: Vec<u8> = Vec::with_capacity(TRACE_TICKS * 4);
    let mut band_sums = [0u64; 4];
    let mut checksum: u32 = 2166136261;
    let mut total_ns: u64 = 0;

    for t in 0..ticks {
        signal.generate(&mut chunk);
        analyzer.push(&chunk);
        let start = Instant::now();
        let bands = analyzer.tick();
        let ns = start.elapsed().as_nanos() as u64;
        durations_ns.push(ns);
        total_ns = total_ns.saturating_add(ns);
        for (i, &b) in bands.iter().enumerate() {
            band_sums[i] += b as u64;
            if t < TRACE_TICKS {
                trace.push(b);
            }
            checksum ^= b as u32;
            checksum = checksum.wrapping_mul(16777619);
        }
    }

    let mut sorted = durations_ns.clone();
    sorted.sort_unstable();
    let total_ms = total_ns as f64 / 1_000_000.0;
    let mean_us = total_ns as f64 / ticks.max(1) as f64 / 1_000.0;
    let p50_us = percentile(&sorted, 50) as f64 / 1_000.0;
    let p95_us = percentile(&sorted, 95) as f64 / 1_000.0;
    let p99_us = percentile(&sorted, 99) as f64 / 1_000.0;
    let max_us = sorted.last().copied().unwrap_or(0) as f64 / 1_000.0;
    let ticks_per_sec = if total_ns > 0 {
        ticks as f64 * 1_000_000_000.0 / total_ns as f64
    } else {
        0.0
    };
    let trace_json: Vec<String> = trace.iter().map(|v| v.to_string()).collect();

    println!(
        "{{\"language\":\"rust\",\"ticks\":{},\"warmup\":{},\"total_ms\":{:.3},\"mean_us\":{:.3},\"p50_us\":{:.3},\"p95_us\":{:.3},\"p99_us\":{:.3},\"max_us\":{:.3},\"ticks_per_sec\":{:.1},\"checksum\":\"{:08x}\",\"band_sums\":[{},{},{},{}],\"trace\":[{}]}}",
        ticks,
        warmup,
        total_ms,
        mean_us,
        p50_us,
        p95_us,
        p99_us,
        max_us,
        ticks_per_sec,
        checksum,
        band_sums[0],
        band_sums[1],
        band_sums[2],
        band_sums[3],
        trace_json.join(",")
    );
}
