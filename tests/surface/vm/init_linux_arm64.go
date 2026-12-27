// PID 1 in the diskless Surface test only. The initramfs builder puts the test at /agent.
package main

import (
	"bufio"
	"crypto/rand"
	"fmt"
	"io"
	"os"
	"os/exec"
	"runtime"
	"strings"
	"sync/atomic"
	"syscall"
	"time"
	"unsafe"
)

func check(err error) {
	if err != nil {
		panic(err)
	}
}

func portPath(name string, deadline time.Time) string {
	return namedPort("org.cocoaway.surface."+name+".v1", deadline)
}

// Deny only the final lane. A partial connection would consume the host
// offer and break the subsequent real skip/re-arm sequence.
func checkPanel(cmd *exec.Cmd) {
	test := func(action, path string, code int, message string) {
		child := exec.Command(cmd.Path, action, path)
		child.SysProcAttr, child.Env = cmd.SysProcAttr, cmd.Env
		out, err := child.CombinedOutput()
		if child.ProcessState == nil || child.ProcessState.ExitCode() != code || !strings.Contains(string(out), message) {
			panic(fmt.Errorf("panel %s: %v: %s", action, err, out))
		}
	}
	app := cmd.Args[2]
	test("check", "/missing-program", 1, "Linux application")
	node := portPath("cursor", time.Now().Add(time.Second))
	check(os.Chmod(node, 0400))
	for _, action := range []string{"check", "app"} {
		test(action, app, 1, "org.cocoaway.surface.cursor.v1 ("+node+")")
	}
	check(os.Chmod(node, 0600))
	test("check", app, 0, "No VM connection or app started")
	fmt.Println("CW_PANEL_PREFLIGHT 1")
}

func namedPort(name string, deadline time.Time) string {
	for time.Now().Before(deadline) {
		entries, _ := os.ReadDir("/sys/class/virtio-ports")
		for _, entry := range entries {
			if !strings.HasPrefix(entry.Name(), "vport") {
				continue
			}
			value, _ := os.ReadFile("/sys/class/virtio-ports/" + entry.Name() + "/name")
			if strings.TrimSpace(string(value)) != name {
				continue
			}
			path := "/dev/" + entry.Name()
			if info, err := os.Lstat(path); err == nil && info.Mode()&os.ModeCharDevice != 0 {
				return path
			}
		}
		time.Sleep(25 * time.Millisecond)
	}
	panic("missing VirtIO port: " + name)
}

// Only the requested fixture includes its pinned kernel modules.
func loadModule(path string) {
	module, err := os.Open(path)
	check(err)
	defer module.Close()
	var empty byte
	_, _, errno := syscall.Syscall(syscall.SYS_FINIT_MODULE, module.Fd(), uintptr(unsafe.Pointer(&empty)), 0)
	runtime.KeepAlive(module)
	if errno != 0 {
		panic(fmt.Errorf("load %s: %w", path, errno))
	}
}

// This diskless test kernel and its matching modules never replace the
// standard kernel. Grant only the synthetic guest user the playback endpoint.
func playback() {
	loadModule("/virtio-rng.ko")
	for _, name := range []string{"soundcore", "snd", "snd-timer", "snd-pcm", "virtio_snd"} {
		loadModule("/" + name + ".ko")
	}
	deadline := time.Now().Add(3 * time.Second)
	for {
		if _, err := os.Stat("/dev/snd/pcmC0D0p"); err == nil {
			break
		}
		if time.Now().After(deadline) {
			cards, _ := os.ReadFile("/proc/asound/cards")
			panic("missing playback device: " + string(cards))
		}
		time.Sleep(20 * time.Millisecond)
	}
	nodes, err := os.ReadDir("/dev/snd")
	check(err)
	for _, n := range nodes {
		if strings.HasPrefix(n.Name(), "pcm") && n.Name() != "pcmC0D0p" {
			panic("unexpected PCM node " + n.Name())
		}
	}
	pcm, err := os.ReadFile("/proc/asound/pcm")
	check(err)
	if !strings.Contains(string(pcm), "playback 1") || strings.Contains(string(pcm), "capture") {
		panic("unexpected sound streams: " + string(pcm))
	}
	for _, path := range []string{"/dev/snd/controlC0", "/dev/snd/pcmC0D0p"} {
		check(os.Chown(path, 65534, 65534))
		check(os.Chmod(path, 0600))
	}
	fmt.Println("CW_AUDIO_DEVICE 1 0")
}

