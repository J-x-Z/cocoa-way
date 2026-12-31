package main

import (
	"fmt"
	"os"
	"syscall"
	"time"
)

func publishApps() error {
	if os.Getuid() == 0 || os.Getuid() != os.Geteuid() || os.Getgid() != os.Getegid() {
		return os.ErrPermission
	}
	deadline := time.Now().Add(10 * time.Second)
	name, device, err := findAppPort(os.DirFS("/sys/class/virtio-ports"))
	if err != nil {
		return err
	}
	port, err := os.OpenFile("/dev/"+name, os.O_RDWR|syscall.O_NONBLOCK|syscall.O_NOFOLLOW|syscall.O_NOCTTY, 0)
	if err != nil {
		return err
	}
	defer port.Close()
	info, err := port.Stat()
	if err != nil || info.Mode()&os.ModeCharDevice == 0 {
		return os.ErrInvalid
	}
	// Linux dev_t encodes the low eight minor bits below the 12-bit major.
	rdev := uint64(info.Sys().(*syscall.Stat_t).Rdev)
	major, minor := rdev>>8&0xfff, rdev&0xff|rdev>>12&0xfff00
	if fmt.Sprintf("%d:%d", major, minor) != device {
		return os.ErrInvalid
	}
	if err := port.SetDeadline(deadline); err != nil {
		return err
	}
	return exchangeApps(port, localGuest(false), deadline)
}
