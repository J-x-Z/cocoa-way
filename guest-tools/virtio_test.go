package main

import (
	"bytes"
	"io"
	"os"
	"runtime"
	"strconv"
	"strings"
	"testing"
)

type testPort struct {
	io.Reader
	io.Writer
}

const d3d12Query = `{"v":1,"id":4,"method":"status","diagnostics":"graphics_d3d12"}`

func TestD3D12OneShot(t *testing.T) {
	args := []string{"--virtio-diagnostics-d3d12"}
	if !virtioOption("windows", "arm64", args) || virtioOption("windows", "amd64", args) ||
		virtioOption("linux", "arm64", args) || virtioOption("windows", "arm64", append(args, "--virtio-serial")) {
		t.Fatal("unexpected D3D12 opt-in")
	}
	const input = greet + "\n" + query + "\n" + d3d12Query + "\n" + d3d12Query + "\n"
	for _, available := range []bool{false, true} {
		var out bytes.Buffer
		calls := 0
		err := runD3D12Diagnostics(testPort{strings.NewReader(input), &out}, func() graphicsStatus {
			calls++
			a := graphicsAdapter{Kind: "candidate", VendorID: 1, DeviceID: 2, DeviceTest: "11_0"}
			a.checkD3D12(true, available, func() (uint32, bool) { return 0x887a0004, false })
			b := graphicsAdapter{Index: 1, Kind: "descriptor_failed", DeviceTest: "not_tested", HRESULT: "0x80004005"}
			b.checkD3D12(true, available, nil)
			return graphicsStatus{Execution: "native", DXGI: true, D3D11: true, D3D12: &available,
				Enumeration: "complete", Adapters: []graphicsAdapter{a, b}}
		})
		test := `"d3d12_test":"not_tested"`
		if available {
			test = `"d3d12_test":"failed","d3d12_hresult":"0x887a0004"`
		}
		base := `"os":"` + runtime.GOOS + `","arch":"` + runtime.GOARCH + `"`
		want := `{"v":1,"id":4,"result":{` + base + `,"graphics":{"execution":"native","dxgi":true,"d3d11":true,"d3d12":` +
			strconv.FormatBool(available) + `,"compiler_47":false,"enumeration":"complete","adapters":[` +
			`{"index":0,"kind":"candidate","vendor_id":1,"device_id":2,"device_test":"11_0",` + test + `},` +
			`{"index":1,"kind":"descriptor_failed","vendor_id":0,"device_id":0,"device_test":"not_tested","hresult":"0x80004005","d3d12_test":"not_tested"}]}}}`
		got := strings.Split(out.String(), "\n")
		if err != nil || calls != 1 || len(got) != 5 || got[0] != "CW_WINDOWS_D3D12_V1" ||
			!strings.HasSuffix(got[1], `"capabilities":["status"]}}`) ||
			got[2] != `{"v":1,"id":2,"result":{`+base+`}}` || got[3] != want || got[4] != "" {
			t.Fatalf("calls=%d err=%v output=%q", calls, err, out.String())
		}
	}
}

func TestD3D12Scope(t *testing.T) {
	const prefix = greet + "\n" + query + "\n"
	noProbe := func() graphicsStatus {
		t.Fatal("probe before explicit D3D12 authorization")
		return graphicsStatus{}
	}
	for _, in := range []string{
		"", prefix, d3d12Query + "\n", greet + "\n" + d3d12Query + "\n",
		prefix + graphicsQuery + "\n", prefix + d3d12Query,
		prefix + strings.Replace(d3d12Query, `"id":4`, `"id":5`, 1) + "\n",
		prefix + strings.Replace(d3d12Query, "}", `,"diagnostics":"graphics_d3d12"}`, 1) + "\n",
		prefix + strings.Replace(d3d12Query, "}", `,"adapter":0}`, 1) + "\n",
		prefix + d3d12Query + strings.Repeat(" ", frameLimit) + "\n",
	} {
		if err := runD3D12Diagnostics(testPort{strings.NewReader(in), io.Discard}, noProbe); err == nil {
			t.Fatalf("accepted invalid one-shot exchange (%d bytes)", len(in))
		}
	}

	const input = prefix + d3d12Query + "\n"
	const rejected = `{"v":1,"id":0,"error":"invalid_request"}`
	var out bytes.Buffer
	if err := runDiagnostics(testPort{strings.NewReader(input), &out}, noProbe); err == nil ||
		!strings.HasPrefix(out.String(), "CW_WINDOWS_V1\n") {
		t.Fatal("legacy one-shot accepted D3D12 or changed its marker")
	}
	out.Reset()
	if err := serveVirtioSerial(testPort{strings.NewReader(input), &out}, noProbe); err != nil ||
		!strings.HasSuffix(out.String(), rejected+"\n") {
		t.Fatal("legacy serial accepted D3D12")
	}
	if lines := exchange(t, guest{graphics: noProbe}, input); len(lines) != 3 || lines[2] != rejected {
		t.Fatal("stdio accepted D3D12")
	}
}

