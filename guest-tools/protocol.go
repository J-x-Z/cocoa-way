package main

import (
	"bufio"
	"bytes"
	"crypto/rand"
	"encoding/json"
	"errors"
	"io"
	"runtime"
	"strconv"
	"unicode/utf8"
)

const (
	version    = 1
	frameLimit = 64 * 1024
)

type request struct {
	id       uint32
	v        uint32
	method   string
	appID    string
	graphics bool
}

type response struct {
	Version int    `json:"v"`
	ID      uint32 `json:"id"`
	Result  any    `json:"result,omitempty"`
	Error   string `json:"error,omitempty"`
}

type hello struct {
	Protocol     string   `json:"protocol"`
	Session      string   `json:"session"`
	Capabilities []string `json:"capabilities"`
}

type status struct {
	OS       string          `json:"os"`
	Arch     string          `json:"arch"`
	Graphics *graphicsStatus `json:"graphics,omitempty"`
}

type guest struct {
	list     func() (catalog, error)
	launch   func() error
	graphics func() graphicsStatus
}

type session struct {
	guest
	ready            bool
	snapshot         *catalog
	graphicsSnapshot *graphicsStatus
}

// Only flat, exact, non-duplicate keys are valid. In particular, do not let
// encoding/json silently fold case or replace an earlier launch argument.
func parse(line []byte) (request, bool) {
	var r request
	if !utf8.Valid(line) || !json.Valid(line) {
		return r, false
	}
	d := json.NewDecoder(bytes.NewReader(line))
	d.UseNumber()
	if tok, _ := d.Token(); tok != json.Delim('{') {
		return r, false
	}
	seen := make(map[string]bool)
	for d.More() {
		k, _ := d.Token()
		key := k.(string)
		if seen[key] {
			return request{}, false
		}
		seen[key] = true
		val, _ := d.Token()
		switch key {
		case "v", "id":
			n, ok := val.(json.Number)
			if !ok {
				return request{}, false
			}
			u, err := strconv.ParseUint(n.String(), 10, 32)
			if err != nil || u == 0 {
				return request{}, false
			}
			if key == "v" {
				r.v = uint32(u)
			} else {
				r.id = uint32(u)
			}
		case "method", "app_id":
			s, ok := val.(string)
			if !ok || len(s) == 0 || len(s) > 64 {
				return request{}, false
			}
			if key == "method" {
				r.method = s
			} else {
				r.appID = s
			}
		case "diagnostics":
			if val != "graphics" {
				return request{}, false
			}
			r.graphics = true
		default:
			return request{}, false
		}
	}
	return r, r.v != 0 && r.id != 0 && r.method != "" && (!r.graphics || r.method == "status")
}

func (s *session) handle(line []byte) response {
	r, valid := parse(line)
	out := response{Version: version}
	if !valid {
		out.Error = "invalid_request"
		return out
	}
	out.ID = r.id
	switch {
	case r.v != version:
		out.Error = "unsupported_version"
	case (r.method == "apps.launch") != (r.appID != ""):
		out.Error = "invalid_request"
	case r.method == "hello" && s.ready:
		out.Error = "already_negotiated"
	case r.method == "hello":
		caps := []string{"status"}
		if s.list != nil {
			caps = append(caps, "apps.list")
		}
		if s.launch != nil {
			caps = append(caps, "apps.launch")
		}
		s.ready = true
		out.Result = hello{"cocoa-way.guest", rand.Text(), caps}
	case !s.ready:
		out.Error = "hello_required"
	case r.method == "status":
		info := status{OS: runtime.GOOS, Arch: runtime.GOARCH}
		if r.graphics {
			if s.graphics == nil {
				out.Error = "diagnostics_unavailable"
				break
			}
			// Plain status must keep its exact v1 shape, even after a probe.
			if s.graphicsSnapshot == nil {
				report := s.graphics()
				s.graphicsSnapshot = &report
			}
			info.Graphics = s.graphicsSnapshot
		}
		out.Result = info
	case r.method == "apps.list" && s.list != nil:
		if s.snapshot == nil {
			c, err := s.list()
			if err != nil {
				out.Error = "catalog_unavailable"
				break
			}
			for i := range c.Apps {
				c.Apps[i].ID = rand.Text()
			}
			s.snapshot = &c
		}
		out.Result = s.snapshot
	case r.method == "apps.launch" && s.launch != nil:
		out.Error = "not_launchable"
		if s.snapshot != nil {
			for i, a := range s.snapshot.Apps {
				if a.Launchable && a.ID == r.appID {
					// Consume before attempting: a retry cannot start another process.
					s.snapshot.Apps[i].Launchable = false
					if err := s.launch(); err != nil {
						out.Error = "launch_failed"
					} else {
						out.Error = ""
						out.Result = struct {
							Started bool `json:"started"`
						}{true}
					}
					break
				}
			}
		}
	default:
		out.Error = "unsupported_method"
	}
	return out
}

func encodeResponse(reply response) []byte {
	data, err := json.Marshal(reply)
	if err != nil || len(data) > frameLimit {
		data, _ = json.Marshal(response{Version: version, ID: reply.ID, Error: "response_too_large"})
	}
	return append(data, '\n')
}

// Only the Windows VirtIO transport has a readiness preamble. Never install
// catalog or launch handlers here, even if the stdio agent supports them.
func serveVirtioSerial(port io.ReadWriter, probe func() graphicsStatus) error {
	const ready = "CW_WINDOWS_V1\n"
	n, err := io.WriteString(port, ready)
	if err != nil {
		return err
	}
	if n != len(ready) {
		return io.ErrShortWrite
	}
	return serve(port, port, guest{graphics: probe})
}

func serve(in io.Reader, out io.Writer, g guest) error {
	s := session{guest: g}
	reader := bufio.NewReaderSize(in, frameLimit+2)
	for {
		line, err := reader.ReadSlice('\n')
		if err == io.EOF && len(line) == 0 {
			return nil
		}
		// Drain one bad frame without ever buffering its entire contents.
		oversize := errors.Is(err, bufio.ErrBufferFull)
		for errors.Is(err, bufio.ErrBufferFull) {
			line, err = reader.ReadSlice('\n')
		}
		if err != nil && err != io.EOF {
			return err
		}
		if err == nil {
			line = bytes.TrimSuffix(line[:len(line)-1], []byte{'\r'})
		}
		reply := response{Version: version}
		switch {
		case oversize || len(line) > frameLimit:
			reply.Error = "frame_too_large"
		case err == io.EOF:
			reply.Error = "unterminated_frame"
		default:
			reply = s.handle(line)
		}
		if _, writeErr := out.Write(encodeResponse(reply)); writeErr != nil {
			return writeErr
		}
		if err == io.EOF {
			return nil
		}
	}
}
