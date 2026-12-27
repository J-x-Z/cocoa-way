"""Isolated, opt-in G2 renderer. No system ICD discovery or package installation."""
from difflib import unified_diff
import hashlib
import json
import os
from pathlib import Path

from Paths import checked


ICD = "share/vulkan/icd.d/libkosmickrisp_icd.json"
SDK = {
    "lib/libvulkan.1.4.370.dylib": "a92c93120990506fd9eb409745b99898bdc01602e4cc2dfc427a1ed55d8dcdb2",
    "lib/libvulkan_kosmickrisp.dylib": "ea86832e87331e83d0f9b96a2cc1d65426e927906b46e437fea4ae02fb454631",
    ICD: "f6dced3fc889099bd155fdd8bca28c3465698962f1ceee71ba1c875b467715b7",
}


def environment(root, build, cache):
    if (not checked(build, directory=True).is_relative_to(root / ".build") or
            build.parent.parent != root / ".build" or build.name != "out"):
        raise ValueError("expected private G2/.build/<driver>/out")
    if any(key.startswith(("DYLD_", "MESA_", "VK_", "MVK_")) for key in os.environ):
        raise ValueError("unexpected driver override")
    sdk = build.parent / "macOS"
    for name, expected in SDK.items():
        if hashlib.sha256(checked(sdk / name).read_bytes()).hexdigest() != expected:
            raise ValueError(f"unexpected LunarG driver input: {name}")
    return {"VK_DRIVER_FILES": str(sdk / ICD), "VK_LOADER_LAYERS_DISABLE": "~implicit~",
            "MESA_SHADER_CACHE_DIR": str(cache), "MESA_SHADER_CACHE_MAX_SIZE": "48M"}


def inputs(root, build, original, baseline, job):
    """Only accept the reviewed delta on top of the source-bound control."""
    supervised = checked(job.absolute())
    if not supervised.is_relative_to(root / "evidence"):
        raise ValueError("renderer build job outside G2")
    run = json.loads(supervised.read_text())
    if (run["returncode"] or run["supervisor_failure"] or run["cleanup_errors"] or
            not run["owned_child_reaped"] or run["command"] !=
            ["meson", "compile", "-C", str(build), "-j2", "virglrenderer", "vn_protocol_driver"]):
        raise ValueError("expected successful bounded rendering library build")
    source = checked(build.parent / "virgl", directory=True)
    patch = root / "KosmicKrisp.patch"
    paths = [Path(__file__).resolve(), patch, supervised, supervised.with_suffix("")]
    paths.extend(build.parent / "macOS" / name for name in SDK)
    # Receipt keys point into the original worktree. Use them only as names;
    # compare both local trees with the pinned inventory, not the old checkout.
    recorded = Path(next(p["source"] for p in baseline["pins"]["sources"]
                         if p["name"] == "virglrenderer"))
    expected = {Path(k).relative_to(recorded): v for k, v in baseline["hashes"].items()
                if Path(k).is_relative_to(recorded)}
    if set(expected) != {p.relative_to(original) for p in original.rglob("*") if p.is_file()}:
        raise ValueError("renderer control source inventory changed")
    if not expected or set(expected) != {p.relative_to(source) for p in source.rglob("*") if p.is_file()}:
        raise ValueError("private renderer source inventory changed")
    delta = []
    for rel, digest in sorted(expected.items()):
        before, after = original / rel, source / rel
        if (not before.resolve().is_relative_to(original) or
                hashlib.sha256(before.read_bytes()).hexdigest() != digest or
                after.is_symlink() != before.is_symlink() or
                not after.resolve().is_relative_to(source) or
                (after.is_symlink() and after.readlink() != before.readlink())):
            raise ValueError(f"unbound renderer input: {rel}")
        if hashlib.sha256(after.read_bytes()).hexdigest() != digest:
            paths.append(checked(after))
            delta.extend(line.rstrip() for line in unified_diff(
                before.read_text().splitlines(), after.read_text().splitlines(),
                "a/" + str(rel), "b/" + str(rel), lineterm=""))
    if not delta or delta != patch.read_text().splitlines():
        raise ValueError("private renderer differs from the reviewed patch")
    return source, paths
