// C# port of Open Dock's spectrum analyzer
// (src-tauri/src/providers/audio/spectrum.rs). Written for C# 5 (csc.exe).
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Text;
using System.Threading;

namespace OpenDockBench
{
    sealed class AdaptiveRange
    {
        public float hi;
        public float lo;
        public bool init;

        public float Level(float db, float floorDb)
        {
            if (float.IsNaN(db) || float.IsInfinity(db)) return 0f;
            if (!init)
            {
                hi = db;
                lo = db - 10f;
                init = true;
            }
            else
            {
                if (db > hi) hi = db;
                else hi -= 0.08f;
                if (db < lo) lo = Math.Max(lo - 0.5f, db);
                else lo += 0.08f;
            }
            if (hi - lo < 10f) lo = hi - 10f;
            lo = Math.Max(lo, floorDb);
            if (db <= lo) return 0f;
            float v = (db - lo) / (hi - lo);
            if (v < 0f) return 0f;
            if (v > 1f) return 1f;
            return v;
        }
    }

    sealed class SpectrumAnalyzer
    {
        const int FFT = 2048;
        static readonly float[] Hann = BuildHann();

        readonly int sampleRate;
        readonly float[] ring = new float[FFT];
        readonly float[] re = new float[FFT];
        readonly float[] im = new float[FFT];
        readonly AdaptiveRange[] ranges = new AdaptiveRange[4];
        readonly float[] output = new float[4];
        int pos;

        static float[] BuildHann()
        {
            float[] w = new float[FFT];
            for (int i = 0; i < FFT; i++)
                w[i] = (float)(0.5 - 0.5 * Math.Cos(2.0 * Math.PI * i / FFT));
            return w;
        }

        public SpectrumAnalyzer(int rate)
        {
            sampleRate = Math.Max(1, rate);
            for (int i = 0; i < 4; i++) ranges[i] = new AdaptiveRange();
        }

        public void Push(float[] mono)
        {
            for (int i = 0; i < mono.Length; i++)
            {
                float s = float.IsNaN(mono[i]) || float.IsInfinity(mono[i]) ? 0f : mono[i];
                ring[pos] = s;
                pos = (pos + 1) % FFT;
            }
        }

        static void Fft(float[] re, float[] im)
        {
            int n = re.Length;
            int j = 0;
            for (int i = 1; i < n; i++)
            {
                int bit = n >> 1;
                while ((j & bit) != 0) { j ^= bit; bit >>= 1; }
                j |= bit;
                if (i < j)
                {
                    float tr = re[i]; re[i] = re[j]; re[j] = tr;
                    float ti = im[i]; im[i] = im[j]; im[j] = ti;
                }
            }
            for (int len = 2; len <= n; len *= 2)
            {
                double ang = -2.0 * Math.PI / len;
                float wRe = (float)Math.Cos(ang);
                float wIm = (float)Math.Sin(ang);
                int half = len / 2;
                for (int start = 0; start < n; start += len)
                {
                    float curRe = 1f;
                    float curIm = 0f;
                    for (int k = 0; k < half; k++)
                    {
                        int a = start + k;
                        int b = a + half;
                        float tRe = re[b] * curRe - im[b] * curIm;
                        float tIm = re[b] * curIm + im[b] * curRe;
                        re[b] = re[a] - tRe;
                        im[b] = im[a] - tIm;
                        re[a] += tRe;
                        im[a] += tIm;
                        float nextRe = curRe * wRe - curIm * wIm;
                        curIm = curRe * wIm + curIm * wRe;
                        curRe = nextRe;
                    }
                }
            }
        }

        static byte ClampByte(float v)
        {
            float scaled = (float)Math.Round(v * 100.0);
            if (scaled < 0f) return 0;
            if (scaled > 100f) return 100;
            return (byte)scaled;
        }

        public byte[] Tick()
        {
            float rmsAcc = 0f;
            for (int i = 0; i < FFT; i++)
            {
                float s = ring[(pos + i) % FFT];
                rmsAcc += s * s;
            }
            float rms = (float)Math.Sqrt(rmsAcc / FFT);
            byte[] result = new byte[4];
            if (rms < 1e-4f)
            {
                for (int b = 0; b < 4; b++)
                {
                    output[b] *= 0.82f;
                    result[b] = ClampByte(output[b]);
                }
                return result;
            }

            for (int i = 0; i < FFT; i++)
            {
                re[i] = ring[(pos + i) % FFT] * Hann[i];
                im[i] = 0f;
            }
            Fft(re, im);

            float maxHi = float.NegativeInfinity;
            for (int b = 0; b < 4; b++) maxHi = Math.Max(maxHi, ranges[b].hi);
            float floorDb = maxHi - 48f;

            float[] target = new float[4];
            int nyquistBin = FFT / 2;
            int[] loHz = { 40, 160, 630, 2500 };
            int[] hiHz = { 160, 630, 2500, 10000 };
            for (int band = 0; band < 4; band++)
            {
                int kLo = Math.Min(nyquistBin, (int)Math.Ceiling(loHz[band] * (float)FFT / sampleRate));
                int kHi = Math.Min(nyquistBin, (int)Math.Ceiling(hiHz[band] * (float)FFT / sampleRate));
                if (kHi <= kLo) kHi = Math.Min(nyquistBin, kLo + 1);
                float power = 0f;
                for (int k = kLo; k < kHi; k++) power += re[k] * re[k] + im[k] * im[k];
                power /= Math.Max(1, kHi - kLo);
                power /= FFT * FFT;
                float db = (float)(10.0 * Math.Log10(power + 1e-12));
                target[band] = ranges[band].Level(db, floorDb);
            }

            for (int b = 0; b < 4; b++)
            {
                output[b] = Math.Max(target[b], output[b] * 0.82f);
                result[b] = ClampByte(output[b]);
            }
            return result;
        }
    }

