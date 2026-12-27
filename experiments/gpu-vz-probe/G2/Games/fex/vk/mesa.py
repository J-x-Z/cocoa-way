#!/usr/bin/env python3
"""Alternative x86-64 loader + ICD for the same buffer test, no host thunk."""
import json
from pathlib import Path
import shutil
import sys
import tempfile
sys.dont_write_bytecode = True
from inputs import D, SRC, inputs, check, digest
from build import extract, install_lib, compile_probe, audit, pack

LIBS = {
    "libvulkan1": "libvulkan.so.1",
    "mesa-vulkan-drivers": "libvulkan_virtio.so",
    "zlib1g": "libz.so.1",
    "libzstd1": "libzstd.so.1",
    "libdrm2": "libdrm.so.2",
    "libx11-xcb1": "libX11-xcb.so.1",
    "libxcb-dri3-0": "libxcb-dri3.so.0",
    "libxcb-present0": "libxcb-present.so.0",
    "libxcb-xfixes0": "libxcb-xfixes.so.0",
    "libxcb-sync1": "libxcb-sync.so.1",
    "libxcb-randr0": "libxcb-randr.so.0",
    "libxcb-shm0": "libxcb-shm.so.0",
    "libxshmfence1": "libxshmfence.so.1",
    "libwayland-client0": "libwayland-client.so.0",
    "libdisplay-info3": "libdisplay-info.so.3",
    "libexpat1": "libexpat.so.1",
    "libffi8": "libffi.so.8",
    "libgcc-s1": "libgcc_s.so.1",
    "libxcb1": "libxcb.so.1",
    "libxau6": "libXau.so.6",
    "libxdmcp6": "libXdmcp.so.6"
}


def launcher():
    # Share the already frozen thunk wrapper, replacing only route-specific checks.
    script = (SRC/"run.sh").read_text()
    edits = (
        ("icd=/usr/share/vulkan/icd.d/virtio_icd.json", 'icd="$here/virtio_icd.json"'),
        ("[[ -r $icd && -r /usr/lib/libvulkan.so.1 && -r /usr/lib/libvulkan_virtio.so ]] || die \"Arch loader/ICD\"",
         '[[ -r $icd ]] || die "missing x86 ICD"'),
        ('sha256sum "$icd" /usr/lib/libvulkan.so.1 /usr/lib/libvulkan_virtio.so',
         'sha256sum "$icd" "$here/x64/libvulkan.so.1" "$here/x64/libvulkan_virtio.so"'),
        (' "FEX_THUNKHOSTLIBS=$here/host"', ''),
        ('mapped "$here/host/libvulkan-host.so"\nmapped /usr/lib/libvulkan.so.1\nmapped /usr/lib/libvulkan_virtio.so',
         '''mapped "$here/x64/libvulkan_virtio.so"
if grep -Eq '/libvulkan-host\\.so| /usr/lib/libvulkan[._]' "$state/maps"; then
    die 'unexpected host Vulkan mapping in x86 Mesa mode'
fi'''),
        ("mode=thunk", "mode=x86_mesa"),
        ("MESA_SHADER_CACHE_DISABLE=true)", "VK_LOADER_DEBUG=error,warn,driver VN_DEBUG=init "
         "MESA_DEBUG=1 MESA_SHADER_CACHE_DISABLE=true)"),
    )
    for old, new in edits:
        check(script.count(old) == 1, "Launcher template changed: " + old)
        script = script.replace(old, new)
    return script


if __name__ == "__main__":
    paths, sources = inputs(list(LIBS) + ["libvulkan-dev", "gcc-16-base"], "--fetch" in sys.argv)
    with tempfile.TemporaryDirectory(dir=D) as td:
        work = Path(td)
        out = work / "fex-vk-mesa"
        (out / "x64").mkdir(parents=True)
        (out / "notices").mkdir()
        extract(paths["gcc-16-base"], work, "usr/share/doc/gcc-16-base/copyright")
        shutil.copyfile(work/"usr/share/doc/gcc-16-base/copyright", out/"notices/GCC")
        for pkg, lib in LIBS.items():
            install_lib(pkg, out, paths, lib)
        manifest = "usr/share/vulkan/icd.d/virtio_icd.json"
        extract(paths["mesa-vulkan-drivers"], work, manifest)
        icd = json.loads((work / manifest).read_text())
        check(icd["ICD"]["library_path"] == "libvulkan_virtio.so", "Unexpected manifest")
        icd["ICD"]["library_path"] = "./x64/libvulkan_virtio.so"
        (out/"virtio_icd.json").write_text(json.dumps(icd, indent=2)+"\n")
        compile_probe(paths, work, out)
        audit(work, out)
        (out/"pins.json").write_text(json.dumps(sources, indent=2)+"\n")
        (out/"run.sh").write_text(launcher())
        (out/"run.sh").chmod(0o755)
        pack(out, work, "-r2")
