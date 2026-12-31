package main

import (
	"os"
	"runtime"
	"strings"
	"syscall"
	"unicode/utf16"
	"unsafe"
)

const (
	nonblock         = 0
	windowsDir       = `C:\Windows`
	systemDir        = windowsDir + `\System32`
	characterMapPath = systemDir + `\charmap.exe`
)

var (
	kernel32           = syscall.NewLazyDLL("kernel32.dll")
	user32             = syscall.NewLazyDLL(systemDir + `\user32.dll`)
	getSystemDirectory = kernel32.NewProc("GetSystemDirectoryW")
	getCurrentThreadID = kernel32.NewProc("GetCurrentThreadId")
	getThreadDesktop   = user32.NewProc("GetThreadDesktop")
	getUserObjectInfo  = user32.NewProc("GetUserObjectInformationW")
)

func isLink(info os.FileInfo) bool {
	attr, ok := info.Sys().(*syscall.Win32FileAttributeData)
	return !ok || attr.FileAttributes&syscall.FILE_ATTRIBUTE_REPARSE_POINT != 0
}

func localGuest(optIn bool) guest {
	g := windowsGuest(`C:\`, optIn, canLaunchCharacterMap, startCharacterMap)
	if runtime.GOARCH == "arm64" || runtime.GOARCH == "amd64" {
		g.graphics = probeGraphics
	}
	return g
}

func canLaunchCharacterMap() bool {
	if runtime.GOARCH != "arm64" && runtime.GOARCH != "amd64" {
		return false
	}
	// Never substitute an environment-supplied Windows directory or use a
	// lookalike C:\Windows on a guest installed somewhere else.
	var buf [syscall.MAX_PATH]uint16
	if getSystemDirectory.Find() != nil {
		return false
	}
	n, _, _ := getSystemDirectory.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	if n == 0 || n >= uintptr(len(buf)) || !strings.EqualFold(syscall.UTF16ToString(buf[:n]), systemDir) {
		return false
	}
	for _, path := range []string{windowsDir, systemDir, characterMapPath} {
		info, err := os.Lstat(path)
		if err != nil || isLink(info) {
			return false
		}
		if path == characterMapPath {
			if !info.Mode().IsRegular() || info.Size() == 0 {
				return false
			}
		} else if !info.IsDir() {
			return false
		}
	}
	return ordinaryUserSession() && onInputDesktop()
}

func ordinaryUserSession() bool {
	token, err := syscall.OpenCurrentProcessToken()
	if err != nil {
		return false
	}
	defer token.Close()
	read := func(class uint32, value *uint32) bool {
		var size uint32
		const width = uint32(unsafe.Sizeof(*value))
		return syscall.GetTokenInformation(token, class, (*byte)(unsafe.Pointer(value)), width, &size) == nil && size == width
	}
	var elevated, sessionID uint32
	return read(syscall.TokenElevation, &elevated) && elevated == 0 &&
		read(syscall.TokenSessionId, &sessionID) && sessionID != 0
}

func onInputDesktop() bool {
	if getCurrentThreadID.Find() != nil || getThreadDesktop.Find() != nil || getUserObjectInfo.Find() != nil {
		return false
	}
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	thread, _, _ := getCurrentThreadID.Call()
	desktop, _, _ := getThreadDesktop.Call(thread)
	if desktop == 0 {
		return false
	}
	const uoiIO = 6 // Is our own desktop currently receiving user input?
	var active uint32
	ok, _, _ := getUserObjectInfo.Call(desktop, uoiIO, uintptr(unsafe.Pointer(&active)), unsafe.Sizeof(active), 0)
	return ok != 0 && active != 0
}

func startCharacterMap() error {
	exe, _ := syscall.UTF16PtrFromString(characterMapPath)
	dir, _ := syscall.UTF16PtrFromString(systemDir)
	env := utf16.Encode([]rune("SystemRoot=" + windowsDir + "\x00WINDIR=" + windowsDir + "\x00\x00"))
	si := syscall.StartupInfo{Flags: syscall.STARTF_USESHOWWINDOW, ShowWindow: syscall.SW_SHOWNORMAL}
	si.Cb = uint32(unsafe.Sizeof(si))
	var proc syscall.ProcessInformation
	// Explicit application, no arguments, shell, inherited handles or alternate token.
	if err := syscall.CreateProcess(exe, nil, nil, nil, false, syscall.CREATE_UNICODE_ENVIRONMENT,
		&env[0], dir, &si, &proc); err != nil {
		return err
	}
	syscall.CloseHandle(proc.Thread)
	syscall.CloseHandle(proc.Process)
	return nil
}
