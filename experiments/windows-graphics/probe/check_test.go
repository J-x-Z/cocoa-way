package main

import (
	"errors"
	"strings"
	"testing"
	"time"
)

func TestAdapterSelection(t *testing.T) {
	gpu := adapter{name: "Virtual 3D GPU", vendor: 0x1234, device: 1, luid: 41}
	if gpu.reject() != "" || gpu.verifyBound(gpu) != nil {
		t.Fatal("valid adapter rejected")
	}
	for _, name := range []string{"Microsoft Basic Render Driver", "BasicDisplay", "WArP",
		"Software Rasterizer", "Microsoft Remote Display Adapter", "llvmpipe", "SwiftShader", " "} {
		a := gpu
		a.name = name
		if a.reject() == "" || gpu.verifyBound(a) == nil {
			t.Errorf("accepted %q", name)
		}
	}
	for _, flags := range []uint32{1, 2, 3} {
		a := gpu
		a.flags = flags
		if a.reject() == "" || gpu.verifyBound(a) == nil {
			t.Errorf("accepted DXGI flags %#x", flags)
		}
	}
	for _, id := range []uint32{0x008c, 0x008d, 0x5353} {
		a := gpu
		a.vendor, a.device = 0x1414, id
		if a.reject() == "" {
			t.Errorf("accepted Microsoft device %#x", id)
		}
	}
	other := gpu
	other.luid++
	if gpu.verifyBound(other) == nil {
		t.Fatal("accepted different device LUID")
	}
}

func TestTriangle(t *testing.T) {
	// Independent span fixture for iteration 1: 48 columns, shrinking
	// by two per row. First row covers x=8..54, last covers only x=8.
	var out frame
	for y := range side {
		for x := range side {
			p := rgba{0, 255, 255, 0}
			if y >= 8 && y < 32 && x >= 8 && x <= 54-2*(y-8) {
				p = rgba{byte(x ^ y ^ 1), byte(5*y + 7), byte(3*x + 1), 255}
			}
			copy(out[y*stride+x*4:], p[:])
		}
	}
	if err := out.check(1, true); err != nil {
		t.Fatal(err)
	}
	for _, xy := range [][2]int{{8, 8}, {54, 8}, {55, 8}, {8, 31}, {8, 32}, {63, 63}} {
		i := xy[1]*stride + xy[0]*4
		out[i] ^= 1
		if out.check(1, true) == nil {
			t.Errorf("missed corruption at %v", xy)
		}
		out[i] ^= 1
	}
	if out.check(3, true) == nil || out.check(1, false) == nil {
		t.Fatal("accepted stale render or render instead of direct copy")
	}
}

func TestPitchedCopy(t *testing.T) {
	const pitch = stride + 64
	var input, got frame
	input.fill(104)
	if p := rgba(input[len(input)-4:]); p != (rgba{37, 19, 104, 255}) {
		t.Fatalf("unexpected wrapped texel %v", p)
	}
	data := make([]byte, (side-1)*pitch+stride)
	for y := range side {
		copy(data[y*pitch:], input[y*stride:(y+1)*stride])
	}
	if err := got.readRows(data, pitch); err != nil || got != input {
		t.Fatalf("padded readback differs: %v", err)
	}
	if err := got.check(104, false); err != nil {
		t.Fatal(err)
	}
	if got.check(103, false) == nil || got.check(104, true) == nil {
		t.Fatal("accepted stale copy or copy instead of render")
	}
	if got.readRows(data[:len(data)-1], pitch) == nil || got.readRows(data, stride-1) == nil {
		t.Fatal("accepted truncated data or pitch")
	}
}

func TestNearestRank(t *testing.T) {
	var tms times
	for i := range tms {
		tms[i] = time.Duration(samples-i) * time.Microsecond
	}
	a, b, c := tms.percentiles()
	if a != 50*time.Microsecond || b != 95*time.Microsecond || c != 99*time.Microsecond {
		t.Fatalf("p50=%v p95=%v p99=%v", a, b, c)
	}
}

func TestContinuousStats(t *testing.T) {
	// 2,001 descending observations: the slowest fractions round up to
	// 21 and 3 observations, not 20 and 2.
	d := make([]time.Duration, 2001)
	for i := range d {
		d[i] = time.Duration(len(d) - i)
	}
	want := frameStats{
		mean: 1001, p50: 1001, p95: 1901, p99: 1981, worst: 2001,
		slowest1: 1991, slowest01: 2000,
	}
	if got := summarize(d); got != want {
		t.Fatalf("stats=%+v want=%+v", got, want)
	}
	if got := summarize([]time.Duration{7}); got != (frameStats{7, 7, 7, 7, 7, 7, 7}) {
		t.Fatalf("single frame stats=%+v", got)
	}
}

func TestContinuousFrames(t *testing.T) {
	const first = warmups + samples
	calls := 0
	step := func(i int) error {
		if i != first+calls {
			t.Fatalf("iteration=%d want=%d", i, first+calls)
		}
		calls++
		return nil
	}
	for _, n := range []int{-1, 0, maxFrames + 1} {
		if _, err := measureFrames(n, step); err == nil || calls != 0 {
			t.Fatalf("invalid count %d: calls=%d err=%v", n, calls, err)
		}
	}
	if _, err := measureFrames(257, step); err != nil || calls != 257 {
		t.Fatalf("calls=%d err=%v", calls, err)
	}

	calls = 0
	failure := errors.New("readback failed")
	got, err := measureFrames(10, func(i int) error {
		if i == first+2 {
			return failure
		}
		return step(i)
	})
	if !errors.Is(err, failure) || !strings.Contains(err.Error(), "frame=2") || calls != 2 || got != (frameStats{}) {
		t.Fatalf("expected immediate failure without partial stats: calls=%d stats=%+v err=%v", calls, got, err)
	}
}

func TestContinuousRejectsStalePixels(t *testing.T) {
	const first = warmups + samples
	var stale frame
	for y := range side {
		for x := range side {
			p := expected(x, y, first, true)
			copy(stale[y*stride+4*x:], p[:])
		}
	}
	if err := stale.check(first, true); err != nil {
		t.Fatal(err)
	}
	for _, delta := range []int{256, 65536, maxFrames - 1} {
		if stale.check(first+delta, true) == nil {
			t.Errorf("accepted a render from %d iterations ago", delta)
		}
	}
}
