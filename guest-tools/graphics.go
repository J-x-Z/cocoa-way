package main

import (
	"fmt"
	"strings"
)

const (
	maxAdapters       = 8
	dxgiErrorNotFound = 0x887a0002
	level11_1         = 0xb100
	level11_0         = 0xb000
)

type graphicsStatus struct {
	Execution   string            `json:"execution"`
	DXGI        bool              `json:"dxgi"`
	D3D11       bool              `json:"d3d11"`
	Compiler47  bool              `json:"compiler_47"`
	Enumeration string            `json:"enumeration"`
	HRESULT     string            `json:"hresult,omitempty"`
	Adapters    []graphicsAdapter `json:"adapters"`
}

type graphicsAdapter struct {
	Index         uint32 `json:"index"`
	Kind          string `json:"kind"`
	VendorID      uint32 `json:"vendor_id"`
	DeviceID      uint32 `json:"device_id"`
	DriverVersion string `json:"driver_version,omitempty"`
	DeviceTest    string `json:"device_test"`
	HRESULT       string `json:"hresult,omitempty"`
}

// Only the model IDs cross the pipe. Name and LUID are local exclusion hints,
// consistent with experiments/windows-graphics/probe, not proof of hardware.
func adapterKind(name string, vendor, device, flags uint32, luid uint64) string {
	switch {
	case flags&2 != 0:
		return "software"
	case flags&1 != 0:
		return "remote"
	case vendor == 0x1414 && (device == 0x008c || device == 0x008d || device == 0x5353):
		return "basic"
	case luid == 0 || strings.TrimSpace(name) == "" || flags != 0:
		return "unknown"
	}
	name = strings.ToLower(strings.Join(strings.Fields(name), ""))
	for _, marker := range []string{"basic", "warp", "software", "reference", "remotedisplay",
		"rdpdd", "rdpdisplay", "llvmpipe", "softpipe", "swiftshader", "lavapipe"} {
		if strings.Contains(name, marker) {
			return "excluded"
		}
	}
	return "candidate"
}

func (a *graphicsAdapter) checkDevice(create func() (level, hr uint32, created bool)) {
	if a.Kind != "candidate" {
		return
	}
	level, hr, created := create()
	switch {
	case hr != 0:
		a.DeviceTest = "failed"
		a.HRESULT = fmt.Sprintf("0x%08x", hr)
	case !created || (level != level11_1 && level != level11_0):
		a.DeviceTest = "invalid_result"
	case level == level11_1:
		a.DeviceTest = "11_1"
	default:
		a.DeviceTest = "11_0"
	}
}

func (r *graphicsStatus) enumerate(next func(uint32) (graphicsAdapter, uint32)) {
	for i := range uint32(maxAdapters) {
		a, hr := next(i)
		switch {
		case hr == dxgiErrorNotFound:
			r.Enumeration = "complete"
			return
		case hr != 0 || a.Kind == "":
			r.Enumeration = "failed"
			if hr != 0 {
				r.HRESULT = fmt.Sprintf("0x%08x", hr)
			}
			return
		}
		a.Index = i
		r.Adapters = append(r.Adapters, a)
	}
	r.Enumeration = "limited"
}
