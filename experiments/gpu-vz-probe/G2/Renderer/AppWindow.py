"""Bind one lab-only, no-clipboard viewer/guest pair from a local surface-kit build."""
import hashlib
import json
import re
from pathlib import Path

from Paths import checked

ASSETS = ("cocoa-way-viewer", "cocoa-way-bridge")
HOST = ("GuestChannel.swift", "SurfacePorts.swift", "SurfaceHost.swift", "SurfaceOffer.swift")


def matched(meta):
    if not isinstance(meta, dict):
        return False
    app = meta.get("app")
    return (type(meta.get("version")) is int and meta["version"] == 1
            and meta.get("protocol") == "CWT1" and meta.get("guest") == "linux-aarch64"
            and meta.get("host") == "macos-arm64" and meta.get("guest_mode") == "run-virtio"
            and meta.get("gtk_fixture") is False and isinstance(app, dict)
            and app.get("command") == "cocoa-way-bridge app /absolute/program"
            and app.get("pacing_option") == "--paced"
            and app.get("requires_approval") is True and app.get("clipboard") is False)


def prepare(root, out, kit, expected):
    kit = checked(kit.absolute(), directory=True)
    if (not re.fullmatch("surface-kit-[a-z0-9_]+", kit.name) or kit.parent.name != "target" or
            kit.stat().st_dev != root.stat().st_dev):
        raise ValueError("use the matching external checkout's local target/surface-kit build")
    manifest = checked(kit / "kit.json")
    raw = manifest.read_bytes()
    if hashlib.sha256(raw).hexdigest() != expected:
        raise ValueError("kit manifest changed")
    meta = json.loads(raw)
    if not matched(meta):
        raise ValueError("expected one matched, manually gated CWT1 kit")
    trusted = []
    for name in ASSETS:
        asset = checked(kit / name)
        if (not 512 <= asset.stat().st_size <= 32 << 20 or
                hashlib.sha256(asset.read_bytes()).hexdigest() != meta["sha256"][name]):
            raise ValueError("changed kit member: " + name)
        trusted.append(asset)
    sources = [checked(kit.parents[1] / "native/guest" / name) for name in HOST]
    pin = out / "AppWindowPin.swift"
    digest = bytes.fromhex(meta["sha256"][ASSETS[0]])
    supports_slot = "true" if meta.get("app_slot") == "CWT1_SLOT1" else "false"
    with pin.open("x") as f:
        f.write(f"enum AppWindowPin {{ static let viewer: [UInt8] = {list(digest)}; "
                f"static let supportsSlot = {supports_slot} }}\n")
    return [*trusted, manifest, *sources, pin], [
        "-D", "SURFACE_KIT", "-D", "SURFACE_GTK_QA", str(pin), str(root / "Renderer/AppWindow.swift"),
        *map(str, sources)]
