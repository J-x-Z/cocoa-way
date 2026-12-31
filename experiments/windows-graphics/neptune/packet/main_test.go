package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"testing"
)

func TestFixture(t *testing.T) {
	// SHA-256 of host/probe --emit after the pinned DXMT pixel checks.
	const digest = "d9942446cc7eaa900c8a961902a3d457a85ee56e9b5a89d6baf5170b3c208a7a"
	var out bytes.Buffer
	if run(nil, &out) != 0 || out.String() != "CW_NPT2 676 "+digest+"\n" {
		t.Fatalf("unexpected summary: %q", out.String())
	}
	out.Reset()
	if run([]string{"--emit"}, &out) != 0 || out.Len() != 676 {
		t.Fatalf("expected 676 raw bytes, got %d", out.Len())
	}
	b := out.Bytes()
	for offset, want := range map[int]string{
		0:        "2b4c00ff",                         // clear
		40:       "8988883da7a6a63ec8c7473f0000803f", // float32 RGBA
		56:       "274c00ff",                         // copy
		56 + 60:  "010000000000000003000000",         // unaligned count, then left
		148:      "00000300",                         // update
		148 + 16: "10020000",                         // 528 bytes
		148 + 68: "000000000000000000000000",         // pad and context
	} {
		if got := hex.EncodeToString(b[offset : offset+len(want)/2]); got != want {
			t.Errorf("offset %d: got %s, want %s", offset, got, want)
		}
	}
	for y := range 7 {
		end := 148 + 80 + (y+1)*64
		if !bytes.Equal(b[end-12:end], bytes.Repeat([]byte{0xe7}, 12)) {
			t.Errorf("row %d: wrong payload padding", y)
		}
	}
	sum := sha256.Sum256(b)
	if hex.EncodeToString(sum[:]) != digest {
		t.Errorf("wire digest: %x", sum)
	}
}

func TestRejectArguments(t *testing.T) {
	for _, args := range [][]string{{""}, {"--input"}, {"--emit=1"}, {"--emit", "x"}, {"--emit", "--emit"}} {
		var out bytes.Buffer
		if run(args, &out) != 2 || out.Len() != 0 {
			t.Errorf("expected rejection with empty stdout for %q", args)
		}
	}
}
