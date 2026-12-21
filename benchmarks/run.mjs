// Cross-language benchmark runner for Open Dock's spectrum analyzer.
// Compiles and runs the same workload in every available language/runtime,
// checks that the measured output matches the Rust implementation, and prints
// a latency table. Results are written to benchmarks/results/latest.{json,md}.
//
// Usage: node benchmarks/run.mjs [--quick]

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import os from "node:os";

const ROOT = dirname(fileURLToPath(import.meta.url));
const BUILD_DIR = join(ROOT, ".build");
const RESULTS_DIR = join(ROOT, "results");
const QUICK = process.argv.includes("--quick");

mkdirSync(BUILD_DIR, { recursive: true });
mkdirSync(RESULTS_DIR, { recursive: true });

const WARMUP = QUICK ? 40 : 100;
const TICKS_NATIVE = QUICK ? 3_000 : 20_000;
const TICKS_JS = QUICK ? 1_000 : 5_000;
const TICKS_PYTHON = QUICK ? 120 : 300;

function runProcess(command, args, { cwd = ROOT, timeout = 180_000 } = {}) {
  const res = spawnSync(command, args, {
    cwd,
    encoding: "utf8",
    timeout,
    maxBuffer: 16 * 1024 * 1024,
  });
  return {
    ok: res.status === 0 && !res.error,
    status: res.status,
    stdout: res.stdout ?? "",
    stderr: res.stderr ?? "",
    error: res.error ? String(res.error.message ?? res.error) : null,
  };
}

function hasCommand(command, args) {
  const res = runProcess(command, args, { timeout: 15_000 });
  if (res.error) return false;
  const text = `${res.stdout}\n${res.stderr}`;
  if (command === "python") return res.status === 0 && /Python 3\./i.test(text);
  return res.status === 0;
}

function parseBenchJson(stdout) {
  const lines = stdout
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  for (let i = lines.length - 1; i >= 0; i--) {
    if (!lines[i].startsWith("{")) continue;
    try {
      return JSON.parse(lines[i]);
    } catch {
      // Keep looking for the JSON line.
    }
  }
  throw new Error(`No JSON object in output: ${stdout.slice(0, 500)}`);
}

function validateResult(raw, expectedTicks) {
  const numeric = [
    "total_ms",
    "mean_us",
    "p50_us",
    "p95_us",
    "p99_us",
    "max_us",
    "ticks_per_sec",
  ];
  for (const key of numeric) {
    if (typeof raw[key] !== "number" || !Number.isFinite(raw[key])) {
      throw new Error(`Invalid field ${key}: ${raw[key]}`);
    }
  }
  if (raw.ticks !== expectedTicks) {
    throw new Error(`Expected ${expectedTicks} ticks, got ${raw.ticks}`);
  }
  if (!/^[0-9a-f]{8}$/.test(String(raw.checksum))) {
    throw new Error(`Invalid checksum: ${raw.checksum}`);
  }
  if (!Array.isArray(raw.band_sums) || raw.band_sums.length !== 4) {
    throw new Error("Invalid band_sums");
  }
  if (!Array.isArray(raw.trace) || raw.trace.length !== 400) {
    throw new Error(`Expected 400 trace values, got ${raw.trace?.length}`);
  }
  for (const value of raw.trace) {
    if (!Number.isInteger(value) || value < 0 || value > 100) {
      throw new Error(`Trace value out of range: ${value}`);
    }
  }
}

const cscCandidates = [
  join(process.env.WINDIR ?? "C:/Windows", "Microsoft.NET/Framework64/v4.0.30319/csc.exe"),
  join(process.env.WINDIR ?? "C:/Windows", "Microsoft.NET/Framework/v4.0.30319/csc.exe"),
];
const cscPath = cscCandidates.find((candidate) => existsSync(candidate));

