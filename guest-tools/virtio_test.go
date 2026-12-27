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
