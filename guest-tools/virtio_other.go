//go:build !windows

package main

import "errors"

func runVirtioSerial(string) error { return errors.ErrUnsupported }
