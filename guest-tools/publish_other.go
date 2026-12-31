//go:build !linux

package main

import "errors"

func publishApps() error { return errors.ErrUnsupported }
