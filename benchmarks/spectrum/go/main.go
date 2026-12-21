// Go port of Open Dock's spectrum analyzer
// (src-tauri/src/providers/audio/spectrum.rs). Same algorithm, same workload.
package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"math"
	"sort"
)

const fftSize = 2048
const sampleRate = 48000
const pushSamples = 1600
const traceTicks = 100

var freqs = [4]uint32{110, 440, 1760, 6600}
var weights = [4]float32{0.375, 0.25, 0.125, 0.0625}
var bandEdges = [4][2]float32{{40, 160}, {160, 630}, {630, 2500}, {2500, 10000}}

const minSpanDB float32 = 10.0
const hiDecayPerTick float32 = 0.08
const loRisePerTick float32 = 0.08
const loFallMaxPerTick float32 = 0.5
const floorBelowMaxDB float32 = 48.0
const silenceRMS float32 = 1e-4

var hannWindow [fftSize]float32

func init() {
	for i := 0; i < fftSize; i++ {
		hannWindow[i] = float32(0.5 - 0.5*math.Cos(2*math.Pi*float64(i)/float64(fftSize)))
	}
}

type adaptiveRange struct {
	hi   float32
	lo   float32
	init bool
}

func (r *adaptiveRange) level(db float32, floorDB float32) float32 {
	if !isFinite32(db) {
		return 0
	}
	if !r.init {
		r.hi = db
		r.lo = db - minSpanDB
		r.init = true
	} else {
		if db > r.hi {
			r.hi = db
		} else {
			r.hi -= hiDecayPerTick
		}
		if db < r.lo {
			r.lo = max32(r.lo-loFallMaxPerTick, db)
		} else {
			r.lo += loRisePerTick
		}
	}
	if r.hi-r.lo < minSpanDB {
		r.lo = r.hi - minSpanDB
	}
	if r.lo < floorDB {
		r.lo = floorDB
	}
	if db <= r.lo {
		return 0
	}
	v := (db - r.lo) / (r.hi - r.lo)
	if v < 0 {
		return 0
	}
	if v > 1 {
		return 1
	}
	return v
}

func isFinite32(v float32) bool {
	return !float32IsNaN(v) && !float32IsInf(v)
}

func float32IsNaN(v float32) bool { return v != v }

func float32IsInf(v float32) bool {
	return v > math.MaxFloat32 || v < -math.MaxFloat32
}

func max32(a, b float32) float32 {
	if a > b {
		return a
	}
	return b
}

func fftInPlace(re, im []float32) {
	n := len(re)
	j := 0
	for i := 1; i < n; i++ {
		bit := n >> 1
		for j&bit != 0 {
			j ^= bit
			bit >>= 1
		}
		j |= bit
		if i < j {
			re[i], re[j] = re[j], re[i]
			im[i], im[j] = im[j], im[i]
		}
	}
	for length := 2; length <= n; length *= 2 {
		ang := -2.0 * math.Pi / float64(length)
		wRe := float32(math.Cos(ang))
		wIm := float32(math.Sin(ang))
		half := length / 2
		for start := 0; start < n; start += length {
			curRe := float32(1.0)
			curIm := float32(0.0)
			for k := 0; k < half; k++ {
				a := start + k
				b := start + k + half
				tRe := re[b]*curRe - im[b]*curIm
				tIm := re[b]*curIm + im[b]*curRe
				re[b] = re[a] - tRe
				im[b] = im[a] - tIm
				re[a] += tRe
				im[a] += tIm
				nextRe := curRe*wRe - curIm*wIm
				curIm = curRe*wIm + curIm*wRe
				curRe = nextRe
			}
		}
	}
}

type spectrumAnalyzer struct {
	sampleRate uint32
	ring       [fftSize]float32
	pos        int
	ranges     [4]adaptiveRange
	out        [4]float32
}

