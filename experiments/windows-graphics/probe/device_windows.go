//go:build windows && (amd64 || arm64)

package main

import (
	"flag"
	"fmt"
	"os"
	"runtime"
	"syscall"
	"unsafe"
)

var (
	kernel32    = syscall.NewLazyDLL("kernel32.dll")
	iidFactory1 = syscall.GUID{Data1: 0x770aae78, Data2: 0xf26f, Data3: 0x4dba, Data4: [8]byte{0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87}}
	iidAdapter1 = syscall.GUID{Data1: 0x29038f61, Data2: 0x3839, Data3: 0x4626, Data4: [8]byte{0x91, 0xfd, 0x08, 0x68, 0x79, 0x01, 0x1a, 0x05}}
	iidDevice   = syscall.GUID{Data1: 0x54ec77fa, Data2: 0x1377, Data3: 0x44e6, Data4: [8]byte{0x8c, 0x32, 0x88, 0xfd, 0x5f, 0x44, 0xc8, 0x4c}}
)

// Use system DLLs only, not translation shims alongside the executable.
func systemProc(dll, symbol string) (*syscall.Proc, error) {
	const searchSystem32 = 0x800
	name, err := syscall.UTF16PtrFromString(dll)
	if err != nil {
		return nil, err
	}
	h, _, err := kernel32.NewProc("LoadLibraryExW").Call(uintptr(unsafe.Pointer(name)), 0, searchSystem32)
	if h == 0 {
		return nil, fmt.Errorf("load %s: %w", dll, err)
	}
	// Keep these three system modules loaded for the process lifetime.
	lib := &syscall.DLL{Name: dll, Handle: syscall.Handle(h)}
	return lib.FindProc(symbol)
}

func nativeProcess() error {
	proc := kernel32.NewProc("IsWow64Process2")
	if err := proc.Find(); err != nil {
		return err
	}
	var process, native uint16
	ok, _, err := proc.Call(^uintptr(0), uintptr(unsafe.Pointer(&process)), uintptr(unsafe.Pointer(&native)))
	if ok == 0 {
		return fmt.Errorf("IsWow64Process2: %w", err)
	}
	machine := map[string]uint16{"arm64": 0xaa64, "amd64": 0x8664}
	if process != 0 || native != machine[runtime.GOARCH] {
		return fmt.Errorf("requires native binary: exe=%s process=%#x OS=%#x", runtime.GOARCH, process, native)
	}
	return nil
}

// COM methods here take only integer/pointer parameters on both 64-bit ABIs.
// Slot numbers include inherited methods (dxgi.h, d3d11.h, d3dcommon.h).
type object struct{ vtable *uintptr }

func (o *object) ptr() uintptr { return uintptr(unsafe.Pointer(o)) }

// Keep Go buffers passed as uintptr stable across the native call.
//
//go:uintptrescapes
func (o *object) call(slot int, args ...uintptr) uintptr {
	fn := *(*uintptr)(unsafe.Add(unsafe.Pointer(o.vtable), slot*8))
	var argv [8]uintptr
	argv[0] = o.ptr()
	copy(argv[1:], args)
	r, _, _ := syscall.SyscallN(fn, argv[:len(args)+1]...)
	return r
}

func (o *object) release() { o.call(2) }

func status(op string, hr uintptr) error {
	if uint32(hr) != 0 {
		return fmt.Errorf("%s: HRESULT=0x%08x", op, uint32(hr))
	}
	return nil
}

func (o *object) valid(op string, hr uintptr) error {
	if err := status(op, hr); err != nil {
		return err
	}
	if o == nil {
		return fmt.Errorf("%s returned nil", op)
	}
	return nil
}

func (o *object) query(iid *syscall.GUID) (*object, error) {
	var out *object
	hr := o.call(0, uintptr(unsafe.Pointer(iid)), uintptr(unsafe.Pointer(&out)))
	return out, out.valid("QueryInterface", hr)
}

func describe(a *object) (adapter, error) {
	var desc struct { // DXGI_ADAPTER_DESC1
		Name                           [128]uint16
		Vendor, Device, Subsys, Rev    uint32
		Video, Dedicated, Shared, LUID uint64
		Flags                          uint32
	}
	hr := a.call(10, uintptr(unsafe.Pointer(&desc)))
	if err := status("GetDesc1", hr); err != nil {
		return adapter{}, err
	}
	return adapter{syscall.UTF16ToString(desc.Name[:]), desc.Vendor, desc.Device, desc.Flags, desc.LUID}, nil
}

func driverVersion(a *object) string {
	var v uint64
	hr := a.call(9, uintptr(unsafe.Pointer(&iidDevice)), uintptr(unsafe.Pointer(&v)))
	if uint32(hr) != 0 || v == 0 {
		return fmt.Sprintf("unavailable(CheckInterfaceSupport=0x%08x)", uint32(hr))
	}
	return fmt.Sprintf("%d.%d.%d.%d", v>>48, uint16(v>>32), uint16(v>>16), uint16(v))
}

