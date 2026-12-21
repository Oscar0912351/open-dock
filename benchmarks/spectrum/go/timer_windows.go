//go:build windows

package main

import (
	"syscall"
	"unsafe"
)

var (
	kernel32                      = syscall.NewLazyDLL("kernel32.dll")
	procQueryPerformanceCounter   = kernel32.NewProc("QueryPerformanceCounter")
	procQueryPerformanceFrequency = kernel32.NewProc("QueryPerformanceFrequency")
	cachedFrequency               = initFrequency()
)

func initFrequency() int64 {
	var f int64
	r1, _, _ := procQueryPerformanceFrequency.Call(uintptr(unsafe.Pointer(&f)))
	if r1 == 0 || f <= 0 {
		return 1
	}
	return f
}

// timerNow returns a high-resolution counter. Go's time.Now() on Windows was
// observed to tick in ~0.5 ms steps, which hides a ~20 µs FFT tick.
func timerNow() int64 {
	var c int64
	procQueryPerformanceCounter.Call(uintptr(unsafe.Pointer(&c)))
	return c
}

func timerTicksPerSec() int64 {
	return cachedFrequency
}

func ticksToNs(dt, freq int64) int64 {
	if dt <= 0 {
		return 0
	}
	return (dt/freq)*1_000_000_000 + (dt%freq)*1_000_000_000/freq
}
