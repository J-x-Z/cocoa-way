// Offline pre-install evidence for the two v0.6 packages in inspect_driver.py.
package main

import (
	"crypto/sha256"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"runtime"
	"strings"
)

type pin struct {
	name string
	size int64
	hash string
}

// Raw file hashes (not Windows catalog tags). Catalog first, then every member.
var gpu = []pin{
	{"viogpu3d.cat", 16720, "f939b90f49d7cd25b9170aff31289829c9bb61df11565a89058a7bbb644ecbc9"},
	{"viogpu3d.inf", 4539, "b5b05426e733c81f3991c195be01423f72ad80fac97cdde9b5d2e6198c8602c2"},
	{"viogpu3d.sys", 230040, "24824d4df669987313f06c382e39db2866f408c213b6cbca916a2e01f342d31b"},
	{"vgpusrv.exe", 206488, "e2134c7e9c23718f8cf7d6182591605e36e7a12c5227a90c22da250d6a6054ab"},
	{"viogpuap.exe", 205976, "186208eb304786eaccc3abb605e5765c455b65f25764c848616f3536019b7b00"},
	{"virtio_icd.json", 215, "4f3e176091710d854581222e72f9e7d25f52eb660e3da1e8475580131c243ed2"},
	{"neptune_umd.dll", 35992, "22b235b484210ee881012b107a28abb406a44f1d38424dec7fb096bd35c5c3be"},
	{"neptune_umd_arm64.dll", 1345176, "358020d083db0a99c23bcd55bbd134cf310c9bffb832ed1cd61f86eb2510012b"},
	{"neptune_umd_ec.dll", 1385632, "be1c181488e5a90188361318261f373a17d3f53131bcf8e0e8aabc64af3dea14"},
	{"neptune_umd_x86.dll", 1202840, "94230571c1f8c713797bb4c216f6f06767f9a466f3810161563d03ec3af8655d"},
	{"vulkan_virtio.dll", 245920, "48d77f79a99a7ce23213cdc0c219b202ed3f8323b1250cc9dcdf3217a42f8167"},
	{"vulkan_virtio_arm64.dll", 1727128, "daaed348725189f8a411abe2b7034b98b462319cb37630b29716254b73519b32"},
	{"vulkan_virtio_ec.dll", 1534104, "b3e6d7a914fc2f9824f05adf52da9d11b9163c2662be956fb2043141b1a698c9"},
}

var dod = []pin{
	{"viogpudo.cat", 13061, "0aef10590b527e340a272f44628bde83e30e27d7cf75e144e5c781bebce974f9"},
	{"viogpudo.inf", 3573, "72339807983778ae672a5c2ae41d821845cb81f09b9fcf8a7b36f351d0c5ac38"},
	{"viogpudo.sys", 139416, "dd9a800cea13ea77f158cf46cca18674bebde594f880ec639a6de17c45b28266"},
	{"vgpusrv.exe", 206488, "0e7e0580132778375a7448e82c5c5bb7409f04486fa4e0725bdd6de26dd64673"},
	{"viogpuap.exe", 205976, "2ba65c2a4c5542a9453ed3ecb9a3cd94b517eedbcfad0dc52d07312e5b7fa332"},
}

type checks struct {
	Authenticode string `json:"authenticode"`
	Driver       string `json:"driver"`
}

type report struct {
	Schema     string            `json:"schema"`
	Process    string            `json:"process_arch"`
	Status     string            `json:"status"`
	Release    string            `json:"release,omitempty"`
	Catalog    string            `json:"catalog,omitempty"`
	Trust      string            `json:"windows_trust"`
	Membership string            `json:"catalog_membership"`
	Driver     string            `json:"driver_action_verify"`
	Kernel     string            `json:"kernel_policy"`
	WDDM       string            `json:"wddm"`
	Hardware   string            `json:"hardware_3d"`
	Rights     string            `json:"redistribution"`
	Checks     map[string]checks `json:"checks,omitempty"`
	Reason     string            `json:"reason,omitempty"`
	File       string            `json:"file,omitempty"`
}

