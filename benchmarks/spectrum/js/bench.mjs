// JavaScript port of Open Dock's spectrum analyzer
// (src-tauri/src/providers/audio/spectrum.rs). Runs on Node.js and Bun.

const FFT_SIZE = 2048;
const SAMPLE_RATE = 48000;
const PUSH_SAMPLES = 1600;
const TRACE_TICKS = 100;
const FREQS = [110, 440, 1760, 6600];
const WEIGHTS = [0.375, 0.25, 0.125, 0.0625];
const PHASE_START = [0, 0x40000000, 0x80000000, 0xc0000000];
const BANDS = [[40, 160], [160, 630], [630, 2500], [2500, 10000]];

const MIN_SPAN_DB = 10.0;
const HI_DECAY = 0.08;
const LO_RISE = 0.08;
const LO_FALL_MAX = 0.5;
const FLOOR_BELOW_MAX_DB = 48.0;
const SILENCE_RMS = 1e-4;

const HANN = new Float64Array(FFT_SIZE);
for (let i = 0; i < FFT_SIZE; i++) {
  HANN[i] = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / FFT_SIZE);
}

class AdaptiveRange {
  constructor() {
    this.hi = 0;
    this.lo = 0;
    this.init = false;
  }

  level(db, floorDb) {
    if (!Number.isFinite(db)) return 0;
    if (!this.init) {
      this.hi = db;
      this.lo = db - MIN_SPAN_DB;
      this.init = true;
    } else {
      if (db > this.hi) this.hi = db;
      else this.hi -= HI_DECAY;
      if (db < this.lo) this.lo = Math.max(this.lo - LO_FALL_MAX, db);
      else this.lo += LO_RISE;
    }
    if (this.hi - this.lo < MIN_SPAN_DB) this.lo = this.hi - MIN_SPAN_DB;
    this.lo = Math.max(this.lo, floorDb);
    if (db <= this.lo) return 0;
    return Math.min(1, Math.max(0, (db - this.lo) / (this.hi - this.lo)));
  }
}

function fftInPlace(re, im) {
  const n = re.length;
  let j = 0;
  for (let i = 1; i < n; i++) {
    let bit = n >> 1;
    while ((j & bit) !== 0) {
      j ^= bit;
      bit >>= 1;
    }
    j |= bit;
    if (i < j) {
      const tr = re[i]; re[i] = re[j]; re[j] = tr;
      const ti = im[i]; im[i] = im[j]; im[j] = ti;
    }
  }
  for (let len = 2; len <= n; len *= 2) {
    const ang = (-2 * Math.PI) / len;
    const wRe = Math.cos(ang);
    const wIm = Math.sin(ang);
    const half = len >> 1;
    for (let start = 0; start < n; start += len) {
      let curRe = 1;
      let curIm = 0;
      for (let k = 0; k < half; k++) {
        const a = start + k;
        const b = a + half;
        const tRe = re[b] * curRe - im[b] * curIm;
        const tIm = re[b] * curIm + im[b] * curRe;
        re[b] = re[a] - tRe;
        im[b] = im[a] - tIm;
        re[a] += tRe;
        im[a] += tIm;
        const nextRe = curRe * wRe - curIm * wIm;
        curIm = curRe * wIm + curIm * wRe;
        curRe = nextRe;
      }
    }
  }
}

class SpectrumAnalyzer {
  constructor(sampleRate) {
    this.sampleRate = Math.max(1, sampleRate);
    this.ring = new Float64Array(FFT_SIZE);
    this.pos = 0;
    this.ranges = [new AdaptiveRange(), new AdaptiveRange(), new AdaptiveRange(), new AdaptiveRange()];
    this.out = new Float64Array(4);
    this.re = new Float64Array(FFT_SIZE);
    this.im = new Float64Array(FFT_SIZE);
  }

  push(mono) {
    for (let i = 0; i < mono.length; i++) {
      const s = Number.isFinite(mono[i]) ? mono[i] : 0;
      this.ring[this.pos] = s;
      this.pos = (this.pos + 1) % FFT_SIZE;
    }
  }

