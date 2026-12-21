//go:build !windows

package main

import "time"

func timerNow() int64 {
	return time.Now().UnixNano()
}

func timerTicksPerSec() int64 {
	return 1_000_000_000
}

func ticksToNs(dt, freq int64) int64 {
	if dt <= 0 {
		return 0
	}
	return (dt/freq)*1_000_000_000 + (dt%freq)*1_000_000_000/freq
}