func unknown(reason string) report {
	return report{
		Schema: "triton.driver.verify.v1", Process: runtime.GOARCH, Status: "unknown",
		Trust: "not_checked", Membership: "not_checked", Driver: "not_checked",
		Kernel: "not_checked", WDDM: "not_tested", Hardware: "not_tested",
		Rights: "not_cleared", Reason: reason,
	}
}

func (r report) exitCode() int {
	if r.Reason == "" && r.Trust == "verified" && r.Membership == "verified" && r.Driver == "verified" {
		switch r.Status {
		case "3d_candidate":
			return 0
		case "display_only":
			return 1
		}
	}
	return 2
}

type verifier func(catalog, subject *os.File) (authenticode, driver uint32, failure string)

// Accept only a normalized drive-letter path, never UNC, a device or a stream.
func drivePath(path string) bool {
	if len(path) < 4 || path[1:3] != ":\\" || strings.ContainsAny(path[3:], ":/\x00") {
		return false
	}
	return 'A' <= path[0] && path[0] <= 'Z' || 'a' <= path[0] && path[0] <= 'z'
}

func inspect(dir string, open func(string) (*os.File, error), verify verifier) report {
	info, err := os.Lstat(dir)
	if err != nil || !info.IsDir() {
		return unknown("not_directory")
	}
	d, err := os.Open(dir)
	if err != nil {
		return unknown("unreadable")
	}
	defer d.Close()
	entries, err := d.ReadDir(len(gpu) + 1)
	if err != nil && err != io.EOF {
		return unknown("unreadable")
	}
	pins, status := gpu, "3d_candidate"
	if len(entries) == len(dod) {
		pins, status = dod, "display_only"
	}
	if len(entries) != len(pins) {
		return unknown("unexpected_files")
	}
	names := make(map[string]bool)
	for _, e := range entries {
		if !e.Type().IsRegular() {
			return unknown("not_regular_file")
		}
		names[e.Name()] = true
	}

	files := make([]*os.File, len(pins))
	for i, p := range pins {
		if !names[p.name] {
			return unknown("unexpected_files")
		}
		f, err := open(filepath.Join(dir, p.name))
		if err != nil {
			return unknown("unreadable")
		}
		defer f.Close()
		info, err := f.Stat()
		if err != nil || !info.Mode().IsRegular() || info.Size() != p.size {
			return unknown("invalid_file")
		}
		h := sha256.New()
		n, err := io.Copy(h, io.LimitReader(f, p.size+1))
		if err != nil || n != p.size || fmt.Sprintf("%x", h.Sum(nil)) != p.hash {
			return unknown("digest_mismatch")
		}
		if _, err := f.Seek(0, io.SeekStart); err != nil {
			return unknown("unreadable")
		}
		files[i] = f
	}

	// No unpinned file reaches a trust provider. Keep the byte classification
	// even when this guest cannot establish trust.
	r := unknown("")
	r.Status, r.Release, r.Catalog = status, "v0.6", pins[0].name
	r.Checks = make(map[string]checks)
	for i, f := range files {
		auth, driver, failure := verify(files[0], f)
		if failure != "" {
			r.Reason, r.File = failure, pins[i].name
			return r
		}
		r.Checks[pins[i].name] = checks{fmt.Sprintf("0x%08X", auth), fmt.Sprintf("0x%08X", driver)}
		if i == 0 {
			r.Trust = verdict(auth)
		} else if auth != 0 {
			r.Membership = "failed"
		}
		if driver != 0 {
			r.Driver = "failed"
		}
	}
	if r.Membership != "failed" {
		r.Membership = "verified"
	}
	if r.Driver != "failed" {
		r.Driver = "verified"
	}
	return r
}

func verdict(code uint32) string {
	if code == 0 {
		return "verified"
	}
	return "failed"
}
