//go:build !windows

package main

// The local graphics option is rejected before probing on non-Windows hosts.
func probeGraphicsD3D12() graphicsStatus {
	return graphicsStatus{Execution: "unknown", Enumeration: "unavailable"}
}
