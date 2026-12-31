"""Fixed Vee vee7 provider for the isolated G2 Venus Host only."""
import hashlib
import os
from pathlib import Path

from Paths import checked


LIBRARY = "libMoltenVK.dylib"
LIBRARY_SHA256 = "74c8b777f935ecafb87685bf1de37a95d4cf3cd0fc33a03e8cef3dd8f3ec2447"
ALIASES = ("libvulkan.dylib", "libvulkan.1.dylib")
PINS = {
    "CHECK.md": "afa130f88547589f5f54486fbfab72fac1c813c5a358c8234127a9097a4e6040",
    "SHA256SUMS": "42408e5ac031092b6ef9a02f289b365c58aebcb9622a48b8eed30b8180b0ae3a",
    "lib/" + LIBRARY: LIBRARY_SHA256,
}
MARKER = "G2_VEE_MVK_LOADED sha256=" + LIBRARY_SHA256


def loaded(raw):
    return (raw.splitlines().count(MARKER) == 1 and raw.count("G2_VEE_MVK_") == 1
            and "G2_VKR_PROVIDER" not in raw)


def library_dir(root):
    return root / ".build/play/vee-mvk/lib"


def inputs(root):
    if any(k.startswith(("DYLD_", "MESA_", "VK_", "MVK_", "VIRGL_", "RENDER_SERVER_"))
           for k in os.environ):
        raise ValueError("unexpected inherited Vee MoltenVK override")
    package = checked(library_dir(root).parent, directory=True)
    lib = checked(package / "lib", directory=True)
    if {p.name for p in lib.iterdir()} != {LIBRARY, *ALIASES}:
        raise ValueError("unexpected Vee library directory inventory")
    # Paths.checked deliberately rejects symlinks. Validate the exact search
    # aliases separately and bind only canonical regular files in the receipt.
    for name in ALIASES:
        alias = lib / name
        if not alias.is_symlink() or os.readlink(alias) != LIBRARY:
            raise ValueError("unexpected Vee Vulkan alias: " + name)
    pins = {}
    for name, expected in PINS.items():
        path = checked(package / name)
        with path.open("rb") as f:
            if hashlib.file_digest(f, "sha256").hexdigest() != expected:
                raise ValueError("unexpected Vee MoltenVK input: " + name)
        pins[str(path)] = expected
    return pins


def environment(root, compiled):
    """Revalidate the compile selection in scripts/g2-run.py before launching."""
    if (compiled.get("vee_mvk") is not True or compiled.get("vee_mvk_loaded") is not True
            or compiled.get("build") != str(root / ".build/renderer-native-20261105/out-thread")
            or compiled.get("kosmickrisp")
            or compiled.get("timeline") or compiled.get("pass") is not True
            or compiled.get("changed_inputs") != []):
        raise ValueError("expected an unambiguous successful Vee MoltenVK build")
    pins = inputs(root)
    if any(compiled["hashes"].get(name) != sha for name, sha in pins.items()):
        raise ValueError("Vee MoltenVK compile receipt does not bind this provider")
    return {"DYLD_LIBRARY_PATH": str(library_dir(root))}
