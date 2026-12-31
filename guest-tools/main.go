package main

import (
	"fmt"
	"os"
	"runtime"
	"time"
)

func launchOption(platform string, args []string) (optIn, valid bool) {
	if len(args) == 0 {
		return false, true
	}
	if len(args) == 1 && (platform == "linux" && args[0] == "--allow-calculator" ||
		platform == "windows" && args[0] == "--allow-charmap") {
		return true, true
	}
	return false, false
}

func publishOption(platform string, args []string) bool {
	return platform == "linux" && len(args) == 1 && args[0] == "--publish-apps"
}

const (
	serialFlag           = "--virtio-serial"
	diagnosticsFlag      = "--virtio-diagnostics"
	diagnosticsD3D12Flag = "--virtio-diagnostics-d3d12"
	localGraphicsFlag    = "--graphics-local"
)

func localGraphicsOption(platform, arch string, args []string) bool {
	return platform == "windows" && (arch == "arm64" || arch == "amd64") &&
		len(args) == 1 && args[0] == localGraphicsFlag
}

func virtioOption(platform, arch string, args []string) bool {
	return platform == "windows" && arch == "arm64" && len(args) == 1 &&
		(args[0] == serialFlag || args[0] == diagnosticsFlag || args[0] == diagnosticsD3D12Flag)
}

func main() {
	args := os.Args[1:]
	if localGraphicsOption(runtime.GOOS, runtime.GOARCH, args) {
		timer := time.AfterFunc(30*time.Second, func() {
			fmt.Fprintln(os.Stderr, "Local graphics check timed out after 30 seconds.")
			os.Exit(3)
		})
		defer timer.Stop()
		if _, err := fmt.Fprint(os.Stdout, localGraphicsReport(probeGraphicsD3D12)); err != nil {
			os.Exit(1)
		}
		return
	}
	if virtioOption(runtime.GOOS, runtime.GOARCH, args) {
		if args[0] != serialFlag {
			// The Windows driver can block inside a synchronous read. This
			// opt-in probe is its own process, not a long-lived service.
			timer := time.AfterFunc(30*time.Second, func() { os.Exit(3) })
			defer timer.Stop()
		}
		if err := runVirtioSerial(args[0]); err != nil {
			if os.IsPermission(err) {
				fmt.Fprintln(os.Stderr, "Windows guest port unavailable: access denied")
			} else {
				fmt.Fprintln(os.Stderr, "Windows guest port unavailable: check opt-in, signed ARM64 vioser driver and host connection")
			}
			os.Exit(1)
		}
		return
	}
	if publishOption(runtime.GOOS, args) {
		if err := publishApps(); err != nil {
			fmt.Fprintln(os.Stderr, "guest app publication failed")
			os.Exit(1)
		}
		return
	}
	optIn, valid := launchOption(runtime.GOOS, args)
	if !valid {
		fmt.Fprintln(os.Stderr, "invalid guest-tools option")
		os.Exit(2)
	}
	if err := serve(os.Stdin, os.Stdout, localGuest(optIn)); err != nil {
		os.Exit(1)
	}
}
