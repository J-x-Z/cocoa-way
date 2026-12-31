package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"os"
	"runtime"
	"strings"
	"testing"
	"testing/fstest"
	"time"
)

func TestPublishOption(t *testing.T) {
	const flag = "--publish-apps"
	if !publishOption("linux", []string{flag}) {
		t.Fatal("missing Linux publish option")
	}
	for _, tc := range []struct {
		platform string
		args     []string
	}{
		{"windows", []string{flag}}, {"darwin", []string{flag}},
		{"linux", []string{flag, "--allow-calculator"}},
		{"linux", []string{"--allow-calculator", flag}},
		{"linux", []string{flag, flag}}, {"linux", []string{flag + "=other"}},
	} {
		if _, valid := launchOption(tc.platform, tc.args); valid || publishOption(tc.platform, tc.args) {
			t.Errorf("accepted %s %q", tc.platform, tc.args)
		}
	}
}

func TestFindAppPort(t *testing.T) {
	target := &fstest.MapFile{Data: []byte("org.cocoaway.guest.v1\n")}
	ports := fstest.MapFS{
		"vport0p0/dev":  {Data: []byte("240:0\n")},
		"vport0p1/name": {Data: []byte("org.cocoaway.guest.v10\n")},
		"vport12p3/dev": {Data: []byte("241:3\n")},
	}
	if _, _, err := findAppPort(ports); err == nil {
		t.Fatal("accepted nonmatching port")
	}
	for _, node := range []string{"tty0", "vportp1", "vport1p", "vport1p-1", "vport1p2p3"} {
		ports[node+"/name"] = target
		ports[node+"/dev"] = ports["vport12p3/dev"]
		if _, _, err := findAppPort(ports); err == nil {
			t.Errorf("accepted %s", node)
		}
		delete(ports, node+"/name")
		delete(ports, node+"/dev")
	}
	ports["vport12p3/name"] = target
	if name, dev, err := findAppPort(ports); err != nil || name != "vport12p3" || dev != "241:3" {
		t.Fatal("wrong port identity")
	}
	ports["vport0p0/name"] = target
	if _, _, err := findAppPort(ports); err == nil {
		t.Fatal("accepted ambiguous port")
	}
}

type stubConsole struct {
	input *strings.Reader
	out   bytes.Buffer
	empty int
}

func (c *stubConsole) Read(p []byte) (int, error) {
	if c.empty > 0 {
		c.empty--
		if c.empty == 0 {
			return 0, io.EOF
		}
		return 0, nil
	}
	return c.input.Read(p[:min(5, len(p))])
}

func (c *stubConsole) Write(p []byte) (int, error) {
	return c.out.Write(p[:min(3, len(p))])
}

const appRequests = greet + "\n" + query + "\n" + list + "\n"

func TestExchangeApps(t *testing.T) {
	port := &stubConsole{input: strings.NewReader(appRequests + "CW_APPS_OK\n"), empty: 2}
	calls := 0
	g := guest{list: func() (catalog, error) {
		calls++
		return catalog{Apps: []app{{Name: "Browser"}}}, nil
	}}
	if err := exchangeApps(port, g, time.Now().Add(time.Second)); err != nil {
		t.Fatal(err)
	}
	lines := strings.Split(port.out.String(), "\n")
	if calls != 1 || port.input.Len() != 0 || len(lines) != 5 || lines[0] != "CW_APPS_V1" || lines[4] != "" {
		t.Fatal("unexpected transaction framing")
	}
	var result struct {
		Version int     `json:"v"`
		ID      uint32  `json:"id"`
		Result  catalog `json:"result"`
	}
	if !json.Valid([]byte(lines[1])) || !strings.HasPrefix(lines[1], `{"v":1,"id":1,"result":{"protocol":"cocoa-way.guest","session":"`) ||
		!strings.HasSuffix(lines[1], `","capabilities":["status","apps.list"]}}`) ||
		lines[2] != `{"v":1,"id":2,"result":{"os":"`+runtime.GOOS+`","arch":"`+runtime.GOARCH+`"}}` ||
		json.Unmarshal([]byte(lines[3]), &result) != nil || result.Version != 1 || result.ID != 3 || len(result.Result.Apps) != 1 {
		t.Fatal("invalid catalog response")
	}
	if a := result.Result.Apps[0]; a.Name != "Browser" || a.ID == "" || a.Launchable {
		t.Fatal("expected read-only catalog")
	}
}

func TestExchangeAppsRejectsUnexpectedFrames(t *testing.T) {
	for _, tc := range []struct {
		input string
		sent  int
	}{
		{query + "\n", 1},
		{`{"v":2,"id":1,"method":"hello"}` + "\n", 1},
		{`{"v":1,"id":1,"method":"hello","id":1}` + "\n", 1},
		{strings.Repeat("x", frameLimit+1) + "\n", 1},
		{greet + "\n" + list + "\n", 2},
		{greet + "\n" + `{"v":1,"id":3,"method":"status"}` + "\n", 2},
		{greet + "\n" + query + "\n" + `{"v":1,"id":3,"method":"apps.launch","app_id":"x"}` + "\n", 3},
		{appRequests + "CW_APPS_OK\r\n", 4},
		{appRequests + query + "\n", 4},
	} {
		port := &stubConsole{input: strings.NewReader(tc.input)}
		g := guest{list: func() (catalog, error) { return catalog{}, nil }}
		err := exchangeApps(port, g, time.Now().Add(time.Second))
		if err == nil || bytes.Count(port.out.Bytes(), []byte("\n")) != tc.sent {
			t.Errorf("unexpected reply count or success after %d frames", tc.sent)
		}
	}
}

func TestExchangeAppsMissingAck(t *testing.T) {
	port := &stubConsole{input: strings.NewReader(appRequests)}
	g := guest{list: func() (catalog, error) { return catalog{}, nil }}
	err := exchangeApps(port, g, time.Now().Add(100*time.Millisecond))
	if !errors.Is(err, os.ErrDeadlineExceeded) || bytes.Count(port.out.Bytes(), []byte("\n")) != 4 {
		t.Fatal("expected timeout waiting for acknowledgement")
	}
}