const implementations = [
  {
    id: "rust-o3",
    language: "rust",
    label: "Rust (rustc -C opt-level=3)",
    ticks: TICKS_NATIVE,
    prepare: () => {
      const out = join(BUILD_DIR, process.platform === "win32" ? "rust_o3.exe" : "rust_o3");
      const res = runProcess("rustc", [
        "--edition",
        "2021",
        "-C",
        "opt-level=3",
        "-o",
        out,
        join(ROOT, "spectrum/rust/bench.rs"),
      ]);
      if (!res.ok) throw new Error(`rustc failed:\n${res.stderr || res.stdout}`);
      return { command: out, args: [] };
    },
  },
  {
    id: "rust-os",
    language: "rust",
    label: "Rust (opt-level=s, app release profile)",
    ticks: TICKS_NATIVE,
    prepare: () => {
      const out = join(BUILD_DIR, process.platform === "win32" ? "rust_os.exe" : "rust_os");
      const res = runProcess("rustc", [
        "--edition",
        "2021",
        "-C",
        "opt-level=s",
        "-C",
        "lto=thin",
        "-o",
        out,
        join(ROOT, "spectrum/rust/bench.rs"),
      ]);
      if (!res.ok) throw new Error(`rustc failed:\n${res.stderr || res.stdout}`);
      return { command: out, args: [] };
    },
  },
  {
    id: "go",
    language: "go",
    label: "Go",
    ticks: TICKS_NATIVE,
    prepare: () => {
      const out = join(BUILD_DIR, process.platform === "win32" ? "go_bench.exe" : "go_bench");
      const res = runProcess(
        "go",
        ["build", "-o", out, "."],
        { cwd: join(ROOT, "spectrum/go") },
      );
      if (!res.ok) throw new Error(`go build failed:\n${res.stderr || res.stdout}`);
      return { command: out, args: [] };
    },
  },
  {
    id: "csharp",
    language: "csharp",
    label: "C# (.NET Framework csc -optimize+)",
    ticks: TICKS_NATIVE,
    skipped: () =>
      cscPath ? null : "csc.exe (.NET Framework) not found",
    prepare: () => {
      const out = join(BUILD_DIR, process.platform === "win32" ? "csharp_bench.exe" : "csharp_bench");
      const res = runProcess(cscPath, [
        "/nologo",
        "/optimize+",
        "/r:System.dll",
        `/out:${out}`,
        join(ROOT, "spectrum/csharp/Bench.cs"),
      ]);
      if (!res.ok) throw new Error(`csc failed:\n${res.stdout}\n${res.stderr}`);
      return { command: out, args: [] };
    },
  },
  {
    id: "node",
    language: "javascript",
    label: "JavaScript (Node.js / V8)",
    ticks: TICKS_JS,
    skipped: () => (hasCommand("node", ["--version"]) ? null : "node not found"),
    prepare: () => ({
      command: "node",
      args: [join(ROOT, "spectrum/js/bench.mjs")],
    }),
  },
  {
    id: "bun",
    language: "javascript",
    label: "JavaScript (Bun / JavaScriptCore)",
    ticks: TICKS_JS,
    skipped: () => (hasCommand("bun", ["--version"]) ? null : "bun not found"),
    prepare: () => ({
      command: "bun",
      args: [join(ROOT, "spectrum/js/bench.mjs")],
    }),
  },
  {
    id: "python",
    language: "python",
    label: "Python 3 (pure stdlib)",
    ticks: TICKS_PYTHON,
    skipped: () =>
      hasCommand("python", ["--version"]) || hasCommand("python3", ["--version"])
        ? null
        : "Python 3 not installed on this machine",
    prepare: () => {
      const command = hasCommand("python", ["--version"]) ? "python" : "python3";
      return { command, args: [join(ROOT, "spectrum/python/bench.py")] };
    },
  },
  {
    id: "rattle",
    language: "rattle",
    label: "Rattle (research preview, x86-64 Linux only)",
    ticks: TICKS_NATIVE,
    skipped: () =>
      "Rattle compiler is not installed; it targets x86-64 Linux and has no prebuilt compiler binary. Source port: spectrum/rattle/bench.rt",
    prepare: () => null,
  },
];

const results = [];
const skipped = [];

for (const impl of implementations) {
  const skipReason = impl.skipped?.();
  if (skipReason) {
    skipped.push({ id: impl.id, language: impl.language, label: impl.label, reason: skipReason });
    console.log(`skip  ${impl.label}: ${skipReason}`);
    continue;
  }
  const startedAt = Date.now();
  try {
    const prepared = impl.prepare();
    const res = runProcess(prepared.command, [
      ...prepared.args,
      "--warmup",
      String(WARMUP),
      "--ticks",
      String(impl.ticks),
    ]);
    if (!res.ok) {
      throw new Error(
        `exit ${res.status}${res.error ? ` (${res.error})` : ""}\n${res.stderr || res.stdout}`,
      );
    }
    const raw = parseBenchJson(res.stdout);
    validateResult(raw, impl.ticks);
    results.push({
      id: impl.id,
      language: impl.language,
      label: impl.label,
      ...raw,
      wall_ms: Date.now() - startedAt,
    });
    console.log(
      `ok    ${impl.label}: mean ${raw.mean_us.toFixed(2)} µs/tick, p95 ${raw.p95_us.toFixed(2)} µs`,
    );
  } catch (err) {
    const message = String(err?.message ?? err);
    results.push({
      id: impl.id,
      language: impl.language,
      label: impl.label,
      status: "failed",
      error: message,
    });
    console.log(`FAIL  ${impl.label}: ${message.split("\n")[0]}`);
  }
}

const okResults = results.filter((r) => r.status !== "failed");
const reference = okResults.find((r) => r.id === "rust-o3") ?? okResults[0] ?? null;