func newAnalyzer(rate uint32) *spectrumAnalyzer {
	if rate < 1 {
		rate = 1
	}
	return &spectrumAnalyzer{sampleRate: rate}
}

func (a *spectrumAnalyzer) push(mono []float32) {
	for _, sample := range mono {
		if !isFinite32(sample) {
			sample = 0
		}
		a.ring[a.pos] = sample
		a.pos = (a.pos + 1) % fftSize
	}
}

func (a *spectrumAnalyzer) pushSilence(n int) {
	for i := 0; i < n; i++ {
		a.ring[a.pos] = 0
		a.pos = (a.pos + 1) % fftSize
	}
}

func (a *spectrumAnalyzer) tick() [4]uint8 {
	head := a.ring[:a.pos]
	tail := a.ring[a.pos:]
	var rmsAcc float32
	for _, s := range tail {
		rmsAcc += s * s
	}
	for _, s := range head {
		rmsAcc += s * s
	}
	rms := float32(math.Sqrt(float64(rmsAcc / fftSize)))
	if rms < silenceRMS {
		var result [4]uint8
		for band := 0; band < 4; band++ {
			a.out[band] *= 0.82
			result[band] = clampU8(a.out[band] * 100.0)
		}
		return result
	}

	var re [fftSize]float32
	var im [fftSize]float32
	idx := 0
	for _, s := range tail {
		re[idx] = s * hannWindow[idx]
		idx++
	}
	for _, s := range head {
		re[idx] = s * hannWindow[idx]
		idx++
	}
	fftInPlace(re[:], im[:])

	maxHi := float32(math.Inf(-1))
	for i := 0; i < 4; i++ {
		if a.ranges[i].hi > maxHi {
			maxHi = a.ranges[i].hi
		}
	}
	floorDB := maxHi - floorBelowMaxDB

	var target [4]float32
	nyquistBin := fftSize / 2
	for band, edge := range bandEdges {
		kLo := int(math.Ceil(float64(edge[0] * fftSize / float32(a.sampleRate))))
		if kLo > nyquistBin {
			kLo = nyquistBin
		}
		kHi := int(math.Ceil(float64(edge[1] * fftSize / float32(a.sampleRate))))
		if kHi > nyquistBin {
			kHi = nyquistBin
		}
		if kHi <= kLo {
			kHi = kLo + 1
			if kHi > nyquistBin {
				kHi = nyquistBin
			}
		}
		var power float32
		for k := kLo; k < kHi; k++ {
			power += re[k]*re[k] + im[k]*im[k]
		}
		denom := kHi - kLo
		if denom < 1 {
			denom = 1
		}
		power /= float32(denom)
		power /= float32(fftSize) * float32(fftSize)
		db := float32(10.0 * math.Log10(float64(power+1e-12)))
		target[band] = a.ranges[band].level(db, floorDB)
	}

	var result [4]uint8
	for band := 0; band < 4; band++ {
		a.out[band] = max32(target[band], a.out[band]*0.82)
		result[band] = clampU8(a.out[band] * 100.0)
	}
	return result
}

func clampU8(v float32) uint8 {
	scaled := float32(math.Round(float64(v)))
	if scaled < 0 {
		return 0
	}
	if scaled > 100 {
		return 100
	}
	return uint8(scaled)
}

type signal struct {
	phases    [4]uint32
	inc       [4]uint32
	lcg       uint32
	tickIndex uint32
}

func newSignal() *signal {
	s := &signal{lcg: 0x12345678}
	s.phases = [4]uint32{0, 0x40000000, 0x80000000, 0xC0000000}
	for i := 0; i < 4; i++ {
		s.inc[i] = uint32((uint64(freqs[i]) << 32) / uint64(sampleRate))
	}
	return s
}

func tri(phase uint32) float32 {
	x := int32(phase >> 16)
	var v int32
	if x < 32768 {
		v = x
	} else {
		v = 65535 - x
	}
	return float32(2*v-32768) / 32768.0
}

