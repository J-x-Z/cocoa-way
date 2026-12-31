"""Opt-in D3D11 ring backend. Transform staged sources, never the vendor tree."""
import hashlib
import json
from pathlib import Path


SDK = "99e3a83c048915b1d0b03572503fe48b72782d82c2994f25929f5a551249b76b"
CORE = "330d55e3637e857ea9b99d80729e8b93e3e13cd3533d1f96012cad7388d5cdea"
HERE = Path(__file__).resolve().parent
DISPATCH = '''   while (npt_cs_decoder_has_command(dec)) {
      /* Peek for per-method attribution; the dispatcher peeks again. */
      uint32_t cmd_type = 0;
      uint64_t t0 = 0;
      if (prof_enabled) {
         struct npt_command_header peek;
         npt_cs_decoder_peek(dec, sizeof(peek), &peek, sizeof(peek));
         cmd_type = peek.cmd_type;
         t0 = npt_profile_now_ns();
      }

      if (!npt_context_dispatch_one_command(ring->context, &ring->dispatch,
                                            dec, &ring->encoder)) {
'''
PLANNED = '''   struct cw_npt11_batch batch;
   cw_npt11_begin(&batch, ring, buffer, size);
   while (npt_cs_decoder_has_command(dec)) {
      uint32_t cmd_type = 0;
      uint64_t t0 = 0;
      if (!cw_npt11_dispatch_one(&batch, ring, prof_enabled, &cmd_type, &t0)) {
'''


def splice(source):
    """Leave progress, waits, reply, fallback and fence handling in Neptune."""
    header = '#include "neptune-protocol/npt_protocol_host_dispatch.h"'
    account = 'npt_profile_record_dispatch(&ring->profile, cmd_type, dispatch_ns);'
    tail = '   return ret;\n}\n\nvoid\nnpt_ring_start('
    for old, new in (
        (header, header + '\n#include "cw_dispatch.h"'),
        ("npt_ring_thread_current = ring;",
         "npt_ring_thread_current = ring;\n   struct cw_npt11_totals totals = {0};"),
        ("npt_ring_submit_cmd(struct npt_ring *ring,",
         "npt_ring_submit_cmd(struct npt_ring *ring, struct cw_npt11_totals *stats,"),
        ("npt_ring_submit_cmd(ring, ring->cmd, cmd_size, ring_head)",
         "npt_ring_submit_cmd(ring, &totals, ring->cmd, cmd_size, ring_head)"),
        (DISPATCH, PLANNED),
        (account, account + "\n         cw_npt11_note(stats, &batch, cmd_type, dispatch_ns);"),
        (tail, "   cw_npt11_finish(&totals, ctx->ctx_id, ring->id);\n" + tail),
    ):
        if source.count(old) != 1:
            raise ValueError(f"Unexpected Neptune ring: {old.splitlines()[0]}")
        source = source.replace(old, new)
    return source


def attach(recipe, sdk, ring="npt_ring.c"):
    """Add a pinned LLVM object before the archive and retain a stock recipe."""
    manifest = sdk / "manifest.json"
    data = manifest.read_bytes()
    if manifest.resolve() != manifest or hashlib.sha256(data).hexdigest() != SDK:
        raise ValueError("Unrecognized Aether SDK")
    tools = {entry["name"]: entry["sha256"] for entry in json.loads(data)["artifacts"]}
    for name in ("aethc-core", "llvm/bin/opt", "llvm/bin/clang"):
        path = sdk / name
        if path.resolve(strict=True) != path or hashlib.sha256(path.read_bytes()).hexdigest() != tools[name]:
            raise ValueError(f"Unexpected compiler component: {name}")
    files = dict(recipe["files"])
    unit = Path(ring).with_suffix(".o").name
    link = recipe["link"].copy()
    if (Path(ring).name != ring or not ring.endswith(".c") or link.count(unit) != 1 or
            "cw_plan.o" in link or files.keys() & {"plan.h", "cw_dispatch.h", "plan.aeth"}):
        raise ValueError("Expected one unmodified Neptune ring object")
    files[ring] = splice(files[ring])
    for src, dst in (("plan.h", "plan.h"), ("dispatch.inc", "cw_dispatch.h"), ("plan.aeth", "plan.aeth")):
        files[dst] = (HERE / src).read_text(encoding="ascii")
    # 0.4.1 emits a versionless Darwin triple. Give LLVM the deployment target
    # before the single optimization pass, rather than overriding it in Clang.
    compile_plan = [
        [str(sdk / "aethc-core"), "--backend", "llvm", "--emit-llvm", "-O0",
         "plan.aeth", "-o", "plan.ll"],
        [str(sdk / "llvm/bin/opt"), "-mtriple=arm64-apple-macosx14.0.0",
         "-passes=verify", "-S", "plan.ll", "-o", "plan14.ll"],
        [str(sdk / "llvm/bin/clang"), "--no-default-config", "-mmacosx-version-min=14.0",
         "-Werror=override-module", "-O3", "-x", "ir", "plan14.ll", "-c", "-o", "cw_plan.o"],
    ]
    link.insert(link.index(unit) + 1, "cw_plan.o")
    return dict(recipe, files=files, compile=[*compile_plan, *recipe["compile"]], link=link,
                npt11=dict(abi=2, sdk=SDK, compiler=CORE, ring=ring))
