# SPDX-License-Identifier: GPL-3.0-or-later
"""Prepare the optional x64 Proton IA experiment for vkd3d-proton 16ff748b.

python3 -IBS prepare.py --source SRC --out NEW [--sdk TRUSTED_AETHER_SDK]
In a fresh copy of SRC, apply NEW/topology.patch with patch -p1 and copy
NEW/cw_ia_key_v1.c (or .obj) into libs/vkd3d/ before normal Meson setup.
This is not a replacement for other device compatibility or packaging patches.
"""

import argparse
import difflib
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile


HERE = Path(__file__).resolve().parent
POLICY = HERE.parents[2] / "graphics/core/topology.aeth"
# The hooks depend on the draw fallback, pipeline key and flag layout as well
# as state.c. Do not require a Git checkout or pin unrelated device patches.
INPUTS = {
    "state.c": "2c5c4ada9d8d1c6874d414d19b0a287f2d7db2a63b38573a6a72ea441df09677",
    "command.c": "a256783fe1de393259818917c2b0ef1aed41f6204a505253453e93b3f6ad5f7e",
    "vkd3d_private.h": "c14b8431c50de7977268df2b653dd2441f1ebfe1a0a582e0e22825ee3042d175",
    "meson.build": "70b5760172dd7005b030713ed891fc71ebb33d7e413ef369682e1f7da32e575d",
}


def checked(path, pin):
    if path.resolve(strict=True) != path or not path.is_file():
        raise ValueError("expected regular input: " + path.name)
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != pin:
        raise ValueError("incompatible source: " + path.name)
    return data.decode("utf-8")


def once(text, old, new):
    if text.count(old) != 1:
        raise ValueError("unexpected source anchor: " + old[:48])
    return text.replace(old, new)


def state(text):
    init = "static HRESULT d3d12_pipeline_state_init_static_pipeline("
    hooks = (HERE / "topology.inc").read_text(encoding="utf-8")
    text = once(text, init, hooks + "\n" + init)
    early = "    if (can_compile_pipeline_early)\n    {\n"
    create = "        if (!(graphics->pipeline = d3d12_pipeline_state_create_pipeline_variant(state, "
    text = once(text, early + create + "NULL, graphics->dsv_format,", early + """        struct vkd3d_pipeline_key list_key = {0};
        if (!create_library && !graphics->library)
            list_key.topology = cw_topology_eager(state);
""" + create + "list_key.topology ? &list_key : NULL, graphics->dsv_format,")
    retain = "    /* If we have dynamic view mask, we may have to compile variants. */"
    text = once(text, retain, """    if (cw_topology_static(graphics))
        state->pso_is_fully_dynamic = false;

""" + retain)
    select = "    *dynamic_state_flags = state->graphics.pipeline_dynamic_states;\n    return state->graphics.pipeline;"
    return once(text, select, """    if (cw_topology_static(graphics) && !cw_topology_matches(graphics, dyn_state))
        return VK_NULL_HANDLE;

""" + select)


def meson(text, key):
    lib = "vkd3d_lib = static_library('vkd3d-proton', vkd3d_src, glsl_generator.process(vkd3d_shaders),\n"
    guard = """if vkd3d_platform != 'windows' or host_machine.cpu_family() != 'x86_64'
  error('The Cocoa-Way topology overlay targets x64 Windows Proton only')
endif
"""
    if key.endswith(".obj"):
        text = once(text, lib, guard + lib)
        args = "  db_generator.process(app_db), vkd3d_build, vkd3d_version,\n"
        return once(text, args, args + f"  objects             : ['{key}'],\n")
    return once(text, lib, guard + f"vkd3d_src += ['{key}']\n" + lib)


def patch(name, old, new):
    path = "libs/vkd3d/" + name
    return "".join(difflib.unified_diff(old.splitlines(True), new.splitlines(True), "a/" + path, "b/" + path))


def c_key(policy):
    # Convert only the if delimiters and tail expression in the pinned body;
    # no second vendor/stage/topology decision table.
    body = policy.split("->u32 {", 1)[1]
    body = body.replace("\n    if ", "\n    if (").replace(" {return ", ") {return ")
    body = once(body, "\n    0\n}", "\n    return 0;\n}")
    return ("""/* SPDX-License-Identifier: GPL-3.0-or-later */
/* Generated from topology.aeth. */
#include <stdint.h>
uint32_t cw_ia_key_v1(uint32_t vendor, uint32_t stages, uint32_t family, uint32_t excluded)
{""" + body).encode("ascii")


def coff_key(policy, sdk, tmp):
    with tempfile.TemporaryDirectory(dir=tmp) as work:
        wd = Path(work)
        (wd / POLICY.name).write_bytes(policy.encode("ascii"))
        env = dict(PATH=str(sdk / "llvm/bin") + os.pathsep + os.defpath, HOME=work,
                   TMPDIR=work, TMP=work, TEMP=work, XDG_CACHE_HOME=work, LC_ALL="C")
        subprocess.run([sdk / "aethc-core", "--target", "x86_64-w64-windows-gnu", "--backend", "llvm",
                        "--emit-obj", "-O3", POLICY.name, "-o", "key.obj"], cwd=wd, env=env,
                       stdin=subprocess.DEVNULL, check=True, timeout=90)
        raw = (wd / "key.obj").read_bytes()
    if not 60 <= len(raw) <= 1 << 20:
        raise ValueError("unexpected object size")
    machine, sections, symbols, count, opt, flags = struct.unpack_from("<HH4xIIHH", raw)
    strings = symbols + 18 * count
    if (machine != 0x8664 or not sections or opt or flags & 0x2002 or
            not 20 + 40 * sections <= symbols < strings <= len(raw) - 4):
        raise ValueError("expected AMD64 COFF")
    i = symbols
    while i < strings:
        zero, offset, _, section, _, storage, aux = struct.unpack_from("<IIIhHBB", raw, i)
        if not zero and storage == 2 and 0 < section <= sections and raw.startswith(b"cw_ia_key_v1\0", strings + offset):
            return raw
        i += 18 * (1 + aux)
    raise ValueError("missing cw_ia_key_v1 definition")


def prepare(source, out, sdk):
    source = source.resolve(strict=True)
    sdk = sdk.resolve(strict=True) if sdk else None
    out = out.parent.resolve(strict=True) / out.name
    if (not out.name or os.path.lexists(out) or source in out.parents or (sdk and sdk in out.parents)):
        raise ValueError("expected a new output directory outside the inputs")
    src = {name: checked(source / "libs/vkd3d" / name, pin) for name, pin in INPUTS.items()}
    policy = checked(POLICY, "91159a8328258f7c3baf4f0310fa158e8342590be07f79975a598e3a0c2994c9")
    key = "cw_ia_key_v1" + (".obj" if sdk else ".c")
    diff = patch("state.c", src["state.c"], state(src["state.c"]))
    diff += patch("meson.build", src["meson.build"], meson(src["meson.build"], key))
    data = coff_key(policy, sdk, out.parent) if sdk else c_key(policy)
    out.mkdir(mode=0o700)
    for name, raw in ((key, data), ("topology.patch", diff.encode("utf-8"))):
        with (out / name).open("xb") as f:
            f.write(raw)
        print(hashlib.sha256(raw).hexdigest(), name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--sdk", type=Path)
    args = parser.parse_args()
    try:
        prepare(args.source, args.out, args.sdk)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))