func TestOneShotDiagnostics(t *testing.T) {
	args := []string{"--virtio-diagnostics"}
	if !virtioOption("windows", "arm64", args) || virtioOption("windows", "amd64", args) ||
		virtioOption("linux", "arm64", args) || virtioOption("windows", "arm64", append(args, "--allow-charmap")) {
		t.Fatal("unexpected diagnostic opt-in")
	}
	const hello = "{\"v\":1,\"id\":1,\"method\":\"hello\"}\n"
	const status = "{\"v\":1,\"id\":2,\"method\":\"status\"}\n"
	const graphics = "{\"v\":1,\"id\":4,\"method\":\"status\",\"diagnostics\":\"graphics\"}\n"
	const sequence = hello + status + graphics
	for _, in := range []string{"", hello, hello + status, status + hello, hello + graphics,
		strings.TrimSpace(sequence), sequence + graphics} {
		var out bytes.Buffer
		count := 0
		err := runDiagnostics(testPort{strings.NewReader(in), &out}, func() graphicsStatus {
			count++
			return graphicsStatus{}
		})
		if strings.HasPrefix(in, sequence) {
			if err != nil || count != 1 || strings.Count(out.String(), "\n") != 4 {
				t.Fatalf("one-shot: %v, %d probes", err, count)
			}
		} else if err == nil || count != 0 {
			t.Fatalf("accepted incomplete or reordered exchange %q", in)
		}
	}
}

func TestVirtioOption(t *testing.T) {
	only := []string{"--virtio-serial"}
	if !virtioOption("windows", "arm64", only) || virtioOption("linux", "arm64", only) ||
		virtioOption("windows", "amd64", only) {
		t.Fatal("wrong platform gate")
	}
	for _, args := range [][]string{nil, {"--allow-charmap"}, {"--virtio-serial=other"},
		{"--virtio-serial", "--allow-charmap"}, {"--virtio-serial", "other"}} {
		if virtioOption("windows", "arm64", args) {
			t.Fatalf("accepted %q", args)
		}
	}
}

func TestVirtioReadOnly(t *testing.T) {
	for _, probe := range []bool{false, true} {
		calls := 0
		lines := []string{graphicsQuery, greet, query, list,
			`{"v":1,"id":5,"method":"apps.launch","app_id":"anything"}`,
			`{"v":1,"id":6,"method":"exec"}`}
		if probe {
			lines = append(lines, graphicsQuery, graphicsQuery)
		}
		var out bytes.Buffer
		err := serveVirtioSerial(testPort{strings.NewReader(strings.Join(lines, "\n") + "\n"), &out}, func() graphicsStatus {
			calls++
			return graphicsStatus{Execution: "native", Enumeration: "unavailable", Adapters: []graphicsAdapter{}}
		})
		got := strings.Split(strings.TrimSuffix(out.String(), "\n"), "\n")
		if err != nil || len(got) != len(lines)+1 || got[0] != "CW_WINDOWS_V1" ||
			!strings.Contains(got[1], "hello_required") ||
			!strings.HasSuffix(got[2], `"capabilities":["status"]}}`) || strings.Contains(got[3], "graphics") ||
			strings.Count(out.String(), "unsupported_method") != 3 || calls != 0 && !probe ||
			probe && (calls != 1 || got[7] != got[8] || !strings.Contains(got[7], "graphics")) {
			t.Fatalf("calls=%d err=%v output=%q", calls, err, got)
		}
	}
}

// Local Swift spawn fixture only: substitute the test process platform on
// the wire. The port marker, handshake, request handling and cache are real.
type fixturePort struct{ *os.File }

func (p fixturePort) Write(b []byte) (int, error) {
	n := len(b)
	b = bytes.Replace(b, []byte("\"os\":\""+runtime.GOOS+"\""), []byte("\"os\":\"windows\""), 1)
	b = bytes.Replace(b, []byte("\"arch\":\""+runtime.GOARCH+"\""), []byte("\"arch\":\"arm64\""), 1)
	if _, err := p.File.Write(b); err != nil {
		return 0, err
	}
	return n, nil
}

func TestVirtioInheritedPort(t *testing.T) {
	raw := os.Getenv("CW_GUEST_FIXTURE_FD")
	if raw == "" {
		t.Skip("launched by the Swift socketpair test only")
	}
	fd, err := strconv.Atoi(raw)
	if err != nil || fd < 3 {
		t.Fatal("invalid test FD")
	}
	f := os.NewFile(uintptr(fd), "guest-test")
	defer f.Close()
	info, err := f.Stat()
	if err != nil || info.Mode()&os.ModeSocket == 0 {
		t.Fatal("not a local test socket")
	}
	var control [4]byte
	if _, err := io.ReadFull(os.Stdin, control[:]); err != nil || string(control[:]) != "ping" {
		t.Fatal("lost separate stdin")
	}
	calls := 0
	err = serveVirtioSerial(fixturePort{f}, func() graphicsStatus {
		calls++
		return graphicsStatus{Execution: "native", Enumeration: "unavailable", Adapters: []graphicsAdapter{}}
	})
	if err != nil || calls != 1 {
		t.Fatalf("exchange: %v (%d probes)", err, calls)
	}
	if _, err := os.Stdout.WriteString("pong\n"); err != nil {
		t.Fatal("lost separate stdout")
	}
}
