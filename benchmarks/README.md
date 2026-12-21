# Open Dock benchmarks

Latency and stability tests for the performance-critical parts of Open Dock.

## Same-file, cross-language benchmark: `spectrum.rs`

The workload is `src-tauri/src/providers/audio/spectrum.rs` — the 2048-point
radix-2 FFT + 4-band adaptive analyzer that runs at ~30 Hz while media plays
(`providers/media/levels.rs`). Every port implements the same algorithm and the
same deterministic workload:

- 48 kHz sample rate, 1600 samples pushed per tick (~33 ms of audio).
- Four triangle-wave tones (110 / 440 / 1760 / 6600 Hz) with an alternating
  loud/quiet envelope and a deterministic LCG noise floor.
- Integer phase accumulators and power-of-two scaling, so every language gets
  the same input samples.
- `tick()` is timed per call (nanoseconds); mean, p50, p95, p99 and max are
  reported, plus the FNV-1a checksum, band sums and the first 100 ticks as a
  trace for cross-language equivalence checks.

Implementations:

| Folder | Language / runtime | Notes |
|---|---|---|
| `spectrum/rust/bench.rs` | Rust | Includes the real app file with `#[path]` — no copy. Built twice: `-C opt-level=3` and `-C opt-level=s` (the app's release profile). |
| `spectrum/go/main.go` | Go | `float32` math to mirror Rust. |
| `spectrum/csharp/Bench.cs` | C# 5 (.NET Framework `csc.exe`) | `float` math to mirror Rust. |
| `spectrum/js/bench.mjs` | Node.js (V8) and Bun (JavaScriptCore) | Same file runs on both runtimes. Native `number` (double) math. |
| `spectrum/python/bench.py` | Python 3 (pure stdlib) | Not installed on the authoring machine; runner skips it when `python`/`python3` is missing. |
| `spectrum/rattle/bench.rt` | Rattle (research preview) | Source port only. Rattle targets x86-64 Linux and has no prebuilt compiler binary; it must be bootstrapped with Bazel first. Not built or run on Windows. |

### Run

```powershell
# Full run (native 20k ticks, JS 5k, Python 300)
node benchmarks/run.mjs
# or: npm run bench:languages

# Short smoke run
node benchmarks/run.mjs --quick
```

The runner compiles what is available into `benchmarks/.build/`, runs each
implementation with the same warmup (`100` ticks), validates the output shape,
compares each trace against Rust, prints a table, and writes
`benchmarks/results/latest.json` and `benchmarks/results/latest.md`.

### How to read the results

- `Mean µs/tick` is the cost of one `tick()` call. At 30 Hz the budget is
  **33 333 µs per tick**; `33 ms budget` shows how many times faster than
  real time the implementation runs.
- `Δ trace vs Rust` compares the first 100 measured ticks (400 band values,
  0–100 scale) against the Rust build of the real file. Rust/Go/C# use `f32`
  like the app; JavaScript and Python use double precision, so isolated ±1
  differences at rounding boundaries are expected. Large deltas or dominant
  band mismatches would mean a porting bug.
- Timer resolution: Windows `Instant`/`Stopwatch` tick at 100 ns, Node/Bun use
  `performance.now()` (sub-microsecond), Python uses `perf_counter_ns()`.

### Rattle

`spectrum/rattle/bench.rt` mirrors `spectrum.rs` in Rattle's Rust-like
surface syntax. It has no timing driver of its own because clock/stdio APIs
differ in Rattle's standard library. To benchmark it, build Rattle on an
x86-64 Linux machine per its README, wire the analyzer into a driver that
prints the same JSON fields as the other ports, and add the numbers to
`results/latest.md` with the exact toolchain commit.

## Stability tests

Edge cases for the spectrum analyzer live in `spectrum.rs` under `#[cfg(test)]`
(run with `cargo test --manifest-path src-tauri/Cargo.toml spectrum`): non-finite
samples, huge amplitudes, extreme sample rates (0, 1 Hz, 1 MHz), empty pushes,
silence decay and adaptive-range regression cases.
