package main

import (
	"fmt"
	"os"
	"runtime"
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

func virtioOption(platform, arch string, args []string) bool {
	return platform == "windows" && arch == "arm64" && len(args) == 1 && args[0] == "--virtio-serial"
}

func main() {
	args := os.Args[1:]
	if virtioOption(runtime.GOOS, runtime.GOARCH, args) {
		if err := runVirtioSerial(); err != nil {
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
