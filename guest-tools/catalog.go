package main

import (
	"io"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"unicode"
)

const (
	desktopDir     = "usr/share/applications"
	programsDir    = "ProgramData/Microsoft/Windows/Start Menu/Programs"
	calculatorFile = "org.gnome.Calculator.desktop"
	maxEntries     = 1024
	maxApps        = 64
	maxDesktop     = 64 * 1024
)

type app struct {
	ID         string `json:"id"`
	Name       string `json:"name"`
	Launchable bool   `json:"launchable"`
}

type catalog struct {
	Apps      []app `json:"apps"`
	Truncated bool  `json:"truncated"`
}

// Walk from the volume root, not an environment- or protocol-supplied path.
func directory(base, rel string) (*os.Root, error) {
	dir, err := os.OpenRoot(base)
	if err != nil {
		return nil, err
	}
	for _, part := range strings.Split(rel, "/") {
		info, err := dir.Lstat(part)
		if err != nil || !info.IsDir() || isLink(info) {
			dir.Close()
			return nil, os.ErrNotExist
		}
		next, err := dir.OpenRoot(part)
		dir.Close()
		if err != nil {
			return nil, err
		}
		dir = next
	}
	return dir, nil
}

func enumerate(base, rel string, allow bool) (catalog, error) {
	c := catalog{Apps: []app{}}
	root, err := directory(base, rel)
	if err != nil {
		return c, err
	}
	defer root.Close()
	remaining := maxEntries
	var walk func(*os.Root, int) error
	walk = func(dir *os.Root, depth int) error {
		f, err := dir.Open(".")
		if err != nil {
			return err
		}
		defer f.Close()
		for remaining > 0 && len(c.Apps) < maxApps {
			entries, err := f.ReadDir(min(32, remaining))
			if err == io.EOF {
				return nil
			}
			if err != nil {
				return err
			}
			for _, entry := range entries {
				if remaining == 0 || len(c.Apps) == maxApps {
					c.Truncated = true
					return nil
				}
				remaining--
				file := entry.Name()
				if strings.HasPrefix(file, ".") || filepath.Base(file) != file {
					continue
				}
				info, err := dir.Lstat(file)
				if err != nil || isLink(info) {
					continue
				}
				if rel == programsDir && info.IsDir() && !strings.EqualFold(file, "Startup") {
					if depth >= 3 {
						c.Truncated = true
						continue
					}
					sub, err := dir.OpenRoot(file)
					if err != nil {
						c.Truncated = true
						continue
					}
					if walk(sub, depth+1) != nil {
						c.Truncated = true
					}
					sub.Close()
					continue
				}
				if !info.Mode().IsRegular() {
					continue
				}
				var name string
				switch {
				case rel == desktopDir && strings.HasSuffix(file, ".desktop"):
					name = desktopName(dir, file, info)
				case rel == programsDir && strings.EqualFold(filepath.Ext(file), ".lnk"):
					// Never resolve, read, or activate a Windows shortcut.
					name = strings.TrimSuffix(file, filepath.Ext(file))
				}
				if safeName(name) {
					launchable := allow && rel == desktopDir && file == calculatorFile && name == "Calculator"
					c.Apps = append(c.Apps, app{Name: name, Launchable: launchable})
				}
			}
		}
		c.Truncated = true
		return nil
	}
	err = walk(root, 0)
	sort.SliceStable(c.Apps, func(i, j int) bool { return c.Apps[i].Name < c.Apps[j].Name })
	return c, err
}

func safeName(name string) bool {
	if len(name) == 0 || len(name) > 96 || strings.TrimSpace(name) != name ||
		strings.HasPrefix(name, "-") || strings.Contains(name, " -") || strings.Contains(name, "..") {
		return false
	}
	word := false
	for _, r := range name {
		if unicode.IsLetter(r) || unicode.IsDigit(r) {
			word = true
		} else if !unicode.IsMark(r) && !strings.ContainsRune(" .-+()&_", r) {
			return false
		}
	}
	return word
}

func desktopName(dir *os.Root, file string, info os.FileInfo) string {
	if info.Size() > maxDesktop {
		return ""
	}
	f, err := dir.OpenFile(file, os.O_RDONLY|nonblock, 0)
	if err != nil {
		return ""
	}
	defer f.Close()
	if actual, err := f.Stat(); err != nil || !actual.Mode().IsRegular() || !os.SameFile(info, actual) {
		return ""
	}
	data, err := io.ReadAll(io.LimitReader(f, maxDesktop+1))
	if err != nil || len(data) > maxDesktop {
		return ""
	}
	var name string
	var inEntry, application bool
	for line := range strings.SplitSeq(string(data), "\n") {
		line = strings.TrimSpace(line)
		if strings.HasPrefix(line, "[") {
			if inEntry {
				break
			}
			inEntry = line == "[Desktop Entry]"
			continue
		}
		if !inEntry {
			continue
		}
		key, val, ok := strings.Cut(line, "=")
		if !ok {
			continue
		}
		val = strings.TrimSpace(val)
		switch strings.TrimSpace(key) {
		case "Type":
			application = val == "Application"
		case "Name":
			name = val
		case "Hidden", "NoDisplay":
			if !strings.EqualFold(val, "false") {
				return ""
			}
		}
	}
	if !application {
		return ""
	}
	return name
}
