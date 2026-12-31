"""Read-only diagnostics for winarm_lab's offline NVMe image."""

from .boot import inspect_boot_files

__all__ = ["inspect_boot_files"]