// The three local data ports use sockaddr_vm, not TCP. The descriptors
// are inherited by the same unprivileged guest binary as the console arm.
func hostSocket(port uint32) *os.File {
	const afVsock = 40
	addr := struct {
		family, reserved uint16
		port, cid        uint32
		zero             [4]byte
	}{family: afVsock, port: port, cid: 2} // VMADDR_CID_HOST
	fd, err := syscall.Socket(afVsock, syscall.SOCK_STREAM|syscall.SOCK_CLOEXEC, 0)
	check(err)
	_, _, errno := syscall.Syscall(syscall.SYS_CONNECT, uintptr(fd), uintptr(unsafe.Pointer(&addr)), unsafe.Sizeof(addr))
	if errno != 0 {
		_ = syscall.Close(fd)
		panic(fmt.Errorf("connect guest port %d: %w", port, errno))
	}
	return os.NewFile(uintptr(fd), "host-vsock")
}

func translatedClient() {
	loadModule("/fuse.ko")
	loadModule("/virtiofs.ko")
	check(os.Mkdir("/rosetta", 0755))
	check(syscall.Mount("rosetta", "/rosetta", "virtiofs", syscall.MS_RDONLY|syscall.MS_NOSUID|syscall.MS_NODEV, ""))
	// Explicitly handle only 64-bit, little-endian x86 Linux executables and
	// PIE (e_type 2 or 3). This binfmt registration dies with this RAM guest.
	const binfmt = "/proc/sys/fs/binfmt_misc"
	check(syscall.Mount("binfmt_misc", binfmt, "binfmt_misc", 0, ""))
	const magic = "\x7fELF\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00\x3e\x00"
	const mask = "\xff\xff\xff\xff\xff\xff\xff\x00\xff\xff\xff\xff\xff\xff\xff\xff\xfe\xff\xff\xff"
	escape := func(s string) string {
		var out strings.Builder
		for i := range s {
			fmt.Fprintf(&out, "\\x%02x", s[i])
		}
		return out.String()
	}
	rule := ":rosetta:M::" + escape(magic) + ":" + escape(mask) + ":/rosetta/rosetta:"
	check(os.WriteFile(binfmt+"/register", []byte(rule), 0))
}

func terminalMode() string {
	args, err := os.ReadFile("/proc/cmdline")
	check(err)
	for _, word := range strings.Fields(string(args)) {
		switch word {
		case "cw.typing=baseline", "cw.typing=trim", "cw.typing=reuse", "cw.typing=rect",
			"cw.typing=regions", "cw.typing=fused", "cw.typing=waypipe",
			"cw.typing=regions-profile", "cw.typing=fused-profile",
			"cw.typing=console-fused", "cw.typing=vsock-fused":
			return strings.TrimPrefix(word, "cw.typing=")
		}
	}
	return ""
}

// Keep canonical input but suppress the line editor's independent echo frame.
// Each reply is an eight-cell binary counter (yellow=0, magenta=1).
func typedRounds(input *bufio.Reader) {
	_, err := os.Stat("/repaint")
	if err != nil && !os.IsNotExist(err) {
		check(err)
	}
	repaint := err == nil
	// Only report a stuck probe. Do not log, sleep or flush diagnostics
	// through the PTY itself while measuring the normal case.
	var progress atomic.Uint32
	timer := time.AfterFunc(2*time.Second, func() {
		n := progress.Load()
		_ = os.WriteFile("/tmp/pty-progress", []byte(fmt.Sprintf("%d %d\n", (n+1)/2, n/2)), 0600)
	})
	defer timer.Stop()
	for n := 1; n <= 128; n++ {
		line, err := input.ReadSlice('\n')
		if err != nil || string(line) != []string{"a\n", "b\n"}[(n-1)%2] {
			os.Exit(4)
		}
		progress.Store(uint32(2*n - 1))
		var row strings.Builder
		if repaint {
			// Paint cells explicitly: ED may erase to the default color.
			row.WriteString([]string{"\x1b[41m", "\x1b[46m"}[(n-1)%2])
			row.WriteString("\x1b[H")
			row.WriteString(strings.Repeat(strings.Repeat(" ", 76)+"\r\n", 20))
		}
		row.WriteString("\x1b[10;9H")
		for bit := 7; bit >= 0; bit-- {
			row.WriteString([]string{"\x1b[43m", "\x1b[45m"}[(n>>bit)&1])
			row.WriteString("   \x1b[44m ")
		}
		_, err = fmt.Print(row.String())
		check(err)
		progress.Store(uint32(2 * n))
	}
}

