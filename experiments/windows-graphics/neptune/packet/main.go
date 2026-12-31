// Command packet reproduces only the three Neptune v2 submissions in probe.m.
package main

import (
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"io"
	"math"
	"os"
	"strconv"
)

func fixture() []byte {
	const pitch, rows = 64, 7
	const payload = pitch * rows
	b := make([]byte, 56+92+80+payload)
	le := binary.LittleEndian

	// Zero-filled fields include flags, reserved words and subresource indices.
	clr := b[:56]
	le.PutUint32(clr, 0xff004c2b) // ID3D11DeviceContext::ClearRenderTargetView
	le.PutUint64(clr[8:], 1)
	le.PutUint32(clr[16:], uint32(len(clr)))
	le.PutUint64(clr[24:], 2) // view
	le.PutUint64(clr[32:], 4)
	for i, c := range [...]byte{17, 83, 199, 255} {
		le.PutUint32(clr[40+4*i:], math.Float32bits(float32(c)/255))
	}

	region := b[56 : 56+92]
	le.PutUint32(region, 0xff004c27) // ID3D11DeviceContext::CopySubresourceRegion
	le.PutUint64(region[8:], 1)
	le.PutUint32(region[16:], uint32(len(region)))
	le.PutUint64(region[24:], 4) // staging
	le.PutUint32(region[36:], 11)
	le.PutUint32(region[40:], 2)
	le.PutUint64(region[48:], 3) // target
	le.PutUint64(region[60:], 1) // packed presence count; no alignment gap
	for i, v := range [...]uint32{3, 5, 0, 20, 14, 1} {
		le.PutUint32(region[68+4*i:], v)
	}

	update := b[56+92:]
	le.PutUint32(update, 0x00030000) // RESOURCE_UPDATE, immediate context 0
	le.PutUint64(update[8:], 3)
	le.PutUint32(update[16:], uint32(len(update)))
	le.PutUint32(update[28:], pitch)
	le.PutUint32(update[32:], payload)
	le.PutUint32(update[36:], payload)
	le.PutUint32(update[40:], 1)
	for i, v := range [...]uint32{5, 6, 0, 18, 13, 1} {
		le.PutUint32(update[44+4*i:], v)
	}
	for y := range rows {
		row := update[80+y*pitch : 80+(y+1)*pitch]
		for x := range 13 {
			p := row[4*x:]
			p[0], p[1] = byte(192+x), byte(96+y)
			p[2], p[3] = byte(11*x+5*y), byte(128-x-y)
		}
		for i := 13 * 4; i < pitch; i++ {
			row[i] = 0xe7
		}
	}
	return b
}

func run(args []string, out io.Writer) int {
	if len(args) != 0 && (len(args) != 1 || args[0] != "--emit") {
		return 2
	}
	b := fixture()
	if len(args) == 0 {
		sum := sha256.Sum256(b)
		b = []byte("CW_NPT2 " + strconv.Itoa(len(b)) + " " + hex.EncodeToString(sum[:]) + "\n")
	}
	if n, err := out.Write(b); err != nil || n != len(b) {
		return 1
	}
	return 0
}

func main() {
	os.Exit(run(os.Args[1:], os.Stdout))
}