  tick() {
    const ring = this.ring;
    const re = this.re;
    const im = this.im;
    let rmsAcc = 0;
    for (let i = 0; i < FFT_SIZE; i++) {
      const idx = (this.pos + i) % FFT_SIZE;
      const s = ring[idx];
      rmsAcc += s * s;
    }
    if (Math.sqrt(rmsAcc / FFT_SIZE) < SILENCE_RMS) {
      const result = [0, 0, 0, 0];
      for (let b = 0; b < 4; b++) {
        this.out[b] *= 0.82;
        result[b] = Math.min(100, Math.max(0, Math.round(this.out[b] * 100)));
      }
      return result;
    }

    // Match the Rust ring split: tail = [pos..N), head = [0..pos), windowed.
    for (let i = 0; i < FFT_SIZE; i++) {
      const idx = (this.pos + i) % FFT_SIZE;
      re[i] = ring[idx] * HANN[i];
      im[i] = 0;
    }
    fftInPlace(re, im);

    let maxHi = -Infinity;
    for (let b = 0; b < 4; b++) maxHi = Math.max(maxHi, this.ranges[b].hi);
    const floorDb = maxHi - FLOOR_BELOW_MAX_DB;

    const target = [0, 0, 0, 0];
    const nyquistBin = FFT_SIZE >> 1;
    for (let band = 0; band < 4; band++) {
      let kLo = Math.min(nyquistBin, Math.ceil((BANDS[band][0] * FFT_SIZE) / this.sampleRate));
      let kHi = Math.min(nyquistBin, Math.ceil((BANDS[band][1] * FFT_SIZE) / this.sampleRate));
      if (kHi <= kLo) {
        kHi = Math.min(nyquistBin, kLo + 1);
      }
      let power = 0;
      for (let k = kLo; k < kHi; k++) power += re[k] * re[k] + im[k] * im[k];
      power /= Math.max(1, kHi - kLo);
      power /= FFT_SIZE * FFT_SIZE;
      const db = 10 * Math.log10(power + 1e-12);
      target[band] = this.ranges[band].level(db, floorDb);
    }

    const result = [0, 0, 0, 0];
    for (let b = 0; b < 4; b++) {
      this.out[b] = Math.max(target[b], this.out[b] * 0.82);
      result[b] = Math.min(100, Math.max(0, Math.round(this.out[b] * 100)));
    }
    return result;
  }
}

function tri(phase) {
  const x = phase >>> 16;
  const v = x < 32768 ? x : 65535 - x;
  return (2 * v - 32768) / 32768;
}

class Signal {
  constructor() {
    this.phases = PHASE_START.slice();
    this.inc = FREQS.map((f) => Math.floor((f * 4294967296) / SAMPLE_RATE) >>> 0);
    this.lcg = 0x12345678;
    this.tickIndex = 0;
  }

  generate(out) {
    const amp = Math.floor(this.tickIndex / 40) % 2 === 0 ? 1.0 : 0.25;
    for (let i = 0; i < out.length; i++) {
      let s = 0;
      for (let k = 0; k < 4; k++) {
        this.phases[k] = (this.phases[k] + this.inc[k]) >>> 0;
        s += WEIGHTS[k] * tri(this.phases[k]);
      }
      this.lcg = (Math.imul(this.lcg, 1664525) + 1013904223) >>> 0;
      const noise = (((this.lcg >>> 8) / 8388608) - 1) * (1 / 64);
      out[i] = amp * s + noise;
    }
    this.tickIndex++;
  }
}

function percentile(sorted, q) {
  if (sorted.length === 0) return 0;
  return sorted[Math.floor(((sorted.length - 1) * q) / 100)];
}

function parseArgs(argv) {
  let warmup = 200;
  let ticks = 5000;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--warmup" && argv[i + 1]) warmup = Number(argv[++i]);
    else if (argv[i] === "--ticks" && argv[i + 1]) ticks = Number(argv[++i]);
  }
  return { warmup, ticks };
}

const { warmup, ticks } = parseArgs(process.argv.slice(2));
const analyzer = new SpectrumAnalyzer(SAMPLE_RATE);
const signal = new Signal();
const chunk = new Float64Array(PUSH_SAMPLES);

for (let i = 0; i < warmup; i++) {
  signal.generate(chunk);
  analyzer.push(chunk);
  analyzer.tick();
}

const durations = new Float64Array(ticks);
const trace = [];
const bandSums = [0, 0, 0, 0];
let checksum = 2166136261;
let totalNs = 0;

for (let t = 0; t < ticks; t++) {
  signal.generate(chunk);
  analyzer.push(chunk);
  const t0 = performance.now();
  const bands = analyzer.tick();
  const dt = (performance.now() - t0) * 1e6;
  const ns = Math.round(dt);
  durations[t] = ns;
  totalNs += ns;
  for (let b = 0; b < 4; b++) {
    bandSums[b] += bands[b];
    if (t < TRACE_TICKS) trace.push(bands[b]);
    checksum = Math.imul(checksum ^ bands[b], 16777619) >>> 0;
  }
}

const sorted = Array.from(durations).sort((a, b) => a - b);
const denom = Math.max(1, ticks);
const result = {
  language: "javascript",
  ticks,
  warmup,
  total_ms: totalNs / 1e6,
  mean_us: totalNs / denom / 1e3,
  p50_us: percentile(sorted, 50) / 1e3,
  p95_us: percentile(sorted, 95) / 1e3,
  p99_us: percentile(sorted, 99) / 1e3,
  max_us: sorted[sorted.length - 1] / 1e3,
  ticks_per_sec: totalNs > 0 ? (ticks * 1e9) / totalNs : 0,
  checksum: checksum.toString(16).padStart(8, "0"),
  band_sums: bandSums,
  trace,
};
console.log(JSON.stringify(result));