func disableEcho() {
	var mode syscall.Termios
	for _, op := range []uintptr{syscall.TCGETS, syscall.TCSETS} {
		_, _, errno := syscall.Syscall(syscall.SYS_IOCTL, os.Stdin.Fd(), op, uintptr(unsafe.Pointer(&mode)))
		if errno != 0 {
			panic(errno)
		}
		mode.Lflag &^= syscall.ECHO | syscall.ECHONL
	}
}

// The terminal invokes this binary as its PTY child. It is not a shell.
// Run unprivileged and never enter PID 1's mount or power-off path.
func terminalChild() {
	if os.Geteuid() != 65534 || len(os.Args) != 1 {
		os.Exit(2)
	}
	typing := terminalMode() != ""
	if typing {
		disableEcho()
	}
	input := bufio.NewReader(os.Stdin)
	for _, step := range []struct{ style, prompt, want string }{
		{"\x1b[1;37;42m", "Cocoa-Way  |  Terminal input: ", "abc\n"},
		{"\x1b[1;37;44m", "Received abc. Exit: ", "x\n"},
	} {
		// ED can clear cells to the default background. Paint real cells
		// instead of requiring the terminal to implement erase-to-color.
		var screen strings.Builder
		screen.WriteString("\x1b[2J\x1b[H" + step.style)
		for i := 0; i < 20; i++ {
			fmt.Fprintf(&screen, "%-76s\r\n", step.prompt)
		}
		fmt.Print(screen.String())
		if typing && step.want == "x\n" {
			typedRounds(input)
		}
		if line, err := input.ReadSlice('\n'); err != nil || string(line) != step.want {
			os.Exit(3)
		}
	}
	// A terminal may exit successfully even if its child failed.
	done, err := os.OpenFile("/tmp/pty-ok", os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0600)
	check(err)
	check(done.Close())
}

func browserProfile() {
	check(os.MkdirAll("/dev/shm", 0755))
	check(syscall.Mount("tmpfs", "/dev/shm", "tmpfs", syscall.MS_NOSUID|syscall.MS_NODEV, "mode=1777,size=256m"))
	for _, dir := range []string{"/tmp/home", "/tmp/runtime", "/tmp/profile"} {
		check(os.Mkdir(dir, 0700))
		check(os.Chown(dir, 65534, 65534))
	}
	prefs, err := os.ReadFile("/viewer-firefox")
	check(err)
	check(os.WriteFile("/tmp/profile/user.js", prefs, 0444))
}

