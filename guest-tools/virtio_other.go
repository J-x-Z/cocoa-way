//go:build !windows

package main

import "errors"

func runVirtioSerial() error { return errors.ErrUnsupported }
