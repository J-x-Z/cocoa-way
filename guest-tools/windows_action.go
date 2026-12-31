package main

import "os"

const characterMapName = "Character Map (Windows test)"

func windowsGuest(base string, optIn bool, available func() bool, start func() error) guest {
	allowed := optIn && available()
	g := guest{list: func() (catalog, error) {
		c, err := enumerate(base, programsDir, false)
		if !allowed {
			return c, err
		}
		// Reserve one slot even on a full or inaccessible Start menu. Only
		// this synthetic entry gets a launchable ID, never a shortcut.
		if err != nil {
			c = catalog{Truncated: true}
		} else if len(c.Apps) == maxApps {
			c.Apps = c.Apps[:maxApps-1]
			c.Truncated = true
		}
		c.Apps = append([]app{{Name: characterMapName, Launchable: true}}, c.Apps...)
		return c, nil
	}}
	if allowed {
		g.launch = func() error {
			if !available() {
				return os.ErrPermission
			}
			return start()
		}
	}
	return g
}
