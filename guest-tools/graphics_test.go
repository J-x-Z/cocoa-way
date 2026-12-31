package main

import (
	"runtime"
	"strings"
	"testing"
)

const graphicsQuery = `{"v":1,"id":4,"method":"status","diagnostics":"graphics"}`

func TestLocalGraphicsOption(t *testing.T) {
	args := []string{"--graphics-local"}
	if !localGraphicsOption("windows", "arm64", args) || !localGraphicsOption("windows", "amd64", args) ||
		localGraphicsOption("linux", "arm64", args) || localGraphicsOption("windows", "386", args) ||
		virtioOption("windows", "arm64", args) {
		t.Fatal("wrong local graphics scope")
	}
	for _, bad := range [][]string{nil, {diagnosticsD3D12Flag}, {"--graphics-local=1"},
		{localGraphicsFlag, serialFlag}, {localGraphicsFlag, "--allow-charmap"}} {
		if localGraphicsOption("windows", "arm64", bad) {
			t.Fatalf("accepted %q", bad)
		}
	}
}

func TestLocalGraphicsReport(t *testing.T) {
	available := true
	calls := 0
	got := localGraphicsReport(func() graphicsStatus {
		calls++
		return graphicsStatus{Execution: "native", DXGI: true, D3D11: true, D3D12: &available,
			Enumeration: "failed", HRESULT: "0x80004005", Adapters: []graphicsAdapter{
				{Kind: "candidate", VendorID: 12345, DeviceID: 23456, DriverVersion: "private",
					DeviceTest: "failed", HRESULT: "0x887a0005", D3D12Test: "created"},
				{Index: 1, Kind: "candidate", DeviceTest: "11_1", D3D12Test: "failed", D3D12HRESULT: "0x887a0004"},
				{Index: 2, Kind: "software", DeviceTest: "not_tested", D3D12Test: "not_tested"},
				{Index: 3, Kind: "descriptor_failed", HRESULT: "0x80070057"},
			}}
	})
	if calls != 1 || strings.Contains(got, "12345") || strings.Contains(got, "23456") || strings.Contains(got, "private") {
		t.Fatalf("calls=%d report=%q", calls, got)
	}
	for _, want := range []string{"Not a benchmark or a driver", "enumeration failed", "0x80004005",
		"D3D11: creation failed 0x887a0005; D3D12: device created",
		"D3D11: 11_1; D3D12: creation failed 0x887a0004", "Adapter 2: software; not tested",
		"could not read adapter description", "0x80070057"} {
		if !strings.Contains(got, want) {
			t.Errorf("missing %q in %q", want, got)
		}
	}
}

func TestLocalGraphicsUnavailable(t *testing.T) {
	available := false
	r := graphicsStatus{Execution: "native", D3D12: &available, Enumeration: "complete"}
	probe := func() graphicsStatus { return r }
	if got := localGraphicsReport(probe); !strings.Contains(got, "no adapters") ||
		!strings.Contains(got, "D3D12CreateDevice unavailable") {
		t.Fatal(got)
	}
	available = true
	r.Execution = "emulated"
	r.Adapters = []graphicsAdapter{{Kind: "candidate", DeviceTest: "not_tested", D3D12Test: "not_tested"}}
	if got := localGraphicsReport(probe); !strings.Contains(got, "native execution required") ||
		strings.Contains(got, "device created") {
		t.Fatal(got)
	}
}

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

func TestGraphicsV1AdapterWire(t *testing.T) {
	g := guest{graphics: func() graphicsStatus {
		return graphicsStatus{Execution: "native", DXGI: true, D3D11: true, Enumeration: "complete",
			Adapters: []graphicsAdapter{{Kind: "candidate", VendorID: 1, DeviceID: 2, DeviceTest: "11_1"}}}
	}}
	lines := exchange(t, g, greet+"\n"+graphicsQuery+"\n")
	const want = `"graphics":{"execution":"native","dxgi":true,"d3d11":true,"compiler_47":false,"enumeration":"complete",` +
		`"adapters":[{"index":0,"kind":"candidate","vendor_id":1,"device_id":2,"device_test":"11_1"}]}}}`
	if len(lines) != 2 || !strings.HasSuffix(lines[1], want) {
		t.Fatal(lines)
	}
}

func TestD3D12DeviceResults(t *testing.T) {
	for _, tc := range []struct {
		hr     uint32
		device bool
		want   string
		hex    string
	}{
		{0, true, "created", ""},
		{0, false, "invalid_result", ""},
		{1, false, "invalid_result", ""},
		{1, true, "invalid_result", ""},
		{0x80000000, false, "failed", "0x80000000"},
		{0x887a0005, false, "failed", "0x887a0005"},
	} {
		a := graphicsAdapter{Kind: "candidate", DeviceTest: "failed", HRESULT: "0x887a0004"}
		calls := 0
		a.checkD3D12(true, true, func() (uint32, bool) {
			calls++
			return tc.hr, tc.device
		})
		if calls != 1 || a.D3D12Test != tc.want || a.D3D12HRESULT != tc.hex ||
			a.DeviceTest != "failed" || a.HRESULT != "0x887a0004" {
			t.Errorf("%+v: %d calls, %+v", tc, calls, a)
		}
	}
}

func TestD3D12Eligibility(t *testing.T) {
	for _, kind := range []string{"candidate", "software", "remote", "basic", "excluded", "unknown", "descriptor_failed"} {
		for _, mode := range []struct{ native, available bool }{{true, true}, {true, false}, {false, true}} {
			a := graphicsAdapter{Kind: kind, DeviceTest: "not_tested"}
			want := "not_tested"
			if mode.native && mode.available && kind == "candidate" {
				want = "created"
			}
			a.checkD3D12(mode.native, mode.available, func() (uint32, bool) {
				if want == "not_tested" {
					t.Fatalf("unexpected creation for %s %+v", kind, mode)
				}
				return 0, true
			})
			if a.D3D12Test != want || a.D3D12HRESULT != "" {
				t.Errorf("%+v: %+v", mode, a)
			}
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