func main() {
	if os.Getpid() != 1 {
		terminalChild()
		return
	}
	defer func() {
		if issue := recover(); issue != nil {
			fmt.Fprintln(os.Stderr, "surface init:", issue)
		}
		// Allow the final hvc0 line to drain before removing the console.
		time.Sleep(200 * time.Millisecond)
		if err := syscall.Reboot(syscall.LINUX_REBOOT_CMD_POWER_OFF); err != nil {
			panic(err)
		}
		select {}
	}()
	for _, fs := range []string{"devtmpfs", "proc", "sysfs"} {
		mp := map[string]string{"devtmpfs": "/dev", "proc": "/proc", "sysfs": "/sys"}[fs]
		check(syscall.Mount(fs, mp, fs, 0, ""))
	}

	names := []string{"control", "input", "graphics"}
	if _, err := os.Stat("/virtio_snd.ko"); err == nil {
		playback()
	} else if !os.IsNotExist(err) {
		check(err)
	}
	terminal := false
	viewer := false
	browser := false
	vsock := false
	cmd := exec.Command("/agent")
	// Only this test archive, never data from the host channels, selects
	// a local client for the stock unprivileged Guest Bridge.
	if _, err := os.Stat("/gui.env"); err == nil {
		if target, err := os.Readlink("/bridge"); err == nil {
			if target != "/agent" {
				panic("invalid viewer bridge")
			}
			viewer = true
			cmd = exec.Command("/bridge", "run-virtio", "--rect-diff", "--keymap", "/example.xkb")
			if _, err := os.Stat("/viewer-pointer"); err == nil {
				names = append(names, "cursor")
				cmd.Args = append(cmd.Args, "--cursor-images")
				if _, err := os.Stat("/viewer-tree"); err == nil {
					cmd.Args = append(cmd.Args, "--subsurfaces")
				} else if !os.IsNotExist(err) {
					check(err)
				}
				if _, err := os.Stat("/viewer-menu"); err == nil {
					cmd.Args = append(cmd.Args, "--popups")
				} else if !os.IsNotExist(err) {
					check(err)
				}
				if _, err := os.Stat("/viewer-text"); err == nil {
					names = append(names, "clipboard")
					cmd.Args = append(cmd.Args, "--clipboard-text")
					if _, err := os.Stat("/viewer-png"); err == nil {
						cmd.Args = append(cmd.Args, "--clipboard-png")
					} else if !os.IsNotExist(err) {
						check(err)
					}
				} else if !os.IsNotExist(err) {
					check(err)
				}
			} else if !os.IsNotExist(err) {
				check(err)
			}
		} else if !os.IsNotExist(err) {
			check(err)
		} else {
			cmd.Args = append(cmd.Args, "run-fds", "--keymap", "/example.xkb", "--rect-diff")
		}
		if _, err := os.Stat("/viewer-firefox"); err == nil {
			if !viewer {
				panic("invalid browser fixture")
			}
			browserProfile()
			browser = true
			cmd.Args = append(cmd.Args, "--subsurfaces", "--popups", "--output", "1280", "800", "1", "60000",
				"--", "/usr/lib/firefox-esr/firefox-esr", "--no-remote", "--new-instance", "--profile", "/tmp/profile",
				"--width", "900", "--height", "640", "file:///firefox.html")
		} else if !os.IsNotExist(err) {
			check(err)
		} else if scale, err := os.ReadFile("/viewer-qt"); err == nil {
			if !viewer || (string(scale) != "1" && string(scale) != "1.5" && string(scale) != "2") {
				panic("invalid Qt fixture")
			}
			integer := string(scale)
			if integer == "1.5" {
				integer = "2"
				cmd.Args = append(cmd.Args, "--viewport-scale", "180")
			}
			cmd.Args = append(cmd.Args, "--subsurfaces", "--output", "1920", "1080", integer, "60000", "--", "/qmlscene", "/test.qml")
		} else if os.IsNotExist(err) {
			cmd.Args = append(cmd.Args, "--output", "1920", "1080", "1", "60000", "--", "/gtk-app")
		} else {
			check(err)
		}
		env, err := os.ReadFile("/gui.env")
		check(err)
		cmd.Env = strings.Split(string(env), "\n")
	} else if !os.IsNotExist(err) {
		check(err)
	} else if _, err := os.Stat("/weston-terminal"); err == nil {
		terminal = true
		check(os.MkdirAll("/dev/pts", 0755))
		check(syscall.Mount("devpts", "/dev/pts", "devpts", syscall.MS_NOSUID|syscall.MS_NOEXEC, "ptmxmode=0666,mode=0620"))
		check(os.Chmod("/dev/ptmx", 0666))
		mode := terminalMode()
		if mode == "console-fused" || mode == "vsock-fused" {
			loadModule("/vsock.ko")
			loadModule("/vmw_vsock_virtio_transport_common.ko")
			loadModule("/vmw_vsock_virtio_transport.ko")
			vsock = mode == "vsock-fused"
		}
		if mode == "waypipe" {
			cmd = exec.Command("/terminal-relay", "--waypipe")
		} else {
			cmd.Args = append(cmd.Args, "run-fds", "--keymap", "/example.xkb", "--output", "2560", "1600", "2", "75000")
			switch mode {
			case "trim":
				cmd.Args = append(cmd.Args, "--row-diff")
			case "reuse":
				cmd.Args = append(cmd.Args, "--row-reuse")
			case "rect":
				cmd.Args = append(cmd.Args, "--rect-diff")
			case "regions", "regions-profile":
				cmd.Args = append(cmd.Args, "--regions")
			case "fused", "fused-profile", "console-fused", "vsock-fused":
				cmd.Args = append(cmd.Args, "--fused")
			}
			if mode == "regions-profile" || mode == "fused-profile" {
				cmd.Args = append(cmd.Args, "--capture-stats")
			}
			cmd.Args = append(cmd.Args, "--", "/weston-terminal", "--font=DejaVu Sans Mono", "--font-size=14", "--shell=/init")
		}
		if mode != "" {
			fmt.Println("CW_PTY_MODE", mode)
		}
		cmd.Env = []string{"LD_LIBRARY_PATH=/lib", "XDG_RUNTIME_DIR=/tmp", "HOME=/tmp", "LC_ALL=C.UTF-8",
			"FONTCONFIG_FILE=/etc/fonts/fonts.conf", "WESTON_DATA_DIR=/usr/share/weston",
			"XCOMPOSEFILE=/usr/share/X11/locale/en_US.UTF-8/Compose"}
	} else if !os.IsNotExist(err) {
		check(err)
	} else if _, err := os.Stat("/pointer-client"); err == nil {
		names = append(names, "cursor")
		cmd.Args = append(cmd.Args, "run-fds", "--pointer", "--", "/pointer-client")
	} else if !os.IsNotExist(err) {
		check(err)
	} else if _, err := os.Stat("/weston-simple-shm"); err == nil {
		if _, err := os.Stat("/virtiofs.ko"); err == nil {
			translatedClient()
		} else if !os.IsNotExist(err) {
			check(err)
		}
		cmd.Args = append(cmd.Args, "run-fds", "--keymap", "/example.xkb",
			"--output", "2560", "1600", "2", "75000", "--", "/weston-simple-shm")
		cmd.Env = []string{"LD_LIBRARY_PATH=/lib", "XDG_RUNTIME_DIR=/tmp"}
	} else if !os.IsNotExist(err) {
		check(err)
	}
	cmd.SysProcAttr = &syscall.SysProcAttr{Credential: &syscall.Credential{Uid: 65534, Gid: 65534}}
	cmd.Stdout, cmd.Stderr = os.Stdout, os.Stderr
	deadline := time.Now().Add(10 * time.Second)
	for i, name := range names {
		if vsock {
			port := hostSocket(4050 + uint32(i))
			defer port.Close()
			cmd.ExtraFiles = append(cmd.ExtraFiles, port)
			continue
		}
		path := portPath(name, deadline)
		if viewer {
			// Opening and closing a port here can hang up the real bridge.
			check(os.Chown(path, 65534, 65534))
			check(os.Chmod(path, 0600))
			continue
		}
		port, err := os.OpenFile(path, os.O_RDWR, 0)
		check(err)
		defer port.Close()
		check(syscall.SetNonblock(int(port.Fd()), false))
		cmd.ExtraFiles = append(cmd.ExtraFiles, port)
	}
	if vsock {
		fmt.Println("CW_PTY_CONNECTED", len(cmd.ExtraFiles))
	}
	// Keep child output distinct from PID 1's completion record, even if it
	// contains a marker from another run or ends without a newline.
	var token [16]byte
	_, err := rand.Read(token[:])
	check(err)
	fmt.Printf("\nCW_SURFACE_READY %x\n", token)
	if terminal && terminalMode() != "" {
		timer := time.AfterFunc(4*time.Second, func() {
			line, err := os.ReadFile("/tmp/pty-progress")
			if err == nil {
				fmt.Fprintf(os.Stderr, "CW_PTY_STALLED read_written=%s", line)
			}
		})
		defer timer.Stop()
	}
	var catalog *exec.Cmd
	if viewer {
		if _, err := os.Stat("/guest-tools"); err == nil {
			path := namedPort("org.cocoaway.guest.v1", deadline)
			check(os.Chown(path, 65534, 65534))
			check(os.Chmod(path, 0600))
			catalog = exec.Command("/guest-tools", "--publish-apps")
			catalog.SysProcAttr = &syscall.SysProcAttr{Credential: &syscall.Credential{Uid: 65534, Gid: 65534}}
			catalog.Stderr = os.Stderr
			check(catalog.Start())
		} else if !os.IsNotExist(err) {
			check(err)
		}
		line, readErr := os.ReadFile("/proc/cmdline")
		check(readErr)
		flags := " " + strings.TrimSpace(string(line)) + " "
		if browser {
			if cmd.Args[2] != "--rect-diff" {
				panic("unexpected browser damage option")
			}
			if strings.Contains(flags, " cwqa.regions=1 ") {
				cmd.Args[2] = "--regions"
			}
			fmt.Println("CW_FF_DAMAGE", cmd.Args[2])
		}
		recoverTest := strings.Contains(flags, " cwqa.viewer_recover=1 ")
		manual := strings.Contains(flags, " cwqa.viewer_manual=1 ")
		if manual && browser {
			// Exercise exactly the kit's short command, not the fixture's
			// external XKB map, output settings, or protocol options.
			for i, arg := range cmd.Args {
				if arg == "--" {
					cmd.Args = append([]string{cmd.Args[0], "app"}, cmd.Args[i+1:]...)
					break
				}
			}
			if cmd.Args[1] != "app" {
				panic("missing browser program")
			}
			checkPanel(cmd)
		} else if manual {
			cmd.Args = append([]string{cmd.Args[0], "run-virtio", "--manual-start"}, cmd.Args[2:]...)
		}
		if recoverTest || strings.Contains(flags, " cwqa.viewer_repeat=1 ") {
			// Never inherit the first bridge's ports or let the host pick
			// the executable. The signal port belongs only to test PID 1.
			first := exec.Command(cmd.Path, cmd.Args[1:]...)
			first.SysProcAttr = cmd.SysProcAttr
			first.Stdout, first.Stderr, first.Env = os.Stdout, os.Stderr, cmd.Env
			if recoverTest {
				p, e := os.OpenFile(portPath("rearm", deadline), os.O_RDWR, 0)
				check(e)
				waitGrant := func(want byte) {
					var grant [1]byte
					// devtmpfs can appear before the initial VirtIO OPEN.
					// Only the first grant can see this startup EOF.
					until := time.Now().Add(time.Second)
					n, e := p.Read(grant[:])
					for want == 1 && n == 0 && e == io.EOF && time.Now().Before(until) {
						time.Sleep(10 * time.Millisecond)
						n, e = p.Read(grant[:])
					}
					check(e)
					if n != 1 || grant[0] != want {
						panic("invalid viewer grant")
					}
					fmt.Println("CW_GUEST_REARM", want)
				}
				if manual {
					if first.Run() == nil || first.ProcessState == nil || first.ProcessState.ExitCode() != 2 {
						panic("expected the host to decline the first launch")
					}
					fmt.Println("CW_GUEST_DECLINED 2")
					waitGrant(1)
				} else {
					partial, e := os.OpenFile(portPath("control", deadline), os.O_RDWR, 0)
					check(e)
					check(partial.Close())
					waitGrant(1)
					first.Env = append(first.Env, "CW_QA_INTERRUPT=1")
					if first.Run() == nil || first.ProcessState == nil || first.ProcessState.ExitCode() <= 0 {
						panic("expected the first bridge to report a client failure")
					}
					waitGrant(2)
				}
				check(p.Close())
			} else {
				check(first.Run())
				time.Sleep(2 * time.Second)
			}
		}
	}
	err = cmd.Run()
	if catalog != nil {
		check(catalog.Wait())
		fmt.Println("CW_CATALOG_ACK 1")
	}
	status := 0
	if err != nil {
		fmt.Fprintln(os.Stderr, "surface guest:", err)
		status = 127
		if cmd.ProcessState != nil {
			status = cmd.ProcessState.ExitCode()
		}
	} else if browser {
		usage, ok := cmd.ProcessState.SysUsage().(*syscall.Rusage)
		if !ok {
			panic("missing browser wait4 accounting")
		}
		fmt.Printf("\nCW_FF_GUEST_USAGE %d %d %d %d %d %d %d\n", cmd.ProcessState.UserTime().Nanoseconds(),
			cmd.ProcessState.SystemTime().Nanoseconds(), usage.Maxrss, usage.Minflt, usage.Majflt, usage.Nvcsw, usage.Nivcsw)
	} else if terminal {
		if usage, ok := cmd.ProcessState.SysUsage().(*syscall.Rusage); ok {
			fmt.Printf("CW_PTY_USAGE %d %d %d %d %d %d %d\n", cmd.ProcessState.UserTime().Nanoseconds(),
				cmd.ProcessState.SystemTime().Nanoseconds(), usage.Maxrss, usage.Minflt, usage.Majflt, usage.Nvcsw, usage.Nivcsw)
		}
		if _, err := os.Stat("/tmp/pty-ok"); err != nil {
			fmt.Fprintln(os.Stderr, "terminal input sequence not confirmed")
			status = 126
		}
	}
	fmt.Printf("\nCW_SURFACE_EXIT %x %d\n", token, status)
	if viewer {
		// The real VM worker releases the viewer when the VM stops, unlike
		// the direct-kernel harness. Leave time for its final 3 s Metal drain
		// only in the explicit, short-lived UEFI test image.
		line, err := os.ReadFile("/proc/cmdline")
		check(err)
		for _, flag := range strings.Fields(string(line)) {
			if flag == "cwqa.viewer_drain=1" {
				time.Sleep(4 * time.Second)
				break
			}
		}
	}
}
