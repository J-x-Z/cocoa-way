package main

import (
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"syscall"
	"unsafe"
)

var kernel32 = syscall.NewLazyDLL("kernel32.dll")

// Require a local, absolute drive path. Check from the root down so we don't
// follow a junction to a share or hydrate a cloud placeholder.
func localDir(path string) bool {
	if !drivePath(path) || !filepath.IsLocal(path[3:]) {
		return false
	}
	root, err := syscall.UTF16PtrFromString(path[:3])
	if err != nil {
		return false
	}
	kind, _, _ := kernel32.NewProc("GetDriveTypeW").Call(uintptr(unsafe.Pointer(root)))
	if kind != 3 { // DRIVE_FIXED
		return false
	}
	for i := 3; i <= len(path); i++ {
		if i != len(path) && path[i] != '\\' {
			continue
		}
		name, err := syscall.UTF16PtrFromString(path[:i])
		if err != nil {
			return false
		}
		attr, err := syscall.GetFileAttributes(name)
		if err != nil || attr&syscall.FILE_ATTRIBUTE_REPARSE_POINT != 0 {
			return false
		}
	}
	return true
}

func openPayload(path string) (*os.File, error) {
	name, err := syscall.UTF16PtrFromString(path)
	if err != nil {
		return nil, err
	}
	// Deny writes and deletion through both WinVerifyTrust passes.
	h, err := syscall.CreateFile(name, syscall.GENERIC_READ, syscall.FILE_SHARE_READ,
		nil, syscall.OPEN_EXISTING, syscall.FILE_FLAG_OPEN_REPARSE_POINT, 0)
	if err != nil {
		return nil, err
	}
	var info syscall.ByHandleFileInformation
	if syscall.GetFileInformationByHandle(h, &info) != nil || info.FileAttributes&syscall.FILE_ATTRIBUTE_REPARSE_POINT != 0 {
		syscall.CloseHandle(h)
		return nil, os.ErrInvalid
	}
	return os.NewFile(uintptr(h), path), nil
}

// WinTrust.h: WINTRUST_DATA, WINTRUST_FILE_INFO, WINTRUST_CATALOG_INFO.
type trustData struct {
	size                   uint32
	policy, sip            uintptr
	ui, revocation, choice uint32
	subject                unsafe.Pointer
	stateAction            uint32
	state, url             uintptr
	flags, uiContext       uint32
	settings               uintptr
}

type fileInfo struct {
	size    uint32
	path    *uint16
	file    uintptr
	subject *syscall.GUID
}

type catalogInfo struct {
	size, version      uint32
	catalog, tag, path *uint16
	file               uintptr
	hash               *byte
	hashSize           uint32
	context, admin     uintptr
}

var (
	genericAction = syscall.GUID{Data1: 0x00aac56b, Data2: 0xcd44, Data3: 0x11d0,
		Data4: [8]byte{0x8c, 0xc2, 0, 0xc0, 0x4f, 0xc2, 0x95, 0xee}}
	driverAction = syscall.GUID{Data1: 0xf750e6c3, Data2: 0x38ee, Data3: 0x11d1,
		Data4: [8]byte{0x85, 0xe5, 0, 0xc0, 0x4f, 0xc2, 0x95, 0xee}}
)

const (
	uiNone               = 2
	choiceFile           = 1
	choiceCatalog        = 2
	checkChainExceptRoot = 0x0080
	defaultOSVersion     = 0x0400
	cacheOnly            = 0x1000
	ciDriverMode         = 0x8000
)

type winTrust struct {
	verify, acquire, calculate, release *syscall.LazyProc
	admin                               uintptr
}

