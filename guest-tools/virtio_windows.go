package main

import (
	"os"
	"syscall"
)

func runVirtioSerial(mode string) error {
	// vioser publishes the QEMU port name in the global DOS device namespace.
	// Do not search local aliases, open a caller-provided path or elevate.
	const path = "\\\\.\\Global\\org.cocoaway.guest.v1"
	name, err := syscall.UTF16PtrFromString(path)
	if err != nil {
		return err
	}
	h, err := syscall.CreateFile(name, syscall.GENERIC_READ|syscall.GENERIC_WRITE,
		0, nil, syscall.OPEN_EXISTING, 0, 0)
	if err != nil {
		return err
	}
	port := os.NewFile(uintptr(h), path)
	defer port.Close()
	switch mode {
	case diagnosticsD3D12Flag:
		return runD3D12Diagnostics(port, probeGraphicsD3D12)
	case diagnosticsFlag:
		return runDiagnostics(port, probeGraphics)
	case serialFlag:
		return serveVirtioSerial(port, probeGraphics)
	default:
		return os.ErrInvalid
	}
}