    sealed class Signal
    {
        static readonly uint[] Freqs = { 110, 440, 1760, 6600 };
        static readonly float[] Weights = { 0.375f, 0.25f, 0.125f, 0.0625f };
        readonly uint[] phases = { 0u, 0x40000000u, 0x80000000u, 0xC0000000u };
        readonly uint[] inc = new uint[4];
        uint lcg = 0x12345678u;
        uint tickIndex;

        public Signal()
        {
            for (int i = 0; i < 4; i++)
                inc[i] = (uint)((((ulong)Freqs[i]) << 32) / 48000UL);
        }

        static float Tri(uint phase)
        {
            uint x = phase >> 16;
            long v = x < 32768 ? x : 65535 - x;
            return (float)(2 * v - 32768) / 32768f;
        }

        public void Generate(float[] output)
        {
            float amp = (tickIndex / 40) % 2 == 0 ? 1f : 0.25f;
            for (int i = 0; i < output.Length; i++)
            {
                float s = 0f;
                for (int k = 0; k < 4; k++)
                {
                    phases[k] += inc[k];
                    s += Weights[k] * Tri(phases[k]);
                }
                lcg = unchecked(lcg * 1664525u + 1013904223u);
                float noise = (((float)(lcg >> 8)) / 8388608f - 1f) * (1f / 64f);
                output[i] = amp * s + noise;
            }
            tickIndex++;
        }
    }

    static class Bench
    {
        static long Percentile(long[] sorted, int q)
        {
            if (sorted.Length == 0) return 0;
            return sorted[(sorted.Length - 1) * q / 100];
        }

        static void Main(string[] args)
        {
            Thread.CurrentThread.CurrentCulture = CultureInfo.InvariantCulture;
            int warmup = 200;
            int ticks = 5000;
            for (int i = 0; i < args.Length - 1; i++)
            {
                if (args[i] == "--warmup") int.TryParse(args[i + 1], out warmup);
                else if (args[i] == "--ticks") int.TryParse(args[i + 1], out ticks);
            }

            SpectrumAnalyzer analyzer = new SpectrumAnalyzer(48000);
            Signal signal = new Signal();
            float[] chunk = new float[1600];

            for (int i = 0; i < warmup; i++)
            {
                signal.Generate(chunk);
                analyzer.Push(chunk);
                analyzer.Tick();
            }

            long[] durations = new long[ticks];
            List<byte> trace = new List<byte>(400);
            long[] bandSums = new long[4];
            uint checksum = 2166136261u;
            long totalNs = 0;
            double ticksPerNs = (double)Stopwatch.Frequency / 1e9;

            for (int t = 0; t < ticks; t++)
            {
                signal.Generate(chunk);
                analyzer.Push(chunk);
                long t0 = Stopwatch.GetTimestamp();
                byte[] bands = analyzer.Tick();
                long t1 = Stopwatch.GetTimestamp();
                long ns = (long)((t1 - t0) / ticksPerNs);
                durations[t] = ns;
                totalNs += ns;
                for (int b = 0; b < 4; b++)
                {
                    bandSums[b] += bands[b];
                    if (t < 100) trace.Add(bands[b]);
                    checksum ^= bands[b];
                    checksum = unchecked(checksum * 16777619u);
                }
            }

            long[] sorted = (long[])durations.Clone();
            Array.Sort(sorted);
            double denom = Math.Max(1, ticks);
            double totalMs = totalNs / 1e6;
            double tps = totalNs > 0 ? ticks * 1e9 / totalNs : 0;

            StringBuilder sb = new StringBuilder();
            sb.Append("{\"language\":\"csharp\"");
            sb.Append(",\"ticks\":").Append(ticks);
            sb.Append(",\"warmup\":").Append(warmup);
            sb.Append(",\"total_ms\":").Append(totalMs.ToString("0.###", CultureInfo.InvariantCulture));
            sb.Append(",\"mean_us\":").Append((totalNs / denom / 1e3).ToString("0.###", CultureInfo.InvariantCulture));
            sb.Append(",\"p50_us\":").Append((Percentile(sorted, 50) / 1e3).ToString("0.###", CultureInfo.InvariantCulture));
            sb.Append(",\"p95_us\":").Append((Percentile(sorted, 95) / 1e3).ToString("0.###", CultureInfo.InvariantCulture));
            sb.Append(",\"p99_us\":").Append((Percentile(sorted, 99) / 1e3).ToString("0.###", CultureInfo.InvariantCulture));
            sb.Append(",\"max_us\":").Append((sorted[sorted.Length - 1] / 1e3).ToString("0.###", CultureInfo.InvariantCulture));
            sb.Append(",\"ticks_per_sec\":").Append(tps.ToString("0.#", CultureInfo.InvariantCulture));
            sb.Append(",\"checksum\":\"").Append(checksum.ToString("x8")).Append("\"");
            sb.Append(",\"band_sums\":[").Append(bandSums[0]).Append(",").Append(bandSums[1]).Append(",")
              .Append(bandSums[2]).Append(",").Append(bandSums[3]).Append("]");
            sb.Append(",\"trace\":[");
            for (int i = 0; i < trace.Count; i++)
            {
                if (i > 0) sb.Append(",");
                sb.Append(trace[i]);
            }
            sb.Append("]}");
            Console.WriteLine(sb.ToString());
        }
    }
}