func (s *signal) generate(out []float32) {
	var amp float32
	if (s.tickIndex/40)%2 == 0 {
		amp = 1.0
	} else {
		amp = 0.25
	}
	for i := range out {
		var sum float32
		for k := 0; k < 4; k++ {
			s.phases[k] += s.inc[k]
			sum += weights[k] * tri(s.phases[k])
		}
		s.lcg = s.lcg*1664525 + 1013904223
		noise := (float32(s.lcg>>8)/8388608.0 - 1.0) * (1.0 / 64.0)
		out[i] = amp*sum + noise
	}
	s.tickIndex++
}

func percentile(sorted []uint64, q int) uint64 {
	if len(sorted) == 0 {
		return 0
	}
	return sorted[(len(sorted)-1)*q/100]
}

type resultJSON struct {
	Language    string    `json:"language"`
	Ticks       int       `json:"ticks"`
	Warmup      int       `json:"warmup"`
	TotalMs     float64   `json:"total_ms"`
	MeanUs      float64   `json:"mean_us"`
	P50Us       float64   `json:"p50_us"`
	P95Us       float64   `json:"p95_us"`
	P99Us       float64   `json:"p99_us"`
	MaxUs       float64   `json:"max_us"`
	TicksPerSec float64   `json:"ticks_per_sec"`
	Checksum    string    `json:"checksum"`
	BandSums    [4]uint64 `json:"band_sums"`
	Trace       []int     `json:"trace"`
}

func main() {
	warmup := flag.Int("warmup", 200, "warmup ticks")
	ticks := flag.Int("ticks", 5000, "measured ticks")
	flag.Parse()

	analyzer := newAnalyzer(sampleRate)
	sig := newSignal()
	chunk := make([]float32, pushSamples)

	for i := 0; i < *warmup; i++ {
		sig.generate(chunk)
		analyzer.push(chunk)
		_ = analyzer.tick()
	}

	durations := make([]uint64, 0, *ticks)
	trace := make([]int, 0, traceTicks*4)
	bandSums := [4]uint64{}
	checksum := uint32(2166136261)
	var totalNs uint64
	freq := timerTicksPerSec()

	for t := 0; t < *ticks; t++ {
		sig.generate(chunk)
		analyzer.push(chunk)
		start := timerNow()
		bands := analyzer.tick()
		ns := uint64(ticksToNs(timerNow()-start, freq))
		durations = append(durations, ns)
		totalNs += ns
		for i, b := range bands {
			bandSums[i] += uint64(b)
			if t < traceTicks {
				trace = append(trace, int(b))
			}
			checksum ^= uint32(b)
			checksum *= 16777619
		}
	}

	sorted := make([]uint64, len(durations))
	copy(sorted, durations)
	sort.Slice(sorted, func(i, j int) bool { return sorted[i] < sorted[j] })

	denom := *ticks
	if denom < 1 {
		denom = 1
	}
	tps := 0.0
	if totalNs > 0 {
		tps = float64(*ticks) * 1e9 / float64(totalNs)
	}
	res := resultJSON{
		Language:    "go",
		Ticks:       *ticks,
		Warmup:      *warmup,
		TotalMs:     float64(totalNs) / 1e6,
		MeanUs:      float64(totalNs) / float64(denom) / 1e3,
		P50Us:       float64(percentile(sorted, 50)) / 1e3,
		P95Us:       float64(percentile(sorted, 95)) / 1e3,
		P99Us:       float64(percentile(sorted, 99)) / 1e3,
		MaxUs:       float64(sorted[len(sorted)-1]) / 1e3,
		TicksPerSec: tps,
		Checksum:    fmt.Sprintf("%08x", checksum),
		BandSums:    bandSums,
		Trace:       trace,
	}
	encoded, err := json.Marshal(res)
	if err != nil {
		fmt.Println("encode error:", err)
		return
	}
	fmt.Println(string(encoded))
}
