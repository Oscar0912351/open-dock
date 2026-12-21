"""Python port of Open Dock's spectrum analyzer
(src-tauri/src/providers/audio/spectrum.rs). Same algorithm, same workload.

Pure standard library. Python is not installed on the benchmark machine this
was authored on; run it where Python 3 is available:

    python bench.py --warmup 50 --ticks 300
"""
import argparse
import json
import math
import time

FFT_SIZE = 2048
SAMPLE_RATE = 48000
PUSH_SAMPLES = 1600
TRACE_TICKS = 100
FREQS = [110, 440, 1760, 6600]
WEIGHTS = [0.375, 0.25, 0.125, 0.0625]
PHASE_START = [0, 0x40000000, 0x80000000, 0xC0000000]
BANDS = [(40.0, 160.0), (160.0, 630.0), (630.0, 2500.0), (2500.0, 10000.0)]

HANN = [0.5 - 0.5 * math.cos(2.0 * math.pi * i / FFT_SIZE) for i in range(FFT_SIZE)]


class AdaptiveRange:
    __slots__ = ("hi", "lo", "init")

    def __init__(self):
        self.hi = 0.0
        self.lo = 0.0
        self.init = False

    def level(self, db, floor_db):
        if not math.isfinite(db):
            return 0.0
        if not self.init:
            self.hi = db
            self.lo = db - 10.0
            self.init = True
        else:
            if db > self.hi:
                self.hi = db
            else:
                self.hi -= 0.08
            if db < self.lo:
                self.lo = max(self.lo - 0.5, db)
            else:
                self.lo += 0.08
        if self.hi - self.lo < 10.0:
            self.lo = self.hi - 10.0
        self.lo = max(self.lo, floor_db)
        if db <= self.lo:
            return 0.0
        return min(1.0, max(0.0, (db - self.lo) / (self.hi - self.lo)))


def fft_inplace(re, im):
    n = len(re)
    j = 0
    for i in range(1, n):
        bit = n >> 1
        while j & bit:
            j ^= bit
            bit >>= 1
        j |= bit
        if i < j:
            re[i], re[j] = re[j], re[i]
            im[i], im[j] = im[j], im[i]
    length = 2
    while length <= n:
        ang = -2.0 * math.pi / length
        w_re = math.cos(ang)
        w_im = math.sin(ang)
        half = length >> 1
        for start in range(0, n, length):
            cur_re = 1.0
            cur_im = 0.0
            for k in range(half):
                a = start + k
                b = a + half
                t_re = re[b] * cur_re - im[b] * cur_im
                t_im = re[b] * cur_im + im[b] * cur_re
                re[b] = re[a] - t_re
                im[b] = im[a] - t_im
                re[a] += t_re
                im[a] += t_im
                next_re = cur_re * w_re - cur_im * w_im
                cur_im = cur_re * w_im + cur_im * w_re
                cur_re = next_re
        length <<= 1


class SpectrumAnalyzer:
    def __init__(self, sample_rate):
        self.sample_rate = max(1, sample_rate)
        self.ring = [0.0] * FFT_SIZE
        self.pos = 0
        self.ranges = [AdaptiveRange() for _ in range(4)]
        self.out = [0.0] * 4

    def push(self, mono):
        ring = self.ring
        pos = self.pos
        for sample in mono:
            ring[pos] = sample if math.isfinite(sample) else 0.0
            pos = (pos + 1) % FFT_SIZE
        self.pos = pos

    def tick(self):
        ring = self.ring
        pos = self.pos
        samples = ring[pos:] + ring[:pos]
        rms_acc = 0.0
        for s in samples:
            rms_acc += s * s
        if math.sqrt(rms_acc / FFT_SIZE) < 1e-4:
            result = [0, 0, 0, 0]
            for b in range(4):
                self.out[b] *= 0.82
                result[b] = min(100, max(0, round(self.out[b] * 100.0)))
            return result

        re = [samples[i] * HANN[i] for i in range(FFT_SIZE)]
        im = [0.0] * FFT_SIZE
        fft_inplace(re, im)

        max_hi = max(r.hi for r in self.ranges)
        floor_db = max_hi - 48.0
        target = [0.0] * 4
        nyquist_bin = FFT_SIZE // 2
        for band, (lo, hi) in enumerate(BANDS):
            k_lo = min(nyquist_bin, math.ceil(lo * FFT_SIZE / self.sample_rate))
            k_hi = min(nyquist_bin, math.ceil(hi * FFT_SIZE / self.sample_rate))
            if k_hi <= k_lo:
                k_hi = min(nyquist_bin, k_lo + 1)
            power = 0.0
            for k in range(k_lo, k_hi):
                power += re[k] * re[k] + im[k] * im[k]
            power /= max(1, k_hi - k_lo)
            power /= float(FFT_SIZE * FFT_SIZE)
            db = 10.0 * math.log10(power + 1e-12)
            target[band] = self.ranges[band].level(db, floor_db)

        result = [0, 0, 0, 0]
        for b in range(4):
            self.out[b] = max(target[b], self.out[b] * 0.82)
            result[b] = min(100, max(0, round(self.out[b] * 100.0)))
        return result


