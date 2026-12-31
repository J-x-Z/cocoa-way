package main

import (
	"fmt"
	"runtime"
	"syscall"
	"unsafe"
)

// Load fixed OS exports even on WinPE (where System32 need not be on C:).
// A missing DLL or entry point is diagnostic data, not a startup failure.
func graphicsProc(dll, export string) *syscall.Proc {
	const searchSystem32 = 0x800
	load := kernel32.NewProc("LoadLibraryExW")
	if load.Find() != nil {
		return nil
	}
	name, _ := syscall.UTF16PtrFromString(dll)
	h, _, _ := load.Call(uintptr(unsafe.Pointer(name)), 0, searchSystem32)
	if h == 0 {
		return nil
	}
	lib := &syscall.DLL{Name: dll, Handle: syscall.Handle(h)}
	proc, err := lib.FindProc(export)
	if err != nil {
		lib.Release()
		return nil
	}
	return proc
}

func graphicsExecution() string {
	isWow64 := kernel32.NewProc("IsWow64Process2")
	if isWow64.Find() != nil {
		return "unknown"
	}
	var process, native uint16
	ok, _, _ := isWow64.Call(^uintptr(0), uintptr(unsafe.Pointer(&process)), uintptr(unsafe.Pointer(&native)))
	if ok == 0 || native == 0 {
		return "unknown"
	}
	if process == 0 && (runtime.GOARCH == "arm64" && native == 0xaa64 || runtime.GOARCH == "amd64" && native == 0x8664) {
		return "native"
	}
	return "emulated"
}

// DXGI COM slots include IUnknown and all inherited methods. Only integer
// and pointer arguments are used, on Windows ARM64 and x64.
type dxObject struct{ vtable *uintptr }

func (o *dxObject) method(slot uintptr) uintptr {
	return *(*uintptr)(unsafe.Add(unsafe.Pointer(o.vtable), slot*unsafe.Sizeof(uintptr(0))))
}

func (o *dxObject) release() {
	syscall.SyscallN(o.method(2), uintptr(unsafe.Pointer(o)))
}

func probeGraphics() graphicsStatus {
	return probeWindowsGraphics(false)
}

func probeGraphicsD3D12() graphicsStatus {
	return probeWindowsGraphics(true)
}

func probeWindowsGraphics(withD3D12 bool) graphicsStatus {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	r := graphicsStatus{Execution: graphicsExecution(), Enumeration: "unavailable", Adapters: []graphicsAdapter{}}
	if compiler := graphicsProc("d3dcompiler_47.dll", "D3DCompile"); compiler != nil {
		r.Compiler47 = true
		compiler.Dll.Release()
	}
	create := graphicsProc("d3d11.dll", "D3D11CreateDevice")
	if create != nil {
		r.D3D11 = true
		defer create.Dll.Release()
	}
	var create12 *syscall.Proc
	if withD3D12 {
		create12 = graphicsProc("d3d12.dll", "D3D12CreateDevice")
		available := create12 != nil
		r.D3D12 = &available
		if available {
			defer create12.Dll.Release()
		}
	}
	factoryProc := graphicsProc("dxgi.dll", "CreateDXGIFactory1")
	if factoryProc == nil {
		return r
	}
	defer factoryProc.Dll.Release()
	r.DXGI = true
	iidFactory1 := syscall.GUID{Data1: 0x770aae78, Data2: 0xf26f, Data3: 0x4dba, Data4: [8]byte{0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87}}
	var factory *dxObject
	hr, _, _ := factoryProc.Call(uintptr(unsafe.Pointer(&iidFactory1)), uintptr(unsafe.Pointer(&factory)))
	if uint32(hr) != 0 || factory == nil {
		r.Enumeration = "factory_failed"
		if uint32(hr) != 0 {
			r.HRESULT = fmt.Sprintf("0x%08x", uint32(hr))
		}
		return r
	}
	defer factory.release()
	r.enumerate(func(index uint32) (graphicsAdapter, uint32) {
		var adapter *dxObject
		// IDXGIFactory1::EnumAdapters1
		hr, _, _ := syscall.SyscallN(factory.method(12), uintptr(unsafe.Pointer(factory)), uintptr(index), uintptr(unsafe.Pointer(&adapter)))
		if uint32(hr) != 0 || adapter == nil {
			return graphicsAdapter{}, uint32(hr)
		}
		defer adapter.release()
		native := r.Execution == "native"
		a := adapter.inspect(create, native)
		if withD3D12 {
			a.checkD3D12(native, create12 != nil, func() (uint32, bool) {
				// IID_ID3D12Device, explicit adapter and a real output, not a support-only query.
				iid := syscall.GUID{Data1: 0x189819f1, Data2: 0x1db6, Data3: 0x4b57, Data4: [8]byte{0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7}}
				var device *dxObject
				hr, _, _ := create12.Call(uintptr(unsafe.Pointer(adapter)), level11_0,
					uintptr(unsafe.Pointer(&iid)), uintptr(unsafe.Pointer(&device)))
				if int32(hr) >= 0 && device != nil {
					device.release()
				}
				return uint32(hr), device != nil
			})
		}
		return a, 0
	})
	return r
}

func (o *dxObject) inspect(create *syscall.Proc, native bool) graphicsAdapter {
	a := graphicsAdapter{Kind: "descriptor_failed", DeviceTest: "not_tested"}
	var desc struct { // DXGI_ADAPTER_DESC1
		Name                        [128]uint16
		Vendor, Device, Subsys, Rev uint32
		Video, Dedicated, Shared    uintptr
		LUID                        uint64
		Flags                       uint32
	}
	// IDXGIAdapter1::GetDesc1
	hr, _, _ := syscall.SyscallN(o.method(10), uintptr(unsafe.Pointer(o)), uintptr(unsafe.Pointer(&desc)))
	if uint32(hr) != 0 {
		a.HRESULT = fmt.Sprintf("0x%08x", uint32(hr))
		return a
	}
	a.VendorID, a.DeviceID = desc.Vendor, desc.Device
	a.Kind = adapterKind(syscall.UTF16ToString(desc.Name[:]), desc.Vendor, desc.Device, desc.Flags, desc.LUID)
	// CheckInterfaceSupport(IID_IDXGIDevice) is a version hint, not a D3D11 check.
	iidDevice := syscall.GUID{Data1: 0x54ec77fa, Data2: 0x1377, Data3: 0x44e6, Data4: [8]byte{0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}}
	var v uint64
	hr, _, _ = syscall.SyscallN(o.method(9), uintptr(unsafe.Pointer(o)), uintptr(unsafe.Pointer(&iidDevice)), uintptr(unsafe.Pointer(&v)))
	if uint32(hr) == 0 && v != 0 {
		a.DriverVersion = fmt.Sprintf("%d.%d.%d.%d", v>>48, uint16(v>>32), uint16(v>>16), uint16(v))
	}
	if native && create != nil {
		a.checkDevice(func() (uint32, uint32, bool) {
			// Explicit adapter + UNKNOWN only. No default device, WARP or drawing.
			const driverUnknown, sdkVersion = 0, 7
			levels := [...]uint32{level11_1, level11_0}
			var level uint32
			var device *dxObject
			hr, _, _ := create.Call(uintptr(unsafe.Pointer(o)), driverUnknown, 0, 0,
				uintptr(unsafe.Pointer(&levels[0])), uintptr(len(levels)), sdkVersion,
				uintptr(unsafe.Pointer(&device)), uintptr(unsafe.Pointer(&level)), 0)
			if uint32(hr) == 0 && device != nil {
				device.release()
			}
			return level, uint32(hr), device != nil
		})
	}
	return a
}
