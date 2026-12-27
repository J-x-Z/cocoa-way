package main

import (
	"fmt"
	"strings"
	"testing"
)

func TestLaunchOptions(t *testing.T) {
	for _, tc := range []struct {
		os           string
		args         []string
		optIn, valid bool
	}{
		{"linux", nil, false, true},
		{"windows", nil, false, true},
		{"darwin", nil, false, true},
		{"linux", []string{"--allow-calculator"}, true, true},
		{"windows", []string{"--allow-charmap"}, true, true},
		{"linux", []string{"--allow-charmap"}, false, false},
		{"windows", []string{"--allow-calculator"}, false, false},
		{"darwin", []string{"--allow-charmap"}, false, false},
		{"windows", []string{"--allow-charmap=other.exe"}, false, false},
		{"windows", []string{"--allow-charmap", "file.txt"}, false, false},
	} {
		if optIn, valid := launchOption(tc.os, tc.args); optIn != tc.optIn || valid != tc.valid {
			t.Errorf("%s %q: got optIn=%v valid=%v", tc.os, tc.args, optIn, valid)
		}
	}
}

func TestWindowsReadOnly(t *testing.T) {
	base := t.TempDir()
	fixture(t, base, programsDir+"/"+characterMapName+".lnk", "private shortcut")
	for _, optIn := range []bool{false, true} {
		probed := false
		g := windowsGuest(base, optIn, func() bool { probed = true; return false }, func() error {
			t.Fatal("unexpected start")
			return nil
		})
		lines := exchange(t, g, greet+"\n"+list+"\n"+`{"v":1,"id":4,"method":"apps.launch","app_id":"x"}`+"\n")
		if probed != optIn || len(lines) != 3 ||
			!strings.HasSuffix(lines[0], `"capabilities":["status","apps.list"]}}`) ||
			!strings.HasSuffix(lines[1], `"name":"Character Map (Windows test)","launchable":false}],"truncated":false}}`) ||
			lines[2] != `{"v":1,"id":4,"error":"unsupported_method"}` {
			t.Fatalf("optIn=%v probed=%v %v", optIn, probed, lines)
		}
	}
}

func TestWindowsPinnedAction(t *testing.T) {
	base := t.TempDir()
	fixture(t, base, programsDir+"/"+characterMapName+".lnk", "private shortcut")
	fixture(t, base, programsDir+"/Tools/charmap.LNK", "another shortcut")
	available, calls := true, 0
	g := windowsGuest(base, true, func() bool { return available }, func() error { calls++; return nil })
	s := session{guest: g}
	launch := func(id string) response {
		return s.handle([]byte(fmt.Sprintf(`{"v":1,"id":4,"method":"apps.launch","app_id":%q}`, id)))
	}
	h := s.handle([]byte(greet)).Result.(hello)
	if strings.Join(h.Capabilities, ",") != "status,apps.list,apps.launch" || launch(h.Session).Error != "not_launchable" {
		t.Fatal("unexpected negotiation")
	}
	apps := s.handle([]byte(list)).Result.(*catalog).Apps
	if len(apps) != 3 || apps[0].Name != characterMapName || !apps[0].Launchable ||
		apps[1].Name != characterMapName || apps[1].Launchable || apps[2].Launchable {
		t.Fatal(apps)
	}
	id := apps[0].ID
	for _, bad := range []string{h.Session, apps[1].ID, apps[2].ID, characterMapName, `C:\Windows\System32\charmap.exe`} {
		if launch(bad).Error != "not_launchable" {
			t.Fatal("accepted", bad)
		}
	}
	if calls != 0 || launch(id).Error != "" || calls != 1 || launch(id).Error != "not_launchable" ||
		s.handle([]byte(list)).Result.(*catalog).Apps[0].Launchable {
		t.Fatal("expected exactly one attempt")
	}

	s = session{guest: g}
	s.handle([]byte(greet))
	fresh := s.handle([]byte(list)).Result.(*catalog).Apps[0].ID
	if id == fresh || launch(id).Error != "not_launchable" {
		t.Fatal("stale ID accepted")
	}
	available = false
	if launch(fresh).Error != "launch_failed" {
		t.Fatal("missing capability recheck")
	}
	available = true
	if launch(fresh).Error != "not_launchable" || calls != 1 {
		t.Fatal("failed recheck must consume ID without starting")
	}
}

func TestWindowsActionMenuBounds(t *testing.T) {
	base := t.TempDir()
	g := windowsGuest(base, true, func() bool { return true }, nil)
	for _, want := range []int{1, maxApps} {
		if want == maxApps {
			for i := range maxApps {
				fixture(t, base, fmt.Sprintf("%s/%d.lnk", programsDir, i), "")
			}
		}
		c, err := g.list()
		if err != nil || !c.Truncated || len(c.Apps) != want || !c.Apps[0].Launchable {
			t.Fatalf("want %d with pinned entry: %+v %v", want, c, err)
		}
	}
}
