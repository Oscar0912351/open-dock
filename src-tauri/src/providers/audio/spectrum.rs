//! Ren FFT-spektrumanalyse til afspiller-widgettens equalizer.
//! Ingen afhængigheder — håndskrevet iterativ radix-2 FFT over f32.

use std::f32::consts::PI;
use std::sync::LazyLock;

pub const FFT_SIZE: usize = 2048;
static HANN_WINDOW: LazyLock<[f32; FFT_SIZE]> = LazyLock::new(|| {
    std::array::from_fn(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / FFT_SIZE as f32).cos())
});
const BAND_EDGES_HZ: [(f32, f32); 4] = [
    (40.0, 160.0),
    (160.0, 630.0),
    (630.0, 2500.0),
    (2500.0, 10000.0),
];
/// Mindste dB-spænd mellem et bånds løbende max og min — uden et minimum
/// bliver konstante signaler enten udefinerede eller låst på 1.0.
const MIN_SPAN_DB: f32 = 10.0;
/// Max falder 0.08 dB/tick når signalet ikke overstiger det.
const HI_DECAY_PER_TICK: f32 = 0.08;
/// Min stiger 0.08 dB/tick når signalet ligger over det.
const LO_RISE_PER_TICK: f32 = 0.08;
/// Min må højst falde 0.5 dB/tick, så ét stille hul ikke blæser spændet op.
const LO_FALL_MAX_PER_TICK: f32 = 0.5;
/// Bånd hvis niveau ligger mere end 48 dB under det kraftigste bånds max
/// gates til 0 — ellers ville FFT-lækage fra en ren tone blive forstærket op.
const FLOOR_BELOW_MAX_DB: f32 = 48.0;
/// Under denne vindue-RMS regnes signalet som stille, og referencen fryses.
const SILENCE_RMS: f32 = 1e-4;

/// Adaptiv normalisering af en dB-måling: niveauet er placeringen mellem et
/// løbende min og max, så selv små udsving i signalet giver synlig bevægelse.
/// Max stiger øjeblikkeligt og falder langsomt; min falder begrænset og
/// stiger langsomt, så dynamikken følger musikken uden at et enkelt stille
/// mellemrum nulstiller alt.
pub struct AdaptiveRange {
    hi: f32,
    lo: f32,
    init: bool,
}

impl Default for AdaptiveRange {
    fn default() -> Self {
        Self::new()
    }
}

impl AdaptiveRange {
    pub fn new() -> Self {
        Self {
            hi: 0.0,
            lo: 0.0,
            init: false,
        }
    }

    /// Nuværende løbende max — bruges til at beregne gulv på tværs af bånd
    /// ud fra forrige ticks værdier.
    pub fn hi(&self) -> f32 {
        self.hi
    }

    pub fn level(&mut self, db: f32, floor_db: f32) -> f32 {
        // Et ikke-endeligt input (NaN/Inf fra overflow i FFT'en) må ikke
        // forgifte hi/lo — så ville alle senere ticks blive 0 for altid.
        if !db.is_finite() {
            return 0.0;
        }
        if !self.init {
            self.hi = db;
            self.lo = db - MIN_SPAN_DB;
            self.init = true;
        } else {
            if db > self.hi {
                self.hi = db;
            } else {
                self.hi -= HI_DECAY_PER_TICK;
            }
            if db < self.lo {
                self.lo = (self.lo - LO_FALL_MAX_PER_TICK).max(db);
            } else {
                self.lo += LO_RISE_PER_TICK;
            }
        }
        if self.hi - self.lo < MIN_SPAN_DB {
            self.lo = self.hi - MIN_SPAN_DB;
        }
        // Gulvet anvendes EFTER spænd-håndhævelsen og vinder over det: et bånd
        // hvis måling ligger under gulvet (fx FFT-lækage langt under det
        // kraftigste bånd) skal gate til 0 — ellers ville spænd-håndhævelsen
        // sænke lo under gulvet igen og forstærke lækagen op til 1.0.
        self.lo = self.lo.max(floor_db);
        if db <= self.lo {
            return 0.0;
        }
        // hi >= db altid her (hi stiger øjeblikkeligt til db), og db > lo
        // medfører hi > lo, så nævneren er positiv.
        ((db - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0)
    }
}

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
    ranges: [AdaptiveRange; 4],
    out: [f32; 4],
}

