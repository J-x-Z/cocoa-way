package main

import (
	"archive/zip"
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"testing"
)

func write(t *testing.T, name string, data []byte) {
	t.Helper()
	if err := os.WriteFile(name, data, 0600); err != nil {
		t.Fatal(err)
	}
}

func TestDrivePath(t *testing.T) {
	for _, bad := range []string{"", ".", "C:", `C:\`, `C:pkg`, `\\`, `\\server\share`, `\\?\C:\pkg`, `\\.\pipe\data`, `C:\pkg:stream`, "C:\\pkg\x00"} {
		if drivePath(bad) {
			t.Errorf("accepted %q", bad)
		}
	}
	if !drivePath(`c:\a folder\drivers\viogpu3d`) {
		t.Error("rejected absolute drive path")
	}
}

// Test-only bytes allow all failure paths to run without release artifacts.
func fixture(t *testing.T) string {
	t.Helper()
	original := gpu
	t.Cleanup(func() { gpu = original })
	gpu = append([]pin(nil), gpu...)
	dir := t.TempDir()
	for i, p := range gpu {
		data := []byte(p.name)
		gpu[i].size = int64(len(data))
		gpu[i].hash = fmt.Sprintf("%x", sha256.Sum256(data))
		write(t, filepath.Join(dir, p.name), data)
	}
	return dir
}

func TestRejectBeforeTrust(t *testing.T) {
	for _, name := range []string{"absent", "not-dir", "missing", "extra", "renamed", "directory", "symlink", "truncated", "changed", "changed-cat", "unreadable"} {
		t.Run(name, func(t *testing.T) {
			dir := fixture(t)
			last := gpu[len(gpu)-1].name
			path := filepath.Join(dir, last)
			open := os.Open
			var err error
			switch name {
			case "absent":
				dir = filepath.Join(dir, "missing")
			case "not-dir":
				dir = path
			case "missing":
				err = os.Remove(path)
			case "extra":
				write(t, filepath.Join(dir, "extra"), nil)
			case "renamed":
				err = os.Rename(path, filepath.Join(dir, "other.dll"))
			case "directory", "symlink":
				if err := os.Remove(path); err != nil {
					t.Fatal(err)
				}
				if name == "directory" {
					err = os.Mkdir(path, 0700)
				} else {
					source := filepath.Join(t.TempDir(), last)
					write(t, source, []byte(last))
					if err := os.Symlink(source, path); err != nil {
						t.Skip(err)
					}
				}
			case "truncated":
				write(t, path, nil)
			case "changed":
				write(t, path, []byte("!"+last[1:]))
			case "changed-cat":
				write(t, filepath.Join(dir, gpu[0].name), []byte("!"+gpu[0].name[1:]))
			case "unreadable":
				open = func(string) (*os.File, error) { return nil, os.ErrPermission }
			}
			if err != nil {
				t.Fatal(err)
			}
			r := inspect(dir, open, func(*os.File, *os.File) (uint32, uint32, string) {
				t.Fatal("trust called on malformed input")
				return 0, 0, ""
			})
			if r.Status != "unknown" || r.exitCode() != 2 || r.Trust != "not_checked" || r.Reason == "" {
				t.Fatal(r)
			}
		})
	}
}

func TestPolicyResults(t *testing.T) {
	dir := fixture(t)
	for _, tc := range []struct {
		name, failAt              string
		auth, driver              uint32
		failure                   string
		trust, membership, policy string
		exit                      int
	}{
		{"all", "", 0, 0, "", "verified", "verified", "verified", 0},
		{"missing API", gpu[0].name, 0, 0, "wintrust_unavailable", "not_checked", "not_checked", "not_checked", 2},
		{"catalog", gpu[0].name, 0x800b0109, 0, "", "failed", "verified", "verified", 2},
		{"member", gpu[1].name, 0x80096010, 0, "", "verified", "failed", "verified", 2},
		{"driver warning", gpu[2].name, 0, 1, "", "verified", "verified", "failed", 2},
		{"hash error", gpu[len(gpu)-1].name, 0, 0, "catalog_hash_failed", "verified", "not_checked", "not_checked", 2},
	} {
		t.Run(tc.name, func(t *testing.T) {
			r := inspect(dir, os.Open, func(cat, f *os.File) (uint32, uint32, string) {
				if cat.Name() != filepath.Join(dir, gpu[0].name) {
					t.Fatal("wrong catalog")
				}
				if filepath.Base(f.Name()) == tc.failAt {
					return tc.auth, tc.driver, tc.failure
				}
				return 0, 0, ""
			})
			if r.Status != "3d_candidate" || r.Trust != tc.trust || r.Membership != tc.membership ||
				r.Driver != tc.policy || r.Reason != tc.failure || r.exitCode() != tc.exit {
				t.Fatal(r)
			}
			if r.Kernel != "not_checked" || r.WDDM != "not_tested" || r.Hardware != "not_tested" || r.Rights != "not_cleared" {
				t.Fatal(r)
			}
			if tc.failure == "" && len(r.Checks) != len(gpu) {
				t.Fatal("incomplete trust checks")
			}
			if tc.auth != 0 && r.Checks[tc.failAt].Authenticode != fmt.Sprintf("0x%08X", tc.auth) {
				t.Fatal("lost WinVerifyTrust code")
			}
			data, err := json.Marshal(r)
			if err != nil || len(data) >= 2048 || bytes.Contains(data, []byte("TestPolicyResults")) {
				t.Fatal("invalid or disclosing report", err, string(data))
			}
		})
	}
}

func TestPinnedAssets(t *testing.T) {
	var gpuHelper []byte
	for _, tc := range []struct {
		name, hash, stem, status string
		count, exit              int
	}{
		{"viogpu3d-arm64x-signed.zip", "723131a1d0a8b7f01037b7efe3b6ac7b90f034734460885fba0edd7d8c75425f", "viogpu3d", "3d_candidate", 13, 0},
		{"viogpudo-arm64-signed.zip", "1b7fe46d26810eefee6ae95117d5971e9e442975839e044874a44db913fea08d", "viogpudo", "display_only", 5, 1},
	} {
		t.Run(tc.stem, func(t *testing.T) {
			path := filepath.Join("..", "..", "..", "..", "target", "triton-driver", tc.name)
			data, err := os.ReadFile(path)
			if os.IsNotExist(err) {
				t.Skip("no local v0.6 ZIP")
			}
			if err != nil || fmt.Sprintf("%x", sha256.Sum256(data)) != tc.hash {
				t.Fatal("unreadable or changed ZIP", err)
			}
			archive, err := zip.NewReader(bytes.NewReader(data), int64(len(data)))
			if err != nil {
				t.Fatal(err)
			}
			dir := t.TempDir()
			for _, f := range archive.File {
				in, err := f.Open()
				if err != nil {
					t.Fatal(err)
				}
				content, err := io.ReadAll(in)
				in.Close()
				if err != nil {
					t.Fatal(err)
				}
				write(t, filepath.Join(dir, filepath.Base(f.Name)), content)
				if tc.stem == "viogpu3d" && filepath.Base(f.Name) == "vgpusrv.exe" {
					gpuHelper = content
				}
			}
			mock := func(cat, f *os.File) (uint32, uint32, string) {
				if cat.Name() != filepath.Join(dir, tc.stem+".cat") {
					t.Fatal("wrong catalog")
				}
				return 0, 0, ""
			}
			r := inspect(dir, os.Open, mock)
			if r.Status != tc.status || r.exitCode() != tc.exit || len(r.Checks) != tc.count {
				t.Fatal(r)
			}
			// The two packages use different bytes for identically named helpers.
			if tc.stem == "viogpudo" && gpuHelper != nil {
				write(t, filepath.Join(dir, "vgpusrv.exe"), gpuHelper)
				if mixed := inspect(dir, os.Open, mock); mixed.Reason != "digest_mismatch" {
					t.Fatal("accepted mixed package", mixed)
				}
			}
		})
	}
}
