# Spectrum analyzer — cross-language benchmark

Generated: 2026-12-21T18:56:10.856Z
Machine: AMD Ryzen 7 7700X 8-Core Processor, 16 logical CPUs, win32 10.0.26300 x64
Workload: 100 warmup ticks, 1600 samples (~33 ms at 48 kHz) pushed per tick, 4-band FFT tick() timed.
Reference: Rust (rustc -C opt-level=3). Δ trace = largest per-band difference vs Rust in the first 100 measured ticks (400 values, 0–100 scale).

| Implementation | Ticks | Mean µs/tick | p50 µs | p95 µs | p99 µs | Max µs | Ticks/s | 33 ms budget | Δ trace vs Rust |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Rust (opt-level=s, app release profile) | 20000 | 22.68 | 21.70 | 29.80 | 34.80 | 163.4 | 44,094 | 1470x | 0 (100.0% ≤1) |
| Rust (rustc -C opt-level=3) | 20000 | 23.05 | 21.90 | 29.10 | 32.10 | 117.4 | 43,383 | 1446x | 0 (100.0% ≤1) |
| Go | 20000 | 23.41 | 21.70 | 32.40 | 39.10 | 439.0 | 42,723 | 1424x | 0 (100.0% ≤1) |
| JavaScript (Bun / JavaScriptCore) | 5000 | 27.81 | 24.50 | 40.10 | 58.10 | 230.3 | 35,959 | 1199x | 0 (100.0% ≤1) |
| C# (.NET Framework csc -optimize+) | 20000 | 28.07 | 24.70 | 43.00 | 47.20 | 1847.1 | 35,628 | 1188x | 0 (100.0% ≤1) |
| JavaScript (Node.js / V8) | 5000 | 29.07 | 26.50 | 41.50 | 51.30 | 165.1 | 34,398 | 1147x | 0 (100.0% ≤1) |

## Skipped

- **Python 3 (pure stdlib)**: Python 3 not installed on this machine
- **Rattle (research preview, x86-64 Linux only)**: Rattle compiler is not installed; it targets x86-64 Linux and has no prebuilt compiler binary. Source port: spectrum/rattle/bench.rt

Precision note: Rust, Go and C# mirror the app's `f32` math. JavaScript and Python use native double-precision numbers, so their band values can differ slightly at rounding boundaries.
