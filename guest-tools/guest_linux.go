package main

import (
	"io"
	"os"
	"syscall"
)

const (
	nonblock   = syscall.O_NONBLOCK
	calculator = "/usr/bin/gnome-calculator"
)

func isLink(info os.FileInfo) bool { return info.Mode()&os.ModeSymlink != 0 }

func localGuest(optIn bool) guest {
	allowed := optIn && canLaunch()
	g := guest{list: func() (catalog, error) {
		return enumerate("/", desktopDir, allowed)
	}}
	if allowed {
		g.launch = launchCalculator
	}
	return g
}

// The sole executable is a system-owned native binary, never a desktop
// entry's Exec value. Recheck the protected path immediately before use.
func canLaunch() bool {
	if os.Geteuid() == 0 || os.Getuid() != os.Geteuid() || os.Getgid() != os.Getegid() ||
		(os.Getenv("DISPLAY") == "" && os.Getenv("WAYLAND_DISPLAY") == "") {
		return false
	}
	for _, path := range []string{"/", "/usr", "/usr/bin", calculator} {
		info, err := os.Lstat(path)
		if err != nil || info.Sys().(*syscall.Stat_t).Uid != 0 || info.Mode().Perm()&0022 != 0 {
			return false
		}
		if path == calculator {
			if !info.Mode().IsRegular() || info.Mode()&(os.ModeSetuid|os.ModeSetgid) != 0 || info.Mode().Perm()&0001 == 0 {
				return false
			}
		} else if !info.IsDir() {
			return false
		}
	}
	f, err := os.Open(calculator)
	if err != nil {
		return false
	}
	defer f.Close()
	var magic [4]byte
	_, err = io.ReadFull(f, magic[:])
	return err == nil && string(magic[:]) == "\x7fELF"
}

func launchCalculator() error {
	if !canLaunch() {
		return os.ErrPermission
	}
	null, err := os.OpenFile(os.DevNull, os.O_RDWR, 0)
	if err != nil {
		return err
	}
	defer null.Close()
	// No arguments, PATH lookup, shell, or protocol pipes in the child.
	env := []string{"PATH=/usr/bin:/bin"}
	for _, key := range []string{"HOME", "LANG", "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"} {
		if value, ok := os.LookupEnv(key); ok {
			env = append(env, key+"="+value)
		}
	}
	p, err := os.StartProcess(calculator, []string{calculator}, &os.ProcAttr{
		Dir: "/", Env: env, Files: []*os.File{null, null, null},
	})
	if err == nil {
		go p.Wait()
	}
	return err
}
