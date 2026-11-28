//! Ren FFT-spektrumanalyse til afspiller-widgettens equalizer.
//! Ingen afhængigheder — håndskrevet iterativ radix-2 FFT over f32.

use std::f32::consts::PI;

pub const FFT_SIZE: usize = 2048;
const BAND_EDGES_HZ: [(f32, f32); 4] = [
    (40.0, 160.0),
    (160.0, 630.0),
    (630.0, 2500.0),
    (2500.0, 10000.0),
];
// Start-reference: lav nok til at et rigtigt signal slår ud med det
// samme, høj nok til at lækage i nabobånd ikke normaliseres op.
const INITIAL_REF_DB: f32 = -30.0;
/// Laveste reference-niveau pr. bånd, så stille passager ikke blåses op.
const MIN_REF_DB: f32 = -60.0;
/// AGC-vinduet er 30 dB bredt: level 0 ved ref-30, level 1 ved ref.
const AGC_RANGE_DB: f32 = 30.0;
const REF_DECAY_PER_TICK: f32 = 0.15;
/// Under denne vindue-RMS regnes signalet som stille, og referencen fryses.
const SILENCE_RMS: f32 = 1e-4;

/// Iterativ radix-2 FFT (in-place, re/im har længde N = potens af 2).
fn fft_inplace(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let w_re = ang.cos();
        let w_im = ang.sin();
        let half = len / 2;
        let mut start = 0;
        while start < n {
            let mut cur_re = 1.0f32;
            let mut cur_im = 0.0f32;
            for k in 0..half {
                let a = start + k;
                let b = start + k + half;
                let t_re = re[b] * cur_re - im[b] * cur_im;
                let t_im = re[b] * cur_im + im[b] * cur_re;
                re[b] = re[a] - t_re;
                im[b] = im[a] - t_im;
                re[a] += t_re;
                im[a] += t_im;
                let next_re = cur_re * w_re - cur_im * w_im;
                cur_im = cur_re * w_im + cur_im * w_re;
                cur_re = next_re;
            }
            start += len;
        }
        len *= 2;
    }
}

/// Spektrumanalysator: ringbuffer over de seneste 2048 mono-samples,
/// 4 frekvensbånd med per-bånd AGC og release-glatning.
pub struct SpectrumAnalyzer {
    sample_rate: u32,
    ring: [f32; FFT_SIZE],
    pos: usize,
    ref_db: [f32; 4],
    out: [f32; 4],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            ring: [0.0; FFT_SIZE],
            pos: 0,
            ref_db: [INITIAL_REF_DB; 4],
            out: [0.0; 4],
        }
    }

    pub fn push(&mut self, mono: &[f32]) {
        for &sample in mono {
            self.ring[self.pos] = sample;
            self.pos = (self.pos + 1) % FFT_SIZE;
        }
    }

    pub fn push_silence(&mut self, n: usize) {
        for _ in 0..n {
            self.ring[self.pos] = 0.0;
            self.pos = (self.pos + 1) % FFT_SIZE;
        }
    }

    /// Analyserer de seneste 2048 samples og returnerer 4 bånd-niveauer 0-100.
    pub fn tick(&mut self) -> [u8; 4] {
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        let mut rms_acc = 0.0f32;
        for (i, slot) in re.iter_mut().enumerate() {
            let sample = self.ring[(self.pos + i) % FFT_SIZE];
            rms_acc += sample * sample;
            // Hann-vindue.
            let w = 0.5 - 0.5 * (2.0 * PI * i as f32 / FFT_SIZE as f32).cos();
            *slot = sample * w;
        }
        let rms = (rms_acc / FFT_SIZE as f32).sqrt();

        fft_inplace(&mut re, &mut im);

        let silent = rms < SILENCE_RMS;
        let mut target = [0.0f32; 4];
        for (band, &(lo, hi)) in BAND_EDGES_HZ.iter().enumerate() {
            if silent {
                target[band] = 0.0;
                continue;
            }
            let nyquist_bin = FFT_SIZE / 2;
            let k_lo =
                ((lo * FFT_SIZE as f32 / self.sample_rate as f32).ceil() as usize).min(nyquist_bin);
            let k_hi =
                ((hi * FFT_SIZE as f32 / self.sample_rate as f32).ceil() as usize).min(nyquist_bin);
            let (k_lo, k_hi) = if k_hi > k_lo {
                (k_lo, k_hi)
            } else {
                (k_lo, (k_lo + 1).min(nyquist_bin))
            };
            let mut power = 0.0f32;
            for k in k_lo..k_hi {
                power += re[k] * re[k] + im[k] * im[k];
            }
            power /= (k_hi - k_lo).max(1) as f32;
            // Normaliser med N² så fuld-skala signal lander i et fornuftigt
            // dB-område omkring -20 .. -45 — ellers er alle dB positive og
            // AGC-reference og -gulv virker ikke som beregnet.
            power /= (FFT_SIZE as f32) * (FFT_SIZE as f32);
            let db = 10.0 * (power + 1e-12).log10();
            self.ref_db[band] = db
                .max(self.ref_db[band] - REF_DECAY_PER_TICK)
                .max(MIN_REF_DB);
            target[band] =
                ((db - (self.ref_db[band] - AGC_RANGE_DB)) / AGC_RANGE_DB).clamp(0.0, 1.0);
        }

        let mut result = [0u8; 4];
        for band in 0..4 {
            self.out[band] = target[band].max(self.out[band] * 0.82);
            result[band] = (self.out[band] * 100.0).round().clamp(0.0, 100.0) as u8;
        }
        result
    }
}