function compareToReference(result) {
  if (!reference || result === reference) {
    return { max_trace_delta: 0, trace_within_1_pct: 100, dominant_band_mismatches: 0 };
  }
  let maxDelta = 0;
  let within1 = 0;
  let dominantMismatch = 0;
  for (let i = 0; i < result.trace.length; i++) {
    const delta = Math.abs(result.trace[i] - reference.trace[i]);
    if (delta > maxDelta) maxDelta = delta;
    if (delta <= 1) within1++;
  }
  for (let t = 0; t < result.trace.length; t += 4) {
    const pick = (arr) => {
      let best = 0;
      for (let b = 1; b < 4; b++) if (arr[t + b] > arr[t + best]) best = b;
      return best;
    };
    if (pick(result.trace) !== pick(reference.trace)) dominantMismatch++;
  }
  return {
    max_trace_delta: maxDelta,
    trace_within_1_pct: (within1 / result.trace.length) * 100,
    dominant_band_mismatches: dominantMismatch,
  };
}

for (const result of okResults) {
  result.comparison = compareToReference(result);
}

const fmt = (value, digits = 2) => value.toFixed(digits);
const sorted = [...okResults].sort((a, b) => a.mean_us - b.mean_us);

const tableRows = sorted.map((r) => {
  const headroom = 33_333.33 / r.mean_us;
  return {
    Implementation: r.label,
    Ticks: r.ticks,
    "Mean µs/tick": fmt(r.mean_us),
    "p50 µs": fmt(r.p50_us),
    "p95 µs": fmt(r.p95_us),
    "p99 µs": fmt(r.p99_us),
    "Max µs": fmt(r.max_us, 1),
    "Ticks/s": Math.round(r.ticks_per_sec).toLocaleString("en-US"),
    "33 ms budget": `${headroom >= 100 ? Math.round(headroom) : headroom.toFixed(1)}x`,
    "Δ trace vs Rust": `${r.comparison.max_trace_delta} (${fmt(r.comparison.trace_within_1_pct, 1)}% ≤1)`,
  };
});

const columns = [
  "Implementation",
  "Ticks",
  "Mean µs/tick",
  "p50 µs",
  "p95 µs",
  "p99 µs",
  "Max µs",
  "Ticks/s",
  "33 ms budget",
  "Δ trace vs Rust",
];
const widths = columns.map((col) =>
  Math.max(col.length, ...tableRows.map((row) => String(row[col]).length)),
);
const pad = (text, width, right) =>
  right ? String(text).padStart(width) : String(text).padEnd(width);
const header = columns
  .map((col, i) => pad(col, widths[i], i > 0))
  .join(" | ");
const divider = widths.map((w) => "-".repeat(w)).join("-|-");
const lines = tableRows.map((row) =>
  columns.map((col, i) => pad(row[col], widths[i], i > 0)).join(" | "),
);

const machine = {
  cpu: os.cpus()[0]?.model?.trim() ?? "unknown",
  logical_cpus: os.cpus().length,
  platform: `${os.platform()} ${os.release()} ${os.arch()}`,
  node: process.version,
};

console.log("");
console.log(header);
console.log(divider);
for (const line of lines) console.log(line);
if (skipped.length > 0) {
  console.log("");
  for (const item of skipped) console.log(`skipped: ${item.label} — ${item.reason}`);
}

const payload = {
  generated_at: new Date().toISOString(),
  quick: QUICK,
  warmup_ticks: WARMUP,
  machine,
  reference: reference?.id ?? null,
  results: results.map(({ trace, ...rest }) => rest),
  skipped,
};
writeFileSync(join(RESULTS_DIR, "latest.json"), `${JSON.stringify(payload, null, 2)}\n`);

const markdown = [
  "# Spectrum analyzer — cross-language benchmark",
  "",
  `Generated: ${payload.generated_at}`,
  `Machine: ${machine.cpu}, ${machine.logical_cpus} logical CPUs, ${machine.platform}`,
  `Workload: ${WARMUP} warmup ticks, 1600 samples (~33 ms at 48 kHz) pushed per tick, 4-band FFT tick() timed.`,
  `Reference: ${reference?.label ?? "none"}. Δ trace = largest per-band difference vs Rust in the first 100 measured ticks (400 values, 0–100 scale).`,
  "",
  `| ${columns.join(" | ")} |`,
  `| ${columns.map((_, i) => (i === 0 ? "---" : "---:")).join(" | ")} |`,
  ...tableRows.map((row) => `| ${columns.map((col) => row[col]).join(" | ")} |`),
  "",
  ...(skipped.length
    ? ["## Skipped", "", ...skipped.map((s) => `- **${s.label}**: ${s.reason}`), ""]
    : []),
  "Precision note: Rust, Go and C# mirror the app's `f32` math. JavaScript and Python use native double-precision numbers, so their band values can differ slightly at rounding boundaries.",
  "",
];
writeFileSync(join(RESULTS_DIR, "latest.md"), markdown.join("\n"));

console.log("");
console.log(`Wrote ${join("benchmarks", "results", "latest.json")} and latest.md`);

const failed = results.filter((r) => r.status === "failed");
if (failed.length > 0) process.exitCode = 1;
