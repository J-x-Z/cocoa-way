//go:build !linux && !windows

package main

import "os"

const nonblock = 0

func isLink(info os.FileInfo) bool { return info.Mode()&os.ModeSymlink != 0 }

// No native discovery or launch on development hosts.
func localGuest(bool) guest { return guest{} }