/// Peak-værdi (0-1) til perceptuelt niveau (0-1): -48 dBFS → 0, 0 dBFS → 1.
pub fn peak_to_level(peak: f32) -> f32 {
    if peak <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * peak.log10();
    ((db + 48.0) / 48.0).clamp(0.0, 1.0)
}

/// Release-glatning for peak-meter-stier: instant attack, ×0.82 decay pr. tick.
pub struct LevelSmoother {
    value: f32,
}

impl Default for LevelSmoother {
    fn default() -> Self {
        Self::new()
    }
}

impl LevelSmoother {
    pub fn new() -> Self {
        Self { value: 0.0 }
    }

    pub fn tick(&mut self, target: f32) -> f32 {
        self.value = target.max(self.value * 0.82);
        self.value
    }
}

/// Peak-meter fallback for medie-widgetten: ét niveau formes til 4 bånd med
/// fast profil og per-bånd release, så søjlerne ikke bevæger sig identisk.
pub struct MeterBandShaper {
    values: [f32; 4],
}

impl Default for MeterBandShaper {
    fn default() -> Self {
        Self::new()
    }
}

impl MeterBandShaper {
    const PROFILE: [f32; 4] = [0.9, 1.0, 0.8, 0.65];
    const RELEASE: [f32; 4] = [0.80, 0.84, 0.78, 0.74];

    pub fn new() -> Self {
        Self { values: [0.0; 4] }
    }

    pub fn tick(&mut self, level: f32) -> [u8; 4] {
        let mut out = [0u8; 4];
        for (band, slot) in out.iter_mut().enumerate() {
            let target = level * Self::PROFILE[band];
            self.values[band] = target.max(self.values[band] * Self::RELEASE[band]);
            *slot = (self.values[band] * 100.0).round().clamp(0.0, 100.0) as u8;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_sine(analyzer: &mut SpectrumAnalyzer, freq: f32, sample_rate: u32, seconds: f32) {
        let count = (sample_rate as f32 * seconds) as usize;
        let mut buf = Vec::with_capacity(count);
        for i in 0..count {
            buf.push(0.5 * (2.0 * PI * freq * i as f32 / sample_rate as f32).sin());
        }
        analyzer.push(&buf);
    }

    fn dominant_band(freq: f32) -> [u8; 4] {
        let rate = 48_000;
        let mut analyzer = SpectrumAnalyzer::new(rate);
        push_sine(&mut analyzer, freq, rate, 0.5);
        analyzer.tick()
    }

    #[test]
    fn sine_100hz_hits_band0() {
        let bands = dominant_band(100.0);
        assert!(bands[0] > 0, "bånd 0 skal have niveau: {bands:?}");
        for other in 1..4 {
            assert!(bands[0] > bands[other], "bånd 0 skal dominere: {bands:?}");
        }
    }

    #[test]
    fn sine_5khz_hits_band3() {
        let bands = dominant_band(5000.0);
        assert!(bands[3] > 0, "bånd 3 skal have niveau: {bands:?}");
        for other in 0..3 {
            assert!(bands[3] > bands[other], "bånd 3 skal dominere: {bands:?}");
        }
    }

    #[test]
    fn sine_1khz_hits_band2() {
        let bands = dominant_band(1000.0);
        assert!(bands[2] > 0, "bånd 2 skal have niveau: {bands:?}");
        assert!(
            bands[2] > bands[0],
            "bånd 2 skal dominere over 0: {bands:?}"
        );
        assert!(
            bands[2] > bands[1],
            "bånd 2 skal dominere over 1: {bands:?}"
        );
        assert!(
            bands[2] > bands[3],
            "bånd 2 skal dominere over 3: {bands:?}"
        );
    }

    #[test]
    fn silence_gives_zero() {
        let mut analyzer = SpectrumAnalyzer::new(48_000);
        analyzer.push_silence(FFT_SIZE);
        assert_eq!(analyzer.tick(), [0, 0, 0, 0]);
    }

    #[test]
    fn bands_decay_after_signal_stops() {
        let rate = 48_000;
        let mut analyzer = SpectrumAnalyzer::new(rate);
        push_sine(&mut analyzer, 1000.0, rate, 0.5);
        let first = analyzer.tick();
        assert!(first[2] > 0);
        analyzer.push_silence(FFT_SIZE);
        let mut last = analyzer.tick();
        for _ in 0..40 {
            analyzer.push_silence(1600);
            last = analyzer.tick();
        }
        assert!(
            last[2] < first[2],
            "bånd skal falde i stilhed: {first:?} → {last:?}"
        );
        assert_eq!(
            last,
            [0, 0, 0, 0],
            "efter lang stilhed skal alt være 0: {last:?}"
        );
    }

    #[test]
    fn peak_to_level_endpoints() {
        assert_eq!(peak_to_level(1.0), 1.0);
        assert_eq!(peak_to_level(0.0), 0.0);
        assert!(
            peak_to_level(0.004) < 0.01,
            "næsten-stille peak ≈ 0: {}",
            peak_to_level(0.004)
        );
        assert!(
            peak_to_level(0.5) > 0.8 && peak_to_level(0.5) < 0.95,
            "-6 dB peak skal ligge højt: {}",
            peak_to_level(0.5)
        );
    }

    #[test]
    fn smoother_decays() {
        let mut smoother = LevelSmoother::new();
        assert_eq!(smoother.tick(1.0), 1.0);
        let decayed = smoother.tick(0.0);
        assert!((decayed - 0.82).abs() < 1e-6, "release ×0.82: {decayed}");
    }
}