impl SpectrumAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            ring: [0.0; FFT_SIZE],
            pos: 0,
            ranges: [
                AdaptiveRange::new(),
                AdaptiveRange::new(),
                AdaptiveRange::new(),
                AdaptiveRange::new(),
            ],
            out: [0.0; 4],
        }
    }

    pub fn push(&mut self, mono: &[f32]) {
        for &sample in mono {
            self.ring[self.pos] = if sample.is_finite() { sample } else { 0.0 };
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
        let (head, tail) = self.ring.split_at(self.pos);
        let samples = tail.iter().chain(head);
        let rms_acc: f32 = samples.clone().map(|s| s * s).sum();
        let rms = (rms_acc / FFT_SIZE as f32).sqrt();
        if rms < SILENCE_RMS {
            // Stilhed: niveauerne glider mod 0 uden at røre rangene — ellers
            // ville den næste lyd stå overfor en forkert normalisering.
            let mut result = [0u8; 4];
            for (band, slot) in result.iter_mut().enumerate() {
                self.out[band] *= 0.82;
                *slot = (self.out[band] * 100.0).round().clamp(0.0, 100.0) as u8;
            }
            return result;
        }

        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        for ((slot, sample), w) in re.iter_mut().zip(samples).zip(HANN_WINDOW.iter()) {
            *slot = sample * w;
        }
        fft_inplace(&mut re, &mut im);

        // Gulv pr. bånd = forrige ticks kraftigste max minus 48 dB, så ren
        // FFT-lækage (langt under det dominerende bånd) gates til 0 i stedet
        // for at blive auto-forstærket op.
        let max_hi = self
            .ranges
            .iter()
            .map(|r| r.hi())
            .fold(f32::NEG_INFINITY, f32::max);
        let floor_db = max_hi - FLOOR_BELOW_MAX_DB;

        let mut target = [0.0f32; 4];
        for (band, &(lo, hi)) in BAND_EDGES_HZ.iter().enumerate() {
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
            // normaliseringen og -gulvet virker ikke som beregnet.
            power /= (FFT_SIZE as f32) * (FFT_SIZE as f32);
            let db = 10.0 * (power + 1e-12).log10();
            target[band] = self.ranges[band].level(db, floor_db);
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

/// Peak-meter fallback for medie-widgetten: rå peak (0-1) normaliseres
/// adaptivt i dB og formes til 4 bånd med fast profil og per-bånd release,
/// så søjlerne ikke bevæger sig identisk.
pub struct MeterBandShaper {
    range: AdaptiveRange,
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
    /// Session-peaks er dBFS; under -60 dB regnes der som stille.
    const FLOOR_DB: f32 = -60.0;

    pub fn new() -> Self {
        Self {
            range: AdaptiveRange::new(),
            values: [0.0; 4],
        }
    }

    /// `peak` er den rå peak-meter-værdi (0-1). Peak <= 0 = stilhed: niveau
    /// 0 uden at opdatere normaliseringen.
    pub fn tick(&mut self, peak: f32) -> [u8; 4] {
        let level = if peak <= 0.0 {
            0.0
        } else {
            let db = 20.0 * peak.log10();
            self.range.level(db, Self::FLOOR_DB)
        };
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

    fn push_sine_amp(
        analyzer: &mut SpectrumAnalyzer,
        freq: f32,
        sample_rate: u32,
        seconds: f32,
        amplitude: f32,
    ) {
        let count = (sample_rate as f32 * seconds) as usize;
        let mut buf = Vec::with_capacity(count);
        for i in 0..count {
            buf.push(amplitude * (2.0 * PI * freq * i as f32 / sample_rate as f32).sin());
        }
        analyzer.push(&buf);
    }

    fn push_sine(analyzer: &mut SpectrumAnalyzer, freq: f32, sample_rate: u32, seconds: f32) {
        push_sine_amp(analyzer, freq, sample_rate, seconds, 0.5);
    }

    fn dominant_band(freq: f32) -> [u8; 4] {
        let rate = 48_000;
        let mut analyzer = SpectrumAnalyzer::new(rate);
        push_sine(&mut analyzer, freq, rate, 0.5);
        analyzer.tick()
    }

    fn assert_leakage_gated(bands: [u8; 4], dominant: usize) {
        for (band, &level) in bands.iter().enumerate() {
            if band != dominant {
                assert!(
                    level <= 10,
                    "lækage-bånd {band} skal gates af -48 dB-gulvet: {bands:?}"
                );
            }
        }
    }

    #[test]
    fn sine_100hz_hits_band0() {
        let bands = dominant_band(100.0);
        assert!(bands[0] > 0, "bånd 0 skal have niveau: {bands:?}");
        for other in 1..4 {
            assert!(bands[0] > bands[other], "bånd 0 skal dominere: {bands:?}");
        }
        assert_leakage_gated(bands, 0);
    }

    #[test]
    fn sine_5khz_hits_band3() {
        let bands = dominant_band(5000.0);
        assert!(bands[3] > 0, "bånd 3 skal have niveau: {bands:?}");
        for other in 0..3 {
            assert!(bands[3] > bands[other], "bånd 3 skal dominere: {bands:?}");
        }
        assert_leakage_gated(bands, 3);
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
        assert_leakage_gated(bands, 2);
    }

    #[test]
    fn loud_quiet_phases_swing_band0() {
        // Regression for "bevæger sig for lidt": 10 ticks høj (amplitude 1.0),
        // 10 ticks lav (amplitude 0.2 ≈ -14 dB), gentaget — bånd 0 skal nå
        // >= 90 i hver høj fase og falde til <= 30 i hver lav fase.
        let rate = 48_000;
        let tick_seconds = 1600.0 / rate as f32;
        let mut analyzer = SpectrumAnalyzer::new(rate);
        // Opvarm ringbufferen så vinduet er fuldt af signal.
        push_sine_amp(&mut analyzer, 100.0, rate, 0.5, 1.0);
        for round in 0..2 {
            let mut loud = analyzer.tick();
            for _ in 1..10 {
                push_sine_amp(&mut analyzer, 100.0, rate, tick_seconds, 1.0);
                loud = analyzer.tick();
            }
            assert!(
                loud[0] >= 90,
                "runde {round}: høj fase skal ende højt: {loud:?}"
            );
            let mut quiet = loud;
            for _ in 0..10 {
                push_sine_amp(&mut analyzer, 100.0, rate, tick_seconds, 0.2);
                quiet = analyzer.tick();
            }
            assert!(
                quiet[0] <= 30,
                "runde {round}: lav fase skal ende lavt: {quiet:?}"
            );
        }
    }

    #[test]
    fn adaptive_range_first_call_is_one() {
        let mut range = AdaptiveRange::new();
        let level = range.level(-30.0, -60.0);
        assert!(level.is_finite(), "første niveau skal være endeligt");
        assert!(
            (level - 1.0).abs() < 0.01,
            "første måling er pr. definition max: {level}"
        );
        // Konstant input: niveauet skal forblive veldefineret (min-span).
        for _ in 0..50 {
            let level = range.level(-30.0, -60.0);
            assert!(level.is_finite(), "niveau må ikke blive NaN");
        }
    }

    #[test]
    fn adaptive_range_single_quiet_frame_drops_lo_slowly() {
        let mut range = AdaptiveRange::new();
        // Etabler et stabilt højt signal.
        for _ in 0..5 {
            range.level(-20.0, -60.0);
        }
        // Ét meget stille frame: lo må højst falde 0.5 dB, så et efterfølgende
        // normalt frame ikke pludselig måles mod et enormt spænd.
        range.level(-50.0, -60.0);
        let recovery = range.level(-20.0, -60.0);
        assert!(
            recovery > 0.9,
            "ét stille frame må ikke ødelægge normaliseringen: {recovery}"
        );
    }

    #[test]
    fn meter_shaper_swings_with_alternating_peaks() {
        let mut shaper = MeterBandShaper::new();
        let mut loud = shaper.tick(1.0);
        for _ in 1..10 {
            loud = shaper.tick(1.0);
        }
        assert!(loud[1] >= 90, "høj fase, bånd 1 højt: {loud:?}");
        let mut quiet = loud;
        for _ in 0..10 {
            quiet = shaper.tick(0.2);
        }
        assert!(quiet[1] <= 30, "lav fase, bånd 1 lavt: {quiet:?}");
        let mut loud2 = quiet;
        for _ in 0..10 {
            loud2 = shaper.tick(1.0);
        }
        assert!(loud2[1] >= 90, "anden høj fase, bånd 1 højt: {loud2:?}");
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

    #[test]
    fn non_finite_and_huge_samples_do_not_poison_analyzer() {
        let rate = 48_000;
        let mut analyzer = SpectrumAnalyzer::new(rate);
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e30];
        for _ in 0..8 {
            for chunk in bad.chunks(2) {
                analyzer.push(chunk);
            }
            let bands = analyzer.tick();
            assert!(
                bands.iter().all(|&b| b <= 100),
                "niveau uden for 0-100: {bands:?}"
            );
        }
        // Et normalt signal skal stadig analyseres bagefter — rangerne må ikke
        // være låst i NaN/Inf fra de ugyldige samples.
        push_sine(&mut analyzer, 1000.0, rate, 0.5);
        let bands = analyzer.tick();
        assert!(
            bands[2] > 0,
            "signal efter ugyldige samples skal stadig analyseres: {bands:?}"
        );
    }

    #[test]
    fn extreme_sample_rates_stay_in_range() {
        for rate in [0u32, 1, 8_000, 192_000, 1_000_000] {
            let mut analyzer = SpectrumAnalyzer::new(rate);
            push_sine_amp(&mut analyzer, 440.0, 48_000, 0.1, 0.9);
            for _ in 0..5 {
                let bands = analyzer.tick();
                assert!(bands.iter().all(|&b| b <= 100), "rate {rate}: {bands:?}");
            }
        }
    }

    #[test]
    fn empty_push_keeps_silence_output() {
        let mut analyzer = SpectrumAnalyzer::new(48_000);
        analyzer.push(&[]);
        assert_eq!(analyzer.tick(), [0, 0, 0, 0]);
    }
}
