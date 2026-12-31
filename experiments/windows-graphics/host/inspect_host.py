"""Offline UTM viogpu3d v0.6 preflight: python3 -IB inspect_host.py

Exit 0: a PCI GL device advertises the Direct3D (Neptune) option set.
Exit 1: only Vulkan (Venus), generic GL or display; 2: incomplete/unknown.
This does not realize a device or test the renderer, driver or guest.

Source: utmapp/UTM Configuration/UTMQemuConfiguration+Arguments.swift
(isNeptuneSupported and isVulkanSupported are independent); utmapp/qemu
utm-edition hw/display/virtio-gpu{,-gl,-virgl}.c. Even with the option,
realization can fail without HAVE_VIRGL_RENDERER_NEPTUNE. The Darwin
native backend is loaded separately (utmapp/virglrenderer meson.build).
"""

import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tests/hvf/windows"))
import lab_paths


GL = {"virtio-ramfb-gl", "virtio-gpu-gl-pci", "virtio-vga-gl"}
PCI = GL | {"virtio-ramfb", "virtio-gpu-pci", "virtio-vga"}
BUSES = {**dict.fromkeys(PCI, "PCI"), "ramfb": "System",
         "virtio-gpu-device": "virtio-bus", "virtio-gpu-gl-device": "virtio-bus"}
TYPES = {"blob": "bool", "hostmem": "size", "neptune": "bool", "venus": "bool",
         "drm_native_context": "bool", "virgl": "bool"}
# Unknown takes precedence; each complete build is still reported separately.
STATES = ("display_only", "virgl_unverified", "venus_advertised", "neptune_advertised", "unknown")


def _devices(inventory):
    if not isinstance(inventory, str) or not inventory.endswith("\n"):
        raise ValueError("invalid_inventory")
    lines = inventory.splitlines()
    if lines.count("Display devices:") != 1:
        raise ValueError("invalid_inventory")
    devices = []
    for line in lines[lines.index("Display devices:") + 1:]:
        if not line:
            break
        row = re.fullmatch(r'name "([^"]+)"(?:, bus ([^, ]+))?(?:, .*)?', line)
        if not row:
            raise ValueError("invalid_inventory")
        name, bus = row.groups()
        if name in BUSES:
            if bus != BUSES[name] or name in devices:
                raise ValueError("invalid_device")
            devices.append(name)
    if not devices:
        raise ValueError("no_known_display")
    return devices


def _options(name, help_text):
    if not isinstance(help_text, str) or not help_text.endswith("\n"):
        raise ValueError("invalid_options")
    lines = help_text.splitlines()
    if len(lines) < 2 or lines[0] != name + " options:":
        raise ValueError("invalid_options")
    options = set()
    for line in lines[1:]:
        row = re.fullmatch(r"\s+([\w.-]+)=<(\S+)>(?:\s+.*)?", line)
        if not row:
            raise ValueError("invalid_options")
        key, kind = row.groups()
        if key in TYPES:
            if key in options or kind != TYPES[key]:
                raise ValueError("invalid_property")
            options.add(key)
    return options


def evaluate(inventory, details):
    """Evaluate one build's -device help and {PCI name: -device NAME,help}."""
    devices = {}
    states = {"display_only"}
    try:
        if not isinstance(details, dict):
            raise ValueError("invalid_options")
        for name in _devices(inventory):
            options = _options(name, details.get(name, "")) if name in PCI else set()
            if name not in GL and options & {"venus", "neptune"}:
                raise ValueError("unexpected_backend")
            routes = set()
            if name in GL and {"blob", "hostmem"} <= options:
                routes = options & {"neptune", "venus"}
            devices[name] = {"advertised": sorted(options), "routes": sorted(routes)}
            if name in GL or name == "virtio-gpu-gl-device" or "virgl" in options:
                states.add("virgl_unverified")
            states.update(route + "_advertised" for route in routes)
    except ValueError as exc:
        return {"status": "unknown", "reason": str(exc)}
    return {"status": max(states, key=STATES.index), "devices": devices}


def prefixes():
    try:
        lab_paths.external_volume()
        return (lab_paths.brew(),)
    except (OSError, ValueError, subprocess.SubprocessError):
        return ()


def inspect_installed():
    """Only active Homebrew links into the corresponding installed qemu keg."""
    builds = []
    for prefix in prefixes():
        link = prefix / "bin/qemu-system-aarch64"
        if not link.is_symlink():
            continue
        try:
            exe = link.resolve(strict=True)
            keg = exe.parent.parent
            if (keg.parent != prefix / "Cellar/qemu" or exe != keg / "bin" / link.name
                    or not exe.is_file() or not (keg / "INSTALL_RECEIPT.json").is_file()):
                raise ValueError("not_installed_qemu")

            def query(arg):
                run = subprocess.run([str(exe), "-device", arg], check=True, timeout=5,
                                     stdin=subprocess.DEVNULL, capture_output=True,
                                     env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"})
                if run.stderr:
                    raise ValueError("unexpected_stderr")
                return run.stdout.decode("utf-8")

            inventory = query("help")
            details = {name: query(name + ",help") for name in _devices(inventory) if name in PCI}
            builds.append(dict(evaluate(inventory, details), binary=str(exe)))
        except (OSError, RuntimeError, ValueError, subprocess.SubprocessError) as exc:
            builds.append({"binary": str(link), "status": "unknown",
                           "reason": str(exc) if type(exc) is ValueError else type(exc).__name__})
    status = max((b["status"] for b in builds), key=STATES.index, default="unknown")
    code = {"neptune_advertised": 0, "unknown": 2}.get(status, 1)
    report = {"schema": "triton.host.v1", "status": status, "builds": builds,
              "native_renderer": "not_checked", "hardware_3d": "not_tested"}
    if not builds:
        report["reason"] = "external checkout and installed QEMU under HOMEBREW_PREFIX required"
    return report, code


if __name__ == "__main__":
    if len(sys.argv) != 1:
        print("usage: inspect_host.py", file=sys.stderr)
        sys.exit(2)
    result, exit_code = inspect_installed()
    print(json.dumps(result, sort_keys=True, separators=(",", ":")))
    sys.exit(exit_code)