func (w *winTrust) init() bool {
	// Never search the payload directory for a DLL.
	var buf [syscall.MAX_PATH]uint16
	n, _, _ := kernel32.NewProc("GetSystemDirectoryW").Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	if n == 0 || n >= uintptr(len(buf)) {
		return false
	}
	dll := syscall.NewLazyDLL(filepath.Join(syscall.UTF16ToString(buf[:n]), "wintrust.dll"))
	w.verify = dll.NewProc("WinVerifyTrust")
	w.acquire = dll.NewProc("CryptCATAdminAcquireContext2")
	w.calculate = dll.NewProc("CryptCATAdminCalcHashFromFileHandle2")
	w.release = dll.NewProc("CryptCATAdminReleaseContext")
	return w.verify.Find() == nil && w.acquire.Find() == nil && w.calculate.Find() == nil && w.release.Find() == nil
}

func (w *winTrust) check(cat, f *os.File) (uint32, uint32, string) {
	if w.verify == nil && !w.init() {
		return 0, 0, "wintrust_unavailable"
	}
	path, err := syscall.UTF16PtrFromString(f.Name())
	if err != nil {
		return 0, 0, "invalid_path"
	}
	file := fileInfo{path: path, file: f.Fd()}
	file.size = uint32(unsafe.Sizeof(file))
	choice, subject := uint32(choiceFile), unsafe.Pointer(&file)
	if cat != f {
		if w.admin == 0 {
			algorithm, _ := syscall.UTF16PtrFromString("SHA256")
			ok, _, _ := w.acquire.Call(uintptr(unsafe.Pointer(&w.admin)), uintptr(unsafe.Pointer(&driverAction)),
				uintptr(unsafe.Pointer(algorithm)), 0, 0)
			if ok == 0 || w.admin == 0 {
				return 0, 0, "catalog_context_failed"
			}
		}
		// Use the OS SIP hash for the member tag, not the flat file pin.
		var hash [sha256.Size]byte
		size := uint32(len(hash))
		ok, _, _ := w.calculate.Call(w.admin, f.Fd(), uintptr(unsafe.Pointer(&size)), uintptr(unsafe.Pointer(&hash[0])), 0)
		if ok == 0 || size != sha256.Size {
			return 0, 0, "catalog_hash_failed"
		}
		tag, _ := syscall.UTF16PtrFromString(fmt.Sprintf("%X", hash))
		catalog, _ := syscall.UTF16PtrFromString(cat.Name())
		member := catalogInfo{catalog: catalog, tag: tag, path: path, file: f.Fd(),
			hash: &hash[0], hashSize: size, admin: w.admin}
		member.size = uint32(unsafe.Sizeof(member))
		choice, subject = choiceCatalog, unsafe.Pointer(&member)
	}

	// WTD_STATEACTION_IGNORE: no retained provider state or catalog cache.
	call := func(action *syscall.GUID, flags uint32) uint32 {
		data := trustData{ui: uiNone, choice: choice, subject: subject,
			flags: cacheOnly | checkChainExceptRoot | flags}
		data.size = uint32(unsafe.Sizeof(data))
		rc, _, _ := w.verify.Call(^uintptr(0), uintptr(unsafe.Pointer(action)), uintptr(unsafe.Pointer(&data)))
		return uint32(rc) // WinVerifyTrust returns LONG; only zero succeeds.
	}
	if _, err := f.Seek(0, 0); err != nil {
		return 0, 0, "seek_failed"
	}
	auth := call(&genericAction, 0)
	if _, err := f.Seek(0, 0); err != nil {
		return 0, 0, "seek_failed"
	}
	return auth, call(&driverAction, defaultOSVersion|ciDriverMode), ""
}

func run(args []string) report {
	if len(args) != 1 {
		return unknown("expected_payload_directory")
	}
	dir := filepath.Clean(args[0])
	if !localDir(dir) {
		return unknown("local_directory_required")
	}
	var w winTrust
	r := inspect(dir, openPayload, w.check)
	if w.admin != 0 {
		w.release.Call(w.admin, 0)
	}
	return r
}

func main() {
	r := run(os.Args[1:])
	if json.NewEncoder(os.Stdout).Encode(r) != nil {
		os.Exit(2)
	}
	os.Exit(r.exitCode())
}
