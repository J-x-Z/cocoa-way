package main

import (
	"runtime"
	"strings"
	"testing"
)

const graphicsQuery = `{"v":1,"id":4,"method":"status","diagnostics":"graphics"}`

func TestGraphicsNegotiation(t *testing.T) {
	calls := 0
	g := guest{graphics: func() graphicsStatus {
		calls++
		return graphicsStatus{Execution: "native", Enumeration: "unavailable", Adapters: []graphicsAdapter{}}
	}}
	input := strings.Join([]string{graphicsQuery, greet, query, graphicsQuery, graphicsQuery, query, ""}, "\n")
	lines := exchange(t, g, input)
	plain := `{"v":1,"id":2,"result":{"os":"` + runtime.GOOS + `","arch":"` + runtime.GOARCH + `"}}`
	report := `"graphics":{"execution":"native","dxgi":false,"d3d11":false,"compiler_47":false,"enumeration":"unavailable","adapters":[]}}}`
	if len(lines) != 6 || calls != 1 || lines[0] != `{"v":1,"id":4,"error":"hello_required"}` ||
		!strings.HasSuffix(lines[1], `"capabilities":["status"]}}`) || lines[2] != plain ||
		!strings.HasSuffix(lines[3], report) || lines[4] != lines[3] || lines[5] != plain {
		t.Fatalf("calls=%d replies=%v", calls, lines)
	}
	exchange(t, g, greet+"\n"+graphicsQuery+"\n")
	if calls != 2 {
		t.Fatal("reused a report across pipes")
	}
	lines = exchange(t, guest{}, greet+"\n"+graphicsQuery+"\n"+query+"\n")
	if lines[1] != `{"v":1,"id":4,"error":"diagnostics_unavailable"}` || lines[2] != plain {
		t.Fatal(lines)
	}
}

func TestGraphicsScope(t *testing.T) {
	s := session{guest: guest{graphics: func() graphicsStatus {
		t.Fatal("unexpected probe")
		return graphicsStatus{}
	}}}
	s.handle([]byte(greet))
	s.handle([]byte(query))
	for _, line := range []string{
		`{"v":1,"id":1,"method":"hello","diagnostics":"graphics"}`,
		`{"v":1,"id":2,"method":"apps.list","diagnostics":"graphics"}`,
		`{"v":1,"id":2,"method":"status","diagnostics":"graphics","app_id":"a"}`,
		`{"v":1,"id":2,"method":"status","diagnostics":"graphics","adapter":0}`,
		`{"v":1,"id":2,"method":"status","diagnostics":"graphics","diagnostics":"graphics"}`,
		`{"v":1,"id":2,"method":"status","diagnostics":"dxdiag.exe"}`,
		`{"v":1,"id":2,"method":"status","diagnostics":["graphics"]}`,
	} {
		if got := s.handle([]byte(line)); got.Error != "invalid_request" {
			t.Errorf("accepted %s: %+v", line, got)
		}
	}
}

func TestGraphicsAdapterPolicy(t *testing.T) {
	for _, tc := range []struct {
		name                  string
		vendor, device, flags uint32
		luid                  uint64
		want                  string
	}{
		{"Display", 1, 2, 2, 3, "software"},
		{"Display", 1, 2, 1, 3, "remote"},
		{"Display", 0x1414, 0x008c, 0, 3, "basic"},
		{"Microsoft Basic Display Adapter", 1, 2, 0, 3, "excluded"},
		{"W A R P", 1, 2, 0, 3, "excluded"},
		{"Display", 1, 2, 0, 0, "unknown"},
		{"Display", 1, 2, 4, 3, "unknown"},
		{" ", 1, 2, 0, 3, "unknown"},
		{"Display", 1, 2, 0, 3, "candidate"},
	} {
		kind := adapterKind(tc.name, tc.vendor, tc.device, tc.flags, tc.luid)
		a := graphicsAdapter{Kind: kind, DeviceTest: "not_tested"}
		called := false
		a.checkDevice(func() (uint32, uint32, bool) {
			called = true
			return level11_1, 0, true
		})
		if kind != tc.want || called != (tc.want == "candidate") ||
			called && a.DeviceTest != "11_1" || !called && a.DeviceTest != "not_tested" {
			t.Errorf("%+v: called=%v %+v", tc, called, a)
		}
	}
}

func TestGraphicsDeviceResults(t *testing.T) {
	for _, tc := range []struct {
		level, hr uint32
		created   bool
		want, hex string
	}{
		{level11_0, 0, true, "11_0", ""},
		{level11_1, 0x887a0004, false, "failed", "0x887a0004"},
		{level11_0, 0, false, "invalid_result", ""},
		{0xa100, 0, true, "invalid_result", ""},
	} {
		a := graphicsAdapter{Kind: "candidate"}
		a.checkDevice(func() (uint32, uint32, bool) { return tc.level, tc.hr, tc.created })
		if a.DeviceTest != tc.want || a.HRESULT != tc.hex {
			t.Errorf("%+v: %+v", tc, a)
		}
	}
}

func TestGraphicsEnumeration(t *testing.T) {
	for _, tc := range []struct {
		n         uint32
		stop      uint32
		want, hex string
	}{
		{0, dxgiErrorNotFound, "complete", ""},
		{2, dxgiErrorNotFound, "complete", ""},
		{1, 0x887a0005, "failed", "0x887a0005"},
		{1, 0, "failed", ""}, // S_OK with a nil adapter
		{maxAdapters, 0, "limited", ""},
	} {
		var r graphicsStatus
		r.enumerate(func(i uint32) (graphicsAdapter, uint32) {
			if i >= maxAdapters {
				t.Fatal("enumerated past the cap")
			}
			if i >= tc.n {
				return graphicsAdapter{}, tc.stop
			}
			return graphicsAdapter{Kind: "descriptor_failed", DeviceTest: "not_tested"}, 0
		})
		if r.Enumeration != tc.want || r.HRESULT != tc.hex || len(r.Adapters) != int(tc.n) {
			t.Errorf("%+v: %+v", tc, r)
		}
		for i, a := range r.Adapters {
			if int(a.Index) != i {
				t.Fatal("lost DXGI index")
			}
		}
	}
}