func verifyDevice(dev *object, selected adapter) error {
	dxgi, err := dev.query(&iidDevice)
	if err != nil {
		return err
	}
	defer dxgi.release()
	var base *object
	hr := dxgi.call(7, uintptr(unsafe.Pointer(&base)))
	if err := base.valid("IDXGIDevice.GetAdapter", hr); err != nil {
		return err
	}
	defer base.release()
	bound, err := base.query(&iidAdapter1)
	if err != nil {
		return err
	}
	defer bound.release()
	actual, err := describe(bound)
	if err != nil {
		return err
	}
	return selected.verifyBound(actual)
}

// Only adapter rejection or failed creation can move on to another index.
// Once a device exists, identity and workload failures are final.
func tryAdapter(index int, a *object, create *syscall.Proc, frames int) (created bool, err error) {
	defer a.release()
	desc, err := describe(a)
	if err != nil {
		return false, err
	}
	fmt.Printf("adapter=%d name=%q vendor=%04x device=%04x luid=%016x flags=%#x\n",
		index, desc.name, desc.vendor, desc.device, desc.luid, desc.flags)
	if reason := desc.reject(); reason != "" {
		return false, fmt.Errorf("%s", reason)
	}
	fmt.Printf("dxgi_driver_version=%s\n", driverVersion(a))
	// D3D11 requires UNKNOWN with a non-null explicit adapter. No default,
	// WARP, reference, or software driver creation path.
	const driverUnknown, sdkVersion = 0, 7
	levels := [...]uint32{0xb100, 0xb000}
	var level uint32
	var dev, ctx *object
	hr, _, _ := create.Call(a.ptr(), driverUnknown, 0, 0, uintptr(unsafe.Pointer(&levels[0])),
		uintptr(len(levels)), sdkVersion, uintptr(unsafe.Pointer(&dev)), uintptr(unsafe.Pointer(&level)),
		uintptr(unsafe.Pointer(&ctx)))
	if err := status("D3D11CreateDevice", hr); err != nil {
		return false, err
	}
	if dev != nil {
		defer dev.release()
	}
	if ctx != nil {
		defer ctx.release()
	}
	if dev == nil || ctx == nil {
		return true, fmt.Errorf("D3D11CreateDevice returned nil device or context")
	}
	if err := verifyDevice(dev, desc); err != nil {
		return true, err
	}
	if level != levels[0] && level != levels[1] {
		return true, fmt.Errorf("unexpected feature level %#x", level)
	}
	fmt.Printf("selected=%d driver_type=UNKNOWN(explicit_adapter) identity=matched feature_level=%d_%d\n",
		index, level>>12, (level>>8)&15)
	if err := exercise(dev, ctx, frames); err != nil {
		if removed := status("GetDeviceRemovedReason", dev.call(39)); removed != nil {
			return true, fmt.Errorf("%w; %v", err, removed)
		}
		return true, err
	}
	return true, status("GetDeviceRemovedReason", dev.call(39))
}

func run(pin, frames int) error {
	if err := nativeProcess(); err != nil {
		return err
	}
	fmt.Printf("native=windows/%s api=D3D11 mode=offscreen host_backend=unverified\n", runtime.GOARCH)
	factoryProc, err := systemProc("dxgi.dll", "CreateDXGIFactory1")
	if err != nil {
		return err
	}
	create, err := systemProc("d3d11.dll", "D3D11CreateDevice")
	if err != nil {
		return err
	}
	var factory *object
	hr, _, _ := factoryProc.Call(uintptr(unsafe.Pointer(&iidFactory1)), uintptr(unsafe.Pointer(&factory)))
	if err := factory.valid("CreateDXGIFactory1", hr); err != nil {
		return err
	}
	defer factory.release()
	for index := max(0, pin); ; index++ {
		var a *object
		hr := factory.call(12, uintptr(index), uintptr(unsafe.Pointer(&a)))
		if uint32(hr) == 0x887a0002 { // DXGI_ERROR_NOT_FOUND
			if pin >= 0 {
				return fmt.Errorf("adapter %d not found", pin)
			}
			return fmt.Errorf("no eligible D3D11 hardware adapter at feature level 11_0 or 11_1")
		}
		if err := a.valid("EnumAdapters1", hr); err != nil {
			return err
		}
		created, err := tryAdapter(index, a, create, frames)
		if created || pin >= 0 {
			return err
		}
		fmt.Printf("skipped=%d reason=%q\n", index, err)
	}
}

func main() {
	pin := flag.Int("adapter", -1, "require this DXGI adapter index (-1: first eligible)")
	frames := flag.Int("frames", 0, fmt.Sprintf("additional continuous offscreen frames (0: validation only, max %d)", maxFrames))
	flag.Parse()
	if flag.NArg() != 0 || *pin < -1 || *pin > 0xffffffff || *frames < 0 || *frames > maxFrames {
		flag.Usage()
		os.Exit(2)
	}
	runtime.LockOSThread()
	if err := run(*pin, *frames); err != nil {
		fmt.Fprintln(os.Stderr, "FAIL:", err)
		os.Exit(1)
	}
	fmt.Println("PASS: guest D3D11 offscreen pixels verified; host backend unverified")
}
