package main

import (
	"fmt"
	"slices"
	"strings"
	"time"
)

type adapter struct {
	name           string
	vendor, device uint32
	flags          uint32
	luid           uint64
}

func (a adapter) reject() string {
	switch {
	case a.flags&2 != 0:
		return "DXGI software adapter"
	case a.flags&1 != 0:
		return "DXGI remote adapter"
	case a.vendor == 0x1414 && (a.device == 0x008c || a.device == 0x008d || a.device == 0x5353):
		return "Microsoft basic/virtual display ID"
	case a.luid == 0 || strings.TrimSpace(a.name) == "":
		return "missing adapter identity"
	}
	name := strings.ToLower(strings.Join(strings.Fields(a.name), ""))
	for _, marker := range []string{"basic", "warp", "software", "reference", "remotedisplay",
		"rdpdd", "rdpdisplay", "llvmpipe", "softpipe", "swiftshader", "lavapipe"} {
		if strings.Contains(name, marker) {
			return "excluded adapter name: " + marker
		}
	}
	return ""
}

func (a adapter) verifyBound(actual adapter) error {
	if reason := actual.reject(); reason != "" {
		return fmt.Errorf("bound adapter %q: %s", actual.name, reason)
	}
	if actual.luid != a.luid || actual.vendor != a.vendor || actual.device != a.device {
		return fmt.Errorf("bound adapter %q LUID %016x does not match selection %016x", actual.name, actual.luid, a.luid)
	}
	return nil
}

const (
	side      = 64
	stride    = side * 4
	warmups   = 5
	samples   = 100
	maxFrames = 1_000_000
)

type rgba = [4]byte
type frame [side * stride]byte

func texel(x, y, iteration int) rgba {
	// Keep the original short test unchanged, but distinguish frames even
	// after the low byte wraps. The frame index fits in 24 bits.
	return rgba{
		byte(3*x + iteration),
		byte(5*y + 7*iteration + (iteration >> 8)),
		byte(x ^ y ^ iteration ^ (iteration >> 16)),
		255,
	}
}

func background(iteration int) rgba {
	if iteration%2 == 0 {
		return rgba{255, 0, 255, 0}
	}
	return rgba{0, 255, 255, 0}
}

func expected(x, y, iteration int, triangle bool) rgba {
	p := texel(x, y, iteration)
	if !triangle {
		return p
	}
	// Screen vertices (8,8), (56,8), (8,32). At pixel centers the
	// slanted edge x+2y=72 can never be an equality.
	if x < 8 || y < 8 || (2*x+1)+2*(2*y+1) >= 144 {
		return background(iteration)
	}
	return rgba{p[2], p[1], p[0], p[3]}
}

func (f *frame) fill(iteration int) {
	for y := range side {
		for x := range side {
			p := texel(x, y, iteration)
			copy(f[y*stride+4*x:], p[:])
		}
	}
}

func (f *frame) check(iteration int, triangle bool) error {
	for y := range side {
		for x := range side {
			got := rgba(f[y*stride+4*x:])
			if want := expected(x, y, iteration, triangle); got != want {
				return fmt.Errorf("iteration=%d pixel=(%d,%d) RGBA=%v expected=%v", iteration, x, y, got, want)
			}
		}
	}
	return nil
}

// Copy only active pixels; padding after the last mapped row need not exist.
func (f *frame) readRows(data []byte, pitch int) error {
	if pitch < stride || pitch > (len(data)-stride)/(side-1) {
		return fmt.Errorf("invalid readback pitch=%d bytes=%d", pitch, len(data))
	}
	for y := range side {
		copy(f[y*stride:], data[y*pitch:y*pitch+stride])
	}
	return nil
}

type times [samples]time.Duration

func nearestRank(sorted []time.Duration, p int) time.Duration {
	return sorted[(p*len(sorted)+99)/100-1]
}

func (t times) percentiles() (p50, p95, p99 time.Duration) {
	slices.Sort(t[:])
	return nearestRank(t[:], 50), nearestRank(t[:], 95), nearestRank(t[:], 99)
}

type frameStats struct {
	mean, p50, p95, p99, worst time.Duration
	slowest1, slowest01        time.Duration
}

// The caller supplies a non-empty, capped history. Sort it in place only
// after the last readback; no percentile work runs on the measured path.
func summarize(d []time.Duration) frameStats {
	slices.Sort(d)
	mean := func(n int) time.Duration {
		var total time.Duration
		for _, elapsed := range d[len(d)-n:] {
			total += elapsed
		}
		return total / time.Duration(n)
	}
	n := len(d)
	return frameStats{
		mean: mean(n), p50: nearestRank(d, 50), p95: nearestRank(d, 95),
		p99: nearestRank(d, 99), worst: d[n-1],
		slowest1: mean((n + 99) / 100), slowest01: mean((n + 999) / 1000),
	}
}

func measureFrames(n int, step func(int) error) (frameStats, error) {
	if n < 1 || n > maxFrames {
		return frameStats{}, fmt.Errorf("frame count must be in [1,%d]", maxFrames)
	}
	d := make([]time.Duration, n)
	for i := range d {
		start := time.Now()
		if err := step(warmups + samples + i); err != nil {
			return frameStats{}, fmt.Errorf("continuous frame=%d: %w", i, err)
		}
		d[i] = time.Since(start)
	}
	return summarize(d), nil
}
