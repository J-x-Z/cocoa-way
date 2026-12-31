package main

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func fixture(t *testing.T, root, path, data string) {
	t.Helper()
	full := filepath.Join(root, path)
	if err := os.MkdirAll(filepath.Dir(full), 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(full, []byte(data), 0600); err != nil {
		t.Fatal(err)
	}
}

func TestLinuxCatalog(t *testing.T) {
	base := t.TempDir()
	const entry = "[Desktop Entry]\nType=Application\nName="
	for file, data := range map[string]string{
		calculatorFile:   entry + "Calculator\nExec=/private/secret --password=secret\nName[fr]=secret\n[Desktop Action Test]\nName=secret",
		"other.desktop":  entry + "Other\nNoDisplay=false\nExec=/bin/sh",
		"hidden.desktop": entry + "Hidden\nHidden=true",
		"quiet.desktop":  entry + "Quiet\nNoDisplay = true",
		"link.desktop":   "[Desktop Entry]\nType=Link\nName=Website",
		"action.desktop": "[Desktop Action Settings]\nType=Application\nName=Settings",
		"large.desktop":  entry + "Large\n" + strings.Repeat("#", maxDesktop),
		"path.desktop":   entry + "/private/secret",
		"args.desktop":   entry + "Secret --token",
		"bidi.desktop":   entry + "Secret\u202e",
		"not.txt":        entry + "Ignored",
	} {
		fixture(t, base, desktopDir+"/"+file, data)
	}
	if runtime.GOOS != "windows" {
		if err := os.Symlink("other.desktop", filepath.Join(base, desktopDir, "symlink.desktop")); err != nil {
			t.Fatal(err)
		}
	}
	c, err := enumerate(base, desktopDir, true)
	if err != nil || c.Truncated || len(c.Apps) != 2 || c.Apps[0] != (app{Name: "Calculator", Launchable: true}) || c.Apps[1] != (app{Name: "Other"}) {
		t.Fatalf("%+v %v", c, err)
	}
	lines := exchange(t, guest{list: func() (catalog, error) { return enumerate(base, desktopDir, false) }}, greet+"\n"+list+"\n"+list+"\n")
	if len(lines) != 3 || lines[1] != lines[2] || !strings.Contains(lines[1], `"name":"Calculator","launchable":false`) || strings.Contains(lines[1], "secret") || strings.Contains(lines[1], "/") {
		t.Fatal(lines)
	}
}

func TestWindowsCatalog(t *testing.T) {
	base := t.TempDir()
	for _, file := range []string{"Tools/Editor.LNK", "Startup/Secret.lnk", "Hidden.url", "Thing.exe", "Notes.lnk", "Args --token.lnk", "A/B/C/D/Deep.lnk"} {
		fixture(t, base, programsDir+"/"+file, "private shortcut contents")
	}
	if runtime.GOOS != "windows" {
		if err := os.Symlink("Tools", filepath.Join(base, programsDir, "Alias")); err != nil {
			t.Fatal(err)
		}
	}
	c, err := enumerate(base, programsDir, false)
	if err != nil || !c.Truncated || len(c.Apps) != 2 || c.Apps[0] != (app{Name: "Editor"}) || c.Apps[1] != (app{Name: "Notes"}) {
		t.Fatalf("%+v %v", c, err)
	}
}

func TestCatalogBounds(t *testing.T) {
	base := t.TempDir()
	for i := 0; i <= maxApps; i++ {
		fixture(t, base, fmt.Sprintf("%s/%d.lnk", programsDir, i), "")
	}
	c, err := enumerate(base, programsDir, false)
	if err != nil || !c.Truncated || len(c.Apps) != maxApps {
		t.Fatalf("%+v %v", c, err)
	}
}
