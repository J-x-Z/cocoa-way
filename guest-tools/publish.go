package main

import (
	"bufio"
	"errors"
	"io"
	"io/fs"
	"os"
	"strings"
	"time"
)

func findAppPort(ports fs.FS) (name, device string, err error) {
	entries, err := fs.ReadDir(ports, ".")
	if err != nil {
		return "", "", err
	}
	for _, entry := range entries {
		node := entry.Name()
		data, err := fs.ReadFile(ports, node+"/name")
		if errors.Is(err, fs.ErrNotExist) {
			continue // Unnamed console.
		}
		if err != nil {
			return "", "", err
		}
		if strings.TrimSuffix(string(data), "\n") != "org.cocoaway.guest.v1" {
			continue
		}
		pair, ok := strings.CutPrefix(node, "vport")
		bus, port, _ := strings.Cut(pair, "p")
		if name != "" || !ok || bus == "" || port == "" || strings.Trim(bus+port, "0123456789") != "" {
			return "", "", fs.ErrInvalid
		}
		name = node
	}
	if name == "" {
		return "", "", fs.ErrNotExist
	}
	data, err := fs.ReadFile(ports, name+"/dev")
	return name, strings.TrimSuffix(string(data), "\n"), err
}

type consoleReader struct {
	io.Reader
	deadline time.Time
}

func (r consoleReader) Read(p []byte) (int, error) {
	for time.Now().Before(r.deadline) {
		n, err := r.Reader.Read(p)
		if n != 0 || (err != nil && err != io.EOF) {
			return n, err
		}
		// virtio-console can return zero before the host connects. os.File
		// reports this as EOF, even though the next read can succeed.
		time.Sleep(10 * time.Millisecond)
	}
	return 0, os.ErrDeadlineExceeded
}

func writeFrame(w io.Writer, data []byte) error {
	for len(data) != 0 {
		n, err := w.Write(data)
		if err != nil {
			return err
		}
		if n <= 0 || n > len(data) {
			return io.ErrShortWrite
		}
		data = data[n:]
	}
	return nil
}

func exchangeApps(port io.ReadWriter, g guest, deadline time.Time) error {
	if err := writeFrame(port, []byte("CW_APPS_V1\n")); err != nil {
		return err
	}
	// Only the three literal GuestCatalogClient frames are valid here.
	in := bufio.NewReaderSize(consoleReader{port, deadline}, 64)
	s := session{guest: guest{list: g.list}}
	for _, want := range [...]string{
		`{"v":1,"id":1,"method":"hello"}` + "\n",
		`{"v":1,"id":2,"method":"status"}` + "\n",
		`{"v":1,"id":3,"method":"apps.list"}` + "\n",
	} {
		line, err := in.ReadSlice('\n')
		if err != nil {
			return err
		}
		if string(line) != want {
			return errors.New("unexpected catalog request")
		}
		reply := s.handle(line)
		if err := writeFrame(port, encodeResponse(reply)); err != nil {
			return err
		}
		if reply.Error != "" {
			return errors.New("catalog request failed")
		}
	}
	ack, err := in.ReadSlice('\n')
	if err != nil {
		return err
	}
	if string(ack) != "CW_APPS_OK\n" || in.Buffered() != 0 {
		return errors.New("unexpected catalog acknowledgement")
	}
	return nil
}