def tri(phase):
    x = phase >> 16
    v = x if x < 32768 else 65535 - x
    return (2 * v - 32768) / 32768.0


class Signal:
    def __init__(self):
        self.phases = list(PHASE_START)
        self.inc = [((f << 32) // SAMPLE_RATE) & 0xFFFFFFFF for f in FREQS]
        self.lcg = 0x12345678
        self.tick_index = 0

    def generate(self, out):
        amp = 1.0 if (self.tick_index // 40) % 2 == 0 else 0.25
        phases = self.phases
        inc = self.inc
        for i in range(len(out)):
            s = 0.0
            for k in range(4):
                phases[k] = (phases[k] + inc[k]) & 0xFFFFFFFF
                s += WEIGHTS[k] * tri(phases[k])
            self.lcg = (self.lcg * 1664525 + 1013904223) & 0xFFFFFFFF
            noise = (((self.lcg >> 8) / 8388608.0) - 1.0) * (1.0 / 64.0)
            out[i] = amp * s + noise
        self.tick_index += 1


def percentile(sorted_ns, q):
    if not sorted_ns:
        return 0
    return sorted_ns[(len(sorted_ns) - 1) * q // 100]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--warmup", type=int, default=50)
    parser.add_argument("--ticks", type=int, default=300)
    args = parser.parse_args()

    analyzer = SpectrumAnalyzer(SAMPLE_RATE)
    signal = Signal()
    chunk = [0.0] * PUSH_SAMPLES

    for _ in range(args.warmup):
        signal.generate(chunk)
        analyzer.push(chunk)
        analyzer.tick()

    durations = []
    trace = []
    band_sums = [0, 0, 0, 0]
    checksum = 2166136261
    total_ns = 0

    for t in range(args.ticks):
        signal.generate(chunk)
        analyzer.push(chunk)
        start = time.perf_counter_ns()
        bands = analyzer.tick()
        ns = time.perf_counter_ns() - start
        durations.append(ns)
        total_ns += ns
        for b in range(4):
            band_sums[b] += bands[b]
            if t < TRACE_TICKS:
                trace.append(bands[b])
            checksum = ((checksum ^ bands[b]) * 16777619) & 0xFFFFFFFF

    sorted_ns = sorted(durations)
    denom = max(1, args.ticks)
    result = {
        "language": "python",
        "ticks": args.ticks,
        "warmup": args.warmup,
        "total_ms": total_ns / 1e6,
        "mean_us": total_ns / denom / 1e3,
        "p50_us": percentile(sorted_ns, 50) / 1e3,
        "p95_us": percentile(sorted_ns, 95) / 1e3,
        "p99_us": percentile(sorted_ns, 99) / 1e3,
        "max_us": sorted_ns[-1] / 1e3,
        "ticks_per_sec": (args.ticks * 1e9 / total_ns) if total_ns > 0 else 0.0,
        "checksum": format(checksum, "08x"),
        "band_sums": band_sums,
        "trace": trace,
    }
    print(json.dumps(result))


if __name__ == "__main__":
    main()
