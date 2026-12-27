package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"runtime"
	"strings"
	"testing"
)

const (
	greet = `{"v":1,"id":1,"method":"hello"}`
	query = `{"v":1,"id":2,"method":"status"}`
	list  = `{"v":1,"id":3,"method":"apps.list"}`
)

func exchange(t *testing.T, g guest, input string) []string {
	t.Helper()
	var buf bytes.Buffer
	if err := serve(strings.NewReader(input), &buf, g); err != nil {
		t.Fatal(err)
	}
	if !strings.HasSuffix(buf.String(), "\n") {
		t.Fatal("no reply terminator")
	}
	lines := strings.Split(strings.TrimSuffix(buf.String(), "\n"), "\n")
	for _, line := range lines {
		if len(line) > frameLimit || !json.Valid([]byte(line)) {
			t.Fatal("bad response frame")
		}
	}
	return lines
}

func TestNegotiationAndRecovery(t *testing.T) {
	input := strings.Join([]string{
		query,
		`{"v":2,"id":9,"method":"hello"}`,
		"not json",
		greet + strings.Repeat(" ", frameLimit-len(greet)) + "\r",
		strings.Repeat("z", frameLimit+1),
		strings.Repeat("z", 4*frameLimit) + greet,
		greet,
		query,
		`{"v":1,"id":4,"method":"windows.list"}`,
		`{"v":1,"id":5,"method":"apps.launch","app_id":"anything"}`,
		list, query,
	}, "\n")
	lines := exchange(t, guest{list: func() (catalog, error) {
		return catalog{}, errors.New("private data /private/file")
	}}, input)
	want := []string{
		`{"v":1,"id":2,"error":"hello_required"}`,
		`{"v":1,"id":9,"error":"unsupported_version"}`,
		`{"v":1,"id":0,"error":"invalid_request"}`,
		"",
		`{"v":1,"id":0,"error":"frame_too_large"}`,
		`{"v":1,"id":0,"error":"frame_too_large"}`,
		`{"v":1,"id":1,"error":"already_negotiated"}`,
		`{"v":1,"id":2,"result":{"os":"` + runtime.GOOS + `","arch":"` + runtime.GOARCH + `"}}`,
		`{"v":1,"id":4,"error":"unsupported_method"}`,
		`{"v":1,"id":5,"error":"unsupported_method"}`,
		`{"v":1,"id":3,"error":"catalog_unavailable"}`,
		`{"v":1,"id":0,"error":"unterminated_frame"}`,
	}
	if len(lines) != len(want) {
		t.Fatalf("got %d replies", len(lines))
	}
	for i, w := range want {
		if i == 3 {
			if !strings.HasPrefix(lines[i], `{"v":1,"id":1,"result":{"protocol":"cocoa-way.guest","session":"`) ||
				!strings.HasSuffix(lines[i], `","capabilities":["status","apps.list"]}}`) {
				t.Fatal(lines[i])
			}
		} else if lines[i] != w {
			t.Errorf("reply %d: %s", i, lines[i])
		}
	}
}

func TestRejectBadRequests(t *testing.T) {
	for _, line := range []string{
		"", "[]", "null", greet + greet, `{"id":0,"v":1,"method":"hello"}`,
		`{"id":4294967296,"v":1,"method":"hello"}`, `{"id":1,"v":1,"method":{}}`,
		`{"id":1,"v":1,"Method":"hello"}`, `{"id":1,"v":1,"method":"hello","id":2}`,
		`{"id":1,"v":1,"method":"apps.launch","app_id":"x","args":[]}`,
		`{"id":1,"v":1,"method":"apps.launch","app_id":"x","app_id":"y"}`,
		`{"id":1,"v":1,"method":"hello","path":"/tmp"}`, `{"id":1,"v":1,"method":"` + "\xff" + `"}`,
	} {
		if _, ok := parse([]byte(line)); ok {
			t.Errorf("accepted %q", line)
		}
	}
}

func TestLaunchScope(t *testing.T) {
	calls, reads := 0, 0
	g := guest{
		list: func() (catalog, error) {
			reads++
			return catalog{Apps: []app{{Name: "Calculator", Launchable: true}, {Name: "Other"}}}, nil
		},
		launch: func() error { calls++; return nil },
	}
	launch := func(s *session, id string) response {
		return s.handle([]byte(`{"v":1,"id":4,"method":"apps.launch","app_id":"` + id + `"}`))
	}
	s := session{guest: g}
	h := s.handle([]byte(greet)).Result.(hello)
	if strings.Join(h.Capabilities, ",") != "status,apps.list,apps.launch" || launch(&s, "x").Error != "not_launchable" {
		t.Fatal("unexpected opt-in behavior")
	}
	a := s.handle([]byte(list)).Result.(*catalog).Apps
	id := a[0].ID
	if id == "" || a[1].ID == id || s.handle([]byte(list)).Result.(*catalog).Apps[0].ID != id || reads != 1 {
		t.Fatal("bad snapshot")
	}
	for _, bad := range []string{"../../bin/sh", "Calculator", a[1].ID} {
		if launch(&s, bad).Error != "not_launchable" {
			t.Fatal("accepted non-launchable ID")
		}
	}
	if calls != 0 || launch(&s, id).Error != "" || launch(&s, id).Error != "not_launchable" || calls != 1 || a[0].Launchable {
		t.Fatal("launch not one-shot")
	}
	s = session{guest: g}
	if fresh := s.handle([]byte(greet)).Result.(hello); h.Session == "" || fresh.Session == h.Session {
		t.Fatal("session reused")
	}
	newID := s.handle([]byte(list)).Result.(*catalog).Apps[0].ID
	if newID == id || launch(&s, id).Error != "not_launchable" || calls != 1 {
		t.Fatal("cross-session reuse")
	}
	s.launch = func() error { return errors.New("private error") }
	if launch(&s, newID).Error != "launch_failed" || launch(&s, newID).Error != "not_launchable" {
		t.Fatal("failed launch reusable")
	}
}
