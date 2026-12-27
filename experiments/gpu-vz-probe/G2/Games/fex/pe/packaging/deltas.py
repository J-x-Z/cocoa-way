"""Verify or reproduce just the two WineHQ 11 PE deltas, offline."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
from delta_checks import API, BOOT, DLL, boot_delay, boot_links, check_implementation, elf_info, pe_info, verify_links
from sources import HQ, PPA_FP, ROOT, WINE, WINE_INDEX, WINE_VERSION, index, verify_release
from verify_archives import ARCHIVES, SCENE, manifest, pinned, sha
from wine import PE, UNIX, deb, require

HERE = Path(__file__).resolve().parent
PREP = HERE.parents[3] / ".build/play/fex-pe-prep"
D3D, BOOTSTRAP = "fex-pe-wined3d", "fex-pe-wineboot"
PINS = {
    D3D: "6f77322a8474d89d279e519c45dfdb787c30e3d58121bc8df8f33712a353c671",
    BOOTSTRAP: "1aa5a48d9adc6e261d2496130b76d1834a0f609ca58b57ded2e1f83a8762b8df",
}
PARENTS = {D3D: {"fex-play": ROOT, **ARCHIVES}, BOOTSTRAP: {**ARCHIVES, D3D: PINS[D3D]}}
WIN = "wine/" + PE
UNIX_DIR = "wine/" + UNIX
ADD = {D3D: {WIN + "d3d11.dll", WIN + "dxgi.dll"}, BOOTSTRAP: {WIN + DLL}}
REUSE = {WIN + lib + ".dll" for lib in ("wined3d", "opengl32", "winevulkan", "vulkan-1", "d3dcompiler_47")}
REUSE.update(UNIX_DIR + lib + ".so" for lib in ("opengl32", "winevulkan", "win32u", "ntdll"))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def hashes(files):
    return {name: digest(blob) for name, blob in files.items()}


def signed_input(prep, work):
    release = prep / "winehq.InRelease"
    verify_release(prep / "winehq.key", release, PPA_FP, work)
    rows = index(prep / "winehq.gz", release, "main/binary-amd64/Packages.gz",
                 WINE_INDEX, {"wine-stable-amd64"})
    row, = (r for r in rows if r["Architecture"] == "amd64" and r["Version"] == WINE_VERSION)
    path = prep / "cache/amd64.deb"
    require(path.stat().st_size == int(row["Size"]) and row["SHA256"] == WINE["amd64"] == sha(path),
            "WineHQ AMD64 package mismatch")
    return path, dict(sha256=row["SHA256"], version=WINE_VERSION, bytes=int(row["Size"]), url=HQ + row["Filename"])


def wine_files(package, wanted):
    result = {}
    for name, stream in deb(package):
        key = "wine/" + name.removeprefix("opt/wine-stable/")
        if name.startswith("opt/wine-stable/") and key in wanted:
            blob = stream.read(32 << 20)
            require(key not in result and 0 < len(blob) < 32 << 20, name)
            result[key] = blob
    require(result.keys() == wanted, "missing WineHQ members")
    return result


def archive(path, name, expected, visit):
    require(sha(path) == expected, f"archive hash: {name}")
    require(path.with_suffix(".gz.sha256").read_bytes() == manifest({path.name: expected}),
            f"sidecar mismatch: {name}")
    sums, recorded = None, {}
    with tarfile.open(path, "r|gz", bufsize=256 << 10) as tar:
        for item in tar:
            key = item.name.removeprefix(name + "/")
            require(item.isfile() and item.name == name + "/" + key and key and
                    not key.startswith("/") and ".." not in Path(key).parts and key not in recorded, item.name)
            data = tar.extractfile(item).read()
            if key == "SHA256SUMS":
                require(sums is None, "duplicate SHA256SUMS")
                sums = data
            else:
                recorded[key] = digest(data)
                visit(key, data)
    require(sums == manifest(recorded) and "pins.json" in recorded, f"internal manifest: {name}")


def pack(name, files):
    entries = dict(files, SHA256SUMS=manifest(hashes(files)))
    payload = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", mtime=0, fileobj=payload, compresslevel=9) as gz:
        with tarfile.open(mode="w|", fileobj=gz, format=tarfile.USTAR_FORMAT) as tar:
            for key, data in sorted(entries.items()):
                info = tarfile.TarInfo(name + "/" + key)
                info.size = len(data)
                info.mode = 0o644
                tar.addfile(info, io.BytesIO(data))
    return payload.getvalue()


def parents(name):
    return {k + ".tar.gz": v for k, v in PARENTS[name].items()}


def verify(directory, name):
    files = {}
    archive(directory / (name + ".tar.gz"), name, PINS[name], files.__setitem__)
    meta = json.loads(files.pop("pins.json"))
    require(files.keys() == ADD[name] and meta["signer"] == PPA_FP and
            meta["packages_sha256"] == WINE_INDEX and meta["amd64"]["sha256"] == WINE["amd64"] and
            meta["archives_sha256"] == parents(name), f"unexpected delta contents: {name}")
    if name == D3D:
        require(meta["scene_external_sha256"] == SCENE and meta["reused_sha256"].keys() == REUSE,
                "unexpected WineD3D inputs")
    else:
        require(meta["missing_before"] == [[BOOT, DLL, API]] and meta["missing_after"] == [] and
                meta["wineboot_delay"][DLL] == [API], "unexpected wineboot imports")
    print(name, PINS[name], "verified")


def stage(work, name, pin, signed, reused, **details):
    meta = dict(amd64=pin, signer=PPA_FP, packages_sha256=WINE_INDEX, archives_sha256=parents(name),
                reused_sha256=hashes(reused), **details)
    files = {key: signed[key] for key in ADD[name]}
    files["pins.json"] = (json.dumps(meta, indent=2, sort_keys=True) + "\n").encode()
    data = pack(name, files)
    require(digest(data) == PINS[name], f"rebuild differs: {name} SHA-256 {digest(data)}")
    path = work / (name + ".tar.gz")
    with path.open("xb") as output:
        output.write(data)
    with path.with_suffix(".gz.sha256").open("xb") as sidecar:
        sidecar.write(manifest({path.name: PINS[name]}))
    verify(work, name)


def baseline(prep, pin):
    # One read of the console, thunk and FEX root. Keep the console PEs for
    # wineboot; the app-local DXVK DLLs must not resolve Wine builtin imports.
    console, graphics, elf, host = {}, {}, {}, {}
    dependencies = ("advapi32 gdi32 kernel32 kernelbase msvcrt ntdll sechost "
                    "shcore shell32 shlwapi ucrtbase user32 win32u").split()
    wanted = REUSE | {WIN + n + ".dll" for n in dependencies}

    def visit(key, blob):
        if key == "pins.json" and name != "fex-play":
            require(json.loads(blob)["amd64"] == pin, name + " Wine pin")
        label = Path(key).name
        require(key not in ADD[D3D] | ADD[BOOTSTRAP], "delta already in base: " + key)
        if key.startswith(WIN) and name == "fex-pe":
            console[label] = blob
        if key in wanted:
            require(key not in graphics, key)
            graphics[key] = blob
        if key.startswith((UNIX_DIR, "x64/", "rootfs/", "wine/bin/")):
            if label == "wine":
                label = key
            require(label not in elf, key)
            elf[label] = elf_info(blob, False)
        if key.startswith(("host/", "arm64/")):
            require(label not in host, key)
            host[label] = elf_info(blob, True)

    for name, expected in PARENTS[D3D].items():
        directory = prep.parent / "fex-prep" if name == "fex-play" else prep
        archive(directory / (name + ".tar.gz"), name, expected, visit)
    require(REUSE <= graphics.keys(), "missing WineD3D dependencies")
    return console, graphics, elf, host


def build(prep, scene, work):
    package, pin = signed_input(prep, work)
    console, graphics, elf, host = baseline(prep, pin)
    delays = boot_delay(console[BOOT])
    seen, missing, before, _ = boot_links(console, delays)
    require(missing == [(BOOT, DLL, API)], f"unexpected original wineboot gaps: {missing}")
    boot_files = {WIN + n: console[n] for n in seen}
    reused = {k: graphics[k] for k in REUSE}
    wanted = ADD[D3D] | ADD[BOOTSTRAP] | boot_files.keys() | REUSE
    signed = wine_files(package, wanted)
    for group in (reused, boot_files):
        for key, blob in group.items():
            require(signed[key] == blob, "WineHQ mismatch: " + key)

    pe = {"scene.exe": pe_info(scene)}
    graphics.update({k: signed[k] for k in ADD[D3D]})
    for key, blob in graphics.items():
        if key.startswith(WIN):
            require(blob[64:81] == b"Wine builtin DLL\0", key)
            pe[Path(key).name] = pe_info(blob)
    for token in (b"WINE_D3D_CONFIG", b"Using the Vulkan renderer.", b"winevulkan.dll", b"VK_KHR_swapchain"):
        require(token in graphics[WIN + "wined3d.dll"], token)
    verify_links(pe, elf, host)
    stage(work, D3D, pin, signed, reused, scene_external_sha256=SCENE)

    # Only newdev.dll may be needed by wineboot: the two WineD3D additions
    # above are pinned in its receipt, not used to satisfy console imports.
    console[DLL] = signed[WIN + DLL]
    imports = check_implementation(console[DLL])
    after, missing, links, hops = boot_links(console, delays)
    require(not missing and after == set(seen) | {DLL} and
            links == before + sum(map(len, imports.values())), "unexpected wineboot dependency change")
    print(f"wineboot: {before} -> {links} links, {hops} forward hops, 1 -> 0 missing")
    stage(work, BOOTSTRAP, pin, signed, boot_files,
          wineboot_delay={k: sorted(v) for k, v in delays.items()}, newdev_imports=imports,
          scope="Static: wineboot direct delays plus recursive normal imports and used forwarders.",
          links_before=before, missing_before=[[BOOT, DLL, API]], links_after=links,
          forward_hops_after=hops, missing_after=missing)


def publish(work, output):
    # Both the directory and each hard link are exclusive, even after preflight.
    output.mkdir(mode=0o700)
    for name in PINS:
        for suffix in (".tar.gz", ".tar.gz.sha256"):
            os.link(work / (name + suffix), output / (name + suffix))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("build", "verify"))
    parser.add_argument("directory", type=Path, nargs="?", help="fresh build directory or pair to verify")
    parser.add_argument("--prep", type=Path, default=os.environ.get("D") or PREP, help="fex-pe-prep inputs")
    parser.add_argument("--scene", type=Path, help="external AMD64 PE (default: PREP/coast.exe)")
    args = parser.parse_args()
    prep = args.prep.resolve()
    output = args.directory
    if args.action == "verify":
        verify(output or prep.parent / "wined3d-prep", D3D)
        verify(output or prep.parent / "wineboot-delta", BOOTSTRAP)
        return
    if output is None or not output.parent.is_dir() or os.path.lexists(output):
        parser.error("build requires a new directory under an existing parent; never overwrites")
    scene = pinned(args.scene or prep / "coast.exe", SCENE)
    with tempfile.TemporaryDirectory(prefix=".wine-deltas-", dir=output.parent.resolve()) as tmp:
        os.environ.update(HOME=tmp, TMPDIR=tmp, XDG_CACHE_HOME=tmp, LC_ALL="C")
        build(prep, scene, Path(tmp))
        publish(Path(tmp), output)
    print("Output:", output)


if __name__ == "__main__":
    main()
