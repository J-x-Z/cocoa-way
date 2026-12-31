// PID 1 for the disposable Guest Tools test initramfs, not an installed service.
package main

import (
	"bufio"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"time"
)

func check(err error) {
	if err != nil {
		panic(err)
	}
}

func port() *os.File {
	for n := 0; n < 200; n++ {
		paths, _ := os.ReadDir("/sys/class/virtio-ports")
		for _, p := range paths {
			b, _ := os.ReadFile("/sys/class/virtio-ports/" + p.Name() + "/name")
			if strings.TrimSpace(string(b)) == "org.cocoaway.guest.v1" {
				f, err := os.OpenFile("/dev/"+p.Name(), os.O_RDWR, 0)
				if err == nil {
					return f
				}
			}
		}
		time.Sleep(25 * time.Millisecond)
	}
	panic("missing VirtIO port")
}

func main() {
	defer func() {
		if issue := recover(); issue != nil {
			fmt.Fprintln(os.Stderr, "guest test:", issue)
			// Only a successful final acknowledgement may power this guest off.
			// The host has a hard timeout for failed tests.
			select {}
		}
		syscall.Reboot(syscall.LINUX_REBOOT_CMD_POWER_OFF)
		select {}
	}()
	for _, fs := range []string{"devtmpfs", "proc", "sysfs"} {
		mp := map[string]string{"devtmpfs": "/dev", "proc": "/proc", "sysfs": "/sys"}[fs]
		check(syscall.Mount(fs, mp, fs, 0, ""))
	}
	link := port()
	cmdline, err := os.ReadFile("/proc/cmdline")
	check(err)
	if strings.Contains(" "+strings.TrimSpace(string(cmdline))+" ", " cw.publish=1 ") {
		// Model a device grant to this one test user in the disposable devtmpfs.
		check(link.Chown(65534, 65534))
		check(link.Chmod(0600))
		check(link.Close())
		cmd := exec.Command("/agent", "--publish-apps")
		cmd.SysProcAttr = &syscall.SysProcAttr{Credential: &syscall.Credential{Uid: 65534, Gid: 65534}}
		cmd.Stdout, cmd.Stderr = os.Stdout, os.Stderr
		check(cmd.Run())
		return
	}
	defer link.Close()
	in := bufio.NewReader(link)
	_, err = link.WriteString("CW_READY\n")
	check(err)
	for n := 0; n < 2; n++ {
		// Start a fresh, unprivileged process for each exchange. The agent
		// sees only JSON; the shutdown marker belongs to the test fixture.
		cmd := exec.Command("/agent")
		cmd.SysProcAttr = &syscall.SysProcAttr{Credential: &syscall.Credential{Uid: 65534, Gid: 65534}}
		pipe, err := cmd.StdinPipe()
		check(err)
		cmd.Stdout, cmd.Stderr = link, os.Stderr
		check(cmd.Start())
		for i := 0; i < 3; i++ {
			line, err := in.ReadSlice('\n')
			check(err)
			_, err = pipe.Write(line)
			check(err)
		}
		check(pipe.Close())
		check(cmd.Wait())
	}
	stop, err := in.ReadSlice('\n')
	check(err)
	if string(stop) != "CW_RECEIVED\n" {
		panic("bad test acknowledgement")
	}
	if _, err := os.Stat("/unexpected"); !os.IsNotExist(err) {
		panic("desktop entry executed")
	}
	_, err = link.WriteString("CW_FINISHED\n")
	check(err)
	_, err = in.ReadSlice('\n')
	check(err)
}
