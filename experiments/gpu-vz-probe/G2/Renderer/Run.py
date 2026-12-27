#!/usr/bin/env python3
"""Bounded native renderer slices; queue work requires explicit --queue. Never boots a VM."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.dont_write_bytecode = True
G2 = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(G2))
from Paths import brew_prefix, worktree_root

CONTROL_HASH = "5d4b71019a12b6f16f9b6d6e008a673cf5fcc10f1c62f45a7b9f0de617fef048"
PINS = (
    ("virglrenderer", "502822354d59757c4b0e0d2c2d6b61ff1a1abd63",
     "a239e7501a48ae914d37e4628da2167b42c46c50da9510282b2bc76b0ea9fc1d"),
    ("venus-protocol", "ca19b6358d7cc491bc3e4de76f04c6700876a8fa",
     "ece298cfa49a869c61ad97ff327825f8a5e95fda15068648c50a0ee3deaa77ab"),
)


def digest(path):
    with Path(path).open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--name", required=True)
    parser.add_argument("--vk-slot", action="store_true", help="compile only the isolated host-page compute check")
    parser.add_argument("--surface-kit", type=Path, help="match the disposable vkcube VM to a local viewer kit")
    parser.add_argument("--kit-sha256", help="exact kit.json pin required with --surface-kit")
    parser.add_argument("--aether-work", type=Path, help="optional Cocoa-Way Graphics ABI 1 build tree")
    parser.add_argument("--timeline-build", action="store_true", help="instrumented thread/thread renderer, offline orbit lab only")
    parser.add_argument("--build", type=Path, required=True, help="existing Meson thread/thread build")
    parser.add_argument("--sources", type=Path, default=G2 / ".build/deps/renderer-sources-20261105.json")
    parser.add_argument("--memory", action="store_true", help="real standard Venus instance/device/memory path, no GPU queue work")
    parser.add_argument("--adapter", action="store_true", help="real native memory through default-off G2 provider/ID16 resource boundary")
    parser.add_argument("--queue", action="store_true", help="one real GPU queue/fence/readback through the adapter; coordinate GPU window first")
    parser.add_argument("--guest-wire", action="store_true", help="real standard control-queue dispatch test + compile-only isolated/default VZ Hosts, no VM/GPU queue work")
    driver = parser.add_mutually_exclusive_group()
    driver.add_argument("--kosmickrisp-build", type=Path, metavar="JOB.json",
                        help="use a private, supervised KosmicKrisp renderer build (guest-wire only)")
    driver.add_argument("--vee-mvk-build", action="store_true",
                        help="pin the Vee vee7 MoltenVK library on the stock renderer (guest-wire only)")
    parser.add_argument("--reset-native", action="store_true", help="bounded real timeline-gated native GPU split-fence test; coordinate first")
    parser.add_argument("--renderer-receipt", type=Path,
                        default=G2 / "evidence/renderer-transport4-20261105/receipt.json",
                        help="source-bound successful receipt for the unchanged prebuilt renderer")
    args = parser.parse_args(argv)
    private = args.kosmickrisp_build or args.vee_mvk_build
    if args.vk_slot and (not args.kosmickrisp_build or args.surface_kit or args.aether_work):
        parser.error("--vk-slot requires the dedicated KosmicKrisp renderer only")
    if bool(args.kit_sha256) != bool(args.surface_kit) or args.surface_kit and not args.guest_wire:
        parser.error("--surface-kit and --kit-sha256 are a pair for --guest-wire only")
    if args.timeline_build and (not args.guest_wire or private or args.aether_work):
        parser.error("timeline is a standalone guest-wire experiment")
    if private and not args.guest_wire:
        parser.error("private driver builds require --guest-wire")
    if args.aether_work and not args.guest_wire:
        parser.error("Aether presentation requires --guest-wire")
    if sum((args.memory, args.adapter, args.queue, args.guest_wire, args.reset_native)) > 1:
        parser.error("choose memory, adapter, queue or guest-wire")
    return parser, args


def main():
    parser, args = parse_args()
    adapter = args.adapter or args.queue or args.guest_wire
    worktree_root(str(G2))
    if not re.fullmatch(r"renderer-[a-zA-Z0-9-]{1,64}", args.name):
        parser.error("fresh renderer-* basename required")
    build = args.build.resolve()
    if not build.is_relative_to(G2 / ".build"):
        parser.error("renderer build must remain in G2/.build")
    vee_pins = {}
    if args.vee_mvk_build:
        from Renderer import VeeMoltenVK
        if build != G2 / ".build/renderer-native-20261105/out-thread" or digest(args.renderer_receipt) != CONTROL_HASH:
            raise SystemExit("unexpected Vee MoltenVK renderer control")
        vee_pins = VeeMoltenVK.inputs(G2)
    sources = json.loads(args.sources.read_text())
    source_entries = {s["name"]: s for s in sources["sources"]}
    for name, commit, sha in PINS:
        entry = source_entries[name]
        if entry["commit"] != commit or entry["sha256"] != sha or digest(entry["archive"]) != sha:
            raise SystemExit(f"source pin mismatch: {name}")
        for key in ("archive", "source"):
            if not Path(entry[key]).resolve().is_relative_to(G2 / ".build/deps"):
                raise SystemExit("external dependency outside the isolated GPU namespace")
    source = Path(source_entries["virglrenderer"]["source"])
    options = {o["name"]: o["value"] for o in json.loads((build / "meson-info/intro-buildoptions.json").read_text())}
    for key, wanted in {"venus": True, "vrend": False, "platforms": [], "drm-renderers": [],
                        "video": False, "tests": False, "vulkan-dload": True,
                        "render-server-mode": "thread", "render-server-worker": "thread",
                        "wrap_mode": "nodownload"}.items():
        if options.get(key) != wanted:
            raise SystemExit(f"unexpected renderer build option: {key}")
    out = G2 / ".build" / args.name
    evidence = G2 / "evidence" / args.name
    if out.exists() or evidence.exists():
        raise SystemExit("fresh output/evidence namespace required")
    os.umask(0o077)
    out.mkdir()
    evidence.mkdir()
    prefix = brew_prefix()
    env = dict(os.environ, HOME=str(out / "home"), TMPDIR=str(out / "tmp"),
               XDG_CACHE_HOME=str(out / "cache"), PYTHONDONTWRITEBYTECODE="1",
               HOMEBREW_PREFIX=str(prefix), DYLD_LIBRARY_PATH=str(prefix / "opt/molten-vk/lib"))
    for key in ("HOME", "TMPDIR", "XDG_CACHE_HOME"):
        Path(env[key]).mkdir()
    if any(key.startswith(("VK_", "MVK_", "VIRGL_", "RENDER_SERVER_")) for key in os.environ):
        raise SystemExit("unexpected inherited renderer/Vulkan override")
    if args.queue:
        env["VIRGL_LOG_LEVEL"] = "debug"
    env.pop("G2_TIMELINE", None)
    library = build / "src/libvirglrenderer.1.dylib"
    provider = prefix / "opt/molten-vk/lib/libMoltenVK.dylib"
    renderer_files = sorted((G2 / "Renderer").glob("*"))
    if not args.vee_mvk_build:
        renderer_files = [p for p in renderer_files if p.name not in {
            "VeeMoltenVK.py", "VeeMoltenVK.c", "VeeMoltenVKTests.py"}]
    paths = [*renderer_files, G2 / "Bounded.py", G2 / "ProcessCleanup.py", G2 / "Paths.py",
             args.sources.resolve(), library]
    if adapter:
        paths += [G2.parent / "G1/Core.swift", G2 / "Lifetime.swift", G2 / "BlobProvider.swift", G2 / "BlobDevice.swift"]
    if args.guest_wire:
        paths += [G2 / name for name in ("Device.swift", "Host.swift", "LabProtocol.swift", "MetalBacking.swift",
                                        "Arch/guest-run.sh", "Guest/venus-drm.c", "Guest/venus-queue.c", "Guest/venus.mk", "Guest/venus-run.sh",
                                        "Guest/venus-icd-smoke.c", "Guest/venus-icd-run.sh")]
    baseline = json.loads(args.renderer_receipt.read_text())
    if not baseline["pass"] or baseline["changed_inputs"]:
        raise SystemExit("successful source-bound renderer receipt required")
    if args.kosmickrisp_build:
        import KosmicKrisp
        if digest(args.renderer_receipt) != CONTROL_HASH:
            raise SystemExit("unexpected KosmicKrisp renderer control receipt")
        env.pop("DYLD_LIBRARY_PATH")
        env.update(KosmicKrisp.environment(G2, build, out / "cache"))
        source, private = KosmicKrisp.inputs(G2, build, source, baseline, args.kosmickrisp_build)
        paths += private
    elif args.timeline_build:
        from Timeline import Build
        source, private = Build.verify(build, args.renderer_receipt.resolve(), source)
        paths += [provider.resolve(), *private]
    else:
        if baseline["build"] != str(build):
            # Only a byte-identical clone of this receipt may be relocated.
            # Recheck the library, generated headers and build settings below.
            expected = G2 / ".build/renderer-native-20261105/out-thread"
            if build != expected or digest(args.renderer_receipt) != CONTROL_HASH:
                raise SystemExit("unexpected renderer build directory")
        if args.vee_mvk_build:
            env["DYLD_LIBRARY_PATH"] = str(VeeMoltenVK.library_dir(G2))
        else:
            paths.append(provider.resolve())
    reused = [library, build / "config.h", build / "meson-info/intro-buildoptions.json", build / "build.ninja"]
    generated = build / "subprojects/venus-protocol-1.1.3"
    paths.append(generated / "vn_protocol_driver_semaphore.h")
    used_headers = ["defines", "cs", "types", "handles", "structs", "instance", "device", "device_memory", "transport"]
    used_headers += ["buffer", "command_pool", "command_buffer", "queue", "fence"]
    reused += [generated / f"vn_protocol_driver_{name}.h" for name in used_headers]
    for path in reused:
        if (args.kosmickrisp_build or args.timeline_build) and path in (
                library, build / "meson-info/intro-buildoptions.json", build / "build.ninja"):
            continue
        reference = Path(baseline["build"]) / path.relative_to(build)
        if digest(path) != baseline["hashes"].get(str(reference)):
            raise SystemExit(f"prebuilt renderer input changed: {path}")
    paths += reused + [args.renderer_receipt.resolve()]
    aether_flags = []
    if args.aether_work:
        from AetherBuild import prepare
        linked, aether_flags = prepare(args.aether_work, out)
        paths += linked
    app_flags = []
    if args.surface_kit:
        from AppWindow import prepare
        linked, app_flags = prepare(G2, out, args.surface_kit, args.kit_sha256)
        paths += linked
    hashes = {str(p): digest(p) for p in paths if p.is_file()}
    archive = "libg2-native-vee.a" if args.vee_mvk_build else "libg2-native.a"
    vee_flags = []
    if args.vee_mvk_build:
        hashes.update(vee_pins)
        vee_flags = [f"VEE_MVK_SHA256={VeeMoltenVK.LIBRARY_SHA256}"]
    jobs = []
    test = "reset-test" if args.reset_native else "guest-wire-test" if args.guest_wire else "queue-test" if args.queue else "adapter-test" if args.adapter else "memory-test" if args.memory else "transport-test"
    jobs_to_run = [
        ("compile", 60, ["/usr/bin/make", "-C", str(G2 / "Renderer"), "-j2",
                         f"SOURCE={source}", f"RENDERER_BUILD={build}", f"OUT={out}",
                         f"TIMELINE={int(args.timeline_build)}",
                         *vee_flags, f"TEST={archive if adapter else test}"])]
    if adapter:
        module_cache = out / "module-cache"
        module_cache.mkdir()
        swift = [
            "xcrun", "swiftc", "-j", "2", "-O", "-warnings-as-errors", "-swift-version", "5",
            "-target", "arm64-apple-macos27.0", "-module-cache-path", str(module_cache)]
        common = [
            str(G2.parent / "G1/Core.swift"), str(G2 / "Lifetime.swift"),
            str(G2 / "BlobProvider.swift"), str(G2 / "BlobDevice.swift")]
        native = ["-import-objc-header", str(G2 / "Renderer/NativeMemory.h")]
        link = [
            str(out / archive), str(library),
            "-Xlinker", "-rpath", "-Xlinker", str(build / "src")]
        extras = [str(G2 / name) for name in ("Renderer/GuestBoundary.swift", "Renderer/MapBoundary.swift")] if args.guest_wire else []
        suite = "GuestWireTest.swift" if args.guest_wire else "QueueTest.swift" if args.queue else "AdapterTest.swift"
        jobs_to_run.append(("swift-compile", 110, swift + native + common +
            [str(G2 / "Renderer/BlobAdapter.swift"), *extras, str(G2 / "Renderer" / suite)] + link + ["-o", str(out / test)]))
        if args.guest_wire:
            if args.vk_slot:
                sdk = build.parent / "macOS/lib"
                slot = G2 / "Renderer"
                jobs_to_run.extend([
                    ("slot-spirv", 30, ["glslc", "-O", "--target-env=vulkan1.1", "-mfmt=c",
                                        str(slot / "Slot.comp"), "-o", str(out / "slot.spv.inc")]),
                    ("slot-vk", 30, ["xcrun", "clang", "-O2", "-std=gnu17", "-Wall", "-Wextra", "-Werror",
                                     "-I" + str(out), "-I" + str(build.parent / "virgl/include"),
                                     "-c", str(slot / "SlotVk.c"), "-o", str(out / "slot.o")])])
                app_flags += ["-D", "G2_VULKAN_SLOT", str(out / "slot.o"),
                              str(sdk / "libvulkan.1.4.370.dylib"), "-Xlinker", "-rpath", "-Xlinker", str(sdk)]
            host_sources = common + [str(G2 / name) for name in ("LabProtocol.swift", "MetalBacking.swift", "Device.swift", "Host.swift")]
            jobs_to_run.append(("default-host-compile", 110, swift + host_sources + ["-o", str(out / "g2-host-default")]))
            jobs_to_run.append(("venus-host-compile", 110, swift + native + ["-D", "G2_VENUS_LAB"] + host_sources +
                [str(G2 / name) for name in ("Renderer/BlobAdapter.swift", "Renderer/GuestBoundary.swift", "Renderer/MapBoundary.swift", "Renderer/GuestDevice.swift", "Renderer/Presentation.swift", "Renderer/SharedSlot.swift")] +
                aether_flags + app_flags + link + ["-o", str(out / "g2-host-venus")]))
            jobs_to_run.append(("boot-contract", 30, [str(out / "g2-host-default"), "--check-boot-contract"]))
    jobs_to_run.append(("reset-native" if args.reset_native else "guest-wire" if args.guest_wire else "queue" if args.queue else "adapter" if args.adapter else "memory" if args.memory else "transport", 60 if args.queue else 30, [str(out / test)]))
    for label, seconds, command in jobs_to_run:
        log = f"{args.name}-{label}.log"
        cmd = [sys.executable, "-B", str(G2 / "Bounded.py"), "--root", str(G2),
               "--seconds", str(seconds), "--log", log, "--", *command]
        result = subprocess.run(cmd, env=env, check=False)
        sidecar = G2 / "evidence" / (log + ".json")
        if not sidecar.is_file():
            raise SystemExit(f"{label}: supervisor exited {result.returncode} without a build receipt")
        jobs.append(json.loads(sidecar.read_text()))
        hashes[str(G2 / "evidence" / log)] = digest(G2 / "evidence" / log)
        hashes[str(sidecar)] = digest(sidecar)
        if result.returncode:
            break
    changed = [p for p, sha in hashes.items() if p not in vee_pins and digest(p) != sha]
    if args.vee_mvk_build:
        # Recheck the search aliases as well as the files, even after a failed job.
        try:
            VeeMoltenVK.inputs(G2)
        except (OSError, ValueError) as error:
            print(error, file=sys.stderr)
            changed.append(str(VeeMoltenVK.library_dir(G2).parent))
    binary = out / test
    binaries = {name: digest(out / name) for name in (test, "g2-host-default", "g2-host-venus") if (out / name).is_file()}
    scope = ("real timeline-gated native GPU split-fence/retention test; no VZ reset or Guest execution" if args.reset_native else "real standard ID16 control-queue to renderer test and VZ Host compilation only; no VM or Linux Guest execution"
             if args.guest_wire else "one real standard Venus GPU fill/queue/fence/readback through G2 host adapter; no VZ or Guest"
             if args.queue else "real native Vulkan allocation through G2 provider/ID16 host resource dispatch; no queue submission, VZ or Guest"
             if args.adapter else "real standard Venus native instance/device/memory/export; no queue submission or Guest"
             if args.memory else "real native renderer CPU transport; no Vulkan instance/device/GPU/Guest")
    receipt = {"scope": scope,
               "vk_slot": args.vk_slot,
               "timeline": args.timeline_build,
               "aether_present": bool(aether_flags),
               "kosmickrisp": bool(args.kosmickrisp_build),
               "surface_kit": str(args.surface_kit.absolute()) if args.surface_kit else None,
               "reused_renderer_receipt": str(args.renderer_receipt.resolve()),
               "pins": sources, "build": str(build), "hashes": hashes, "changed_inputs": changed,
               "binary_sha256": digest(binary) if binary.exists() else None, "jobs": jobs,
               "binaries": binaries,
               "pass": not changed and len(jobs) == len(jobs_to_run) and all(
                   j["returncode"] == 0 and not j["supervisor_failure"] for j in jobs)}
    if args.vee_mvk_build:
        wire_log = G2 / "evidence" / f"{args.name}-guest-wire.log"
        loaded = wire_log.is_file() and VeeMoltenVK.loaded(wire_log.read_text(errors="replace"))
        receipt.update(vee_mvk=True, vee_mvk_loaded=loaded)
        receipt["pass"] = receipt["pass"] and loaded
    with (evidence / "receipt.json").open("x") as output:
        json.dump(receipt, output, indent=2)
    print(json.dumps({"receipt": str(evidence / "receipt.json"), "pass": receipt["pass"]}))
    return 0 if receipt["pass"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
