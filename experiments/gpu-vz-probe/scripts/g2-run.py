#!/usr/bin/env python3
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "G2"))
from Paths import brew_prefix, checked, clone_record, lab_paths, operation_lock, stopped, volume, worktree_root
from Games.fex.kit import files as fex_files, PROFILES

parser = argparse.ArgumentParser()
parser.add_argument("--aether-present", action="store_true")
parser.add_argument("--allow-boot", action="store_true", required=True)
parser.add_argument("--allow-app-test", action="store_true", help="accept the disposable Arch viewer offer once")
parser.add_argument("--allow-game-test", action="store_true", help="run the pinned offline LibreQuake check")
parser.add_argument("--allow-dmabuf-test", action="store_true", help="probe guest-local PRIME and Vulkan external memory")
parser.add_argument("--allow-vk-slot", action="store_true", help="allow a Vulkan write to the dedicated slot")
parser.add_argument("--allow-fex-vk", choices=PROFILES, help="explicit offline x86-64 Vulkan opt-in")
parser.add_argument("--root", required=True)
parser.add_argument("--kernel", required=True)
parser.add_argument("--initrd", required=True)
parser.add_argument("--name", required=True)
profile = parser.add_mutually_exclusive_group()
profile.add_argument("--metal-lab", action="store_true")
profile.add_argument("--venus-lab", action="store_true")
profile.add_argument("--venus-icd-lab", action="store_true")
profile.add_argument("--venus-graphics-lab", action="store_true")
profile.add_argument("--venus-reset-lab", action="store_true")
profile.add_argument("--venus-fault-lab", action="store_true")
parser.add_argument("--venus-readiness", help="source-bound staged Host receipt under this G2/evidence")
parser.add_argument("--timeline", choices=("backoff", "signal"), help="private 720p orbit fence comparison")
parser.add_argument("--namespace", help="fresh metal-vz- basename, only with an explicit lab profile")
args = parser.parse_args()
reset = args.venus_reset_lab or args.venus_fault_lab
stock_icd = args.venus_icd_lab or args.venus_graphics_lab
venus = args.venus_lab or stock_icd or reset
if args.venus_readiness and not venus:
    parser.error("--venus-readiness requires an explicit Venus profile")
if (stock_icd or reset) and not (args.namespace and args.venus_readiness):
    parser.error("this Venus profile requires a fresh namespace and explicit source-bound readiness")
if args.venus_graphics_lab != bool(args.namespace and args.namespace.startswith("metal-vz-graphics-")):
    parser.error("metal-vz-graphics-* is reserved for --venus-graphics-lab")
presentation = bool(args.namespace and args.namespace.startswith("metal-vz-graphics-present-"))
benchmark = bool(args.namespace and args.namespace.startswith(
    ("metal-vz-graphics-present-bench-", "metal-vz-graphics-offscreen-bench-")))
orbit = bool(args.namespace and args.namespace.startswith("metal-vz-graphics-offscreen-bench-orbit-"))
if args.timeline and not orbit:
    parser.error("--timeline is restricted to the indexed offscreen lab")
if orbit and not re.fullmatch(r"metal-vz-graphics-offscreen-bench-orbit-[0-9]{3}-720", args.namespace):
    parser.error("the indexed scene requires its dedicated 720p offscreen namespace")
wsi = bool(args.namespace and args.namespace.startswith("metal-vz-graphics-wsi-"))
app_window = bool(args.namespace and args.namespace.startswith("metal-vz-graphics-app-"))
game = bool(app_window and re.fullmatch(r"metal-vz-graphics-app-play-(rx-|one-|two-)?[0-9]{3}", args.namespace))
if game != args.allow_game_test:
    parser.error("game profiles require the exact play namespace and --allow-game-test")
if app_window != args.allow_app_test or (
        app_window and not game and not re.fullmatch("metal-vz-graphics-app-(slot-)?(hd-|keys-hd-|trace-keys-hd-|pace-keys-hd-)?[0-9]{3}", args.namespace)):
    parser.error("--allow-app-test and a numbered, isolated app namespace are both required")
zink = bool(args.namespace and args.namespace.startswith("metal-vz-graphics-zink-"))
dmabuf = bool(re.fullmatch(r"metal-vz-graphics-dmabuf-[0-9]{3}", args.namespace or ""))
slot = bool(re.fullmatch(r"metal-vz-graphics-dmabuf-slot-[0-9]{3}", args.namespace or ""))
if args.allow_vk_slot and not slot:
    parser.error("--allow-vk-slot requires a DMA-BUF slot trial")
if ((dmabuf or slot) != args.allow_dmabuf_test or (args.allow_dmabuf_test and not args.venus_graphics_lab)
        or (args.namespace or "").startswith("metal-vz-graphics-dmabuf-") != (dmabuf or slot)):
    parser.error("DMA-BUF needs --venus-graphics-lab, --allow-dmabuf-test and a numbered DMA-BUF namespace")
fex_vk = re.fullmatch(r"metal-vz-graphics-fex-(" + "|".join(PROFILES) + r")-[0-9]{3}", args.namespace or "")
if ((args.namespace or "").startswith("metal-vz-graphics-fex-") != bool(fex_vk) or
        (fex_vk[1] if fex_vk else None) != args.allow_fex_vk):
    parser.error("expected a numbered, matching --allow-fex-vk profile")
if zink and not re.fullmatch(r"metal-vz-graphics-zink-(?:ra(?:128|512)-)?[0-9]{3}", args.namespace):
    parser.error("expected a numbered offscreen Zink lab")
wayland = bool(args.namespace and args.namespace.startswith(
    ("metal-vz-graphics-wayland-", "metal-vz-graphics-present-wl-")))
if wayland and presentation and not re.fullmatch(r"metal-vz-graphics-present-wl-([ritsap]-)?[0-9]{1,3}-(720|hd)", args.namespace):
    parser.error("bridged Wayland requires a numbered -720 or -hd window")
if not re.fullmatch(r"run[0-9]{1,3}", args.name): parser.error("owned run name required")
os.umask(0o077)
root = worktree_root(args.root)
kernel, initrd = checked(args.kernel), checked(args.initrd)
lab = args.metal_lab or venus
build, evidence = lab_paths(root, metal=lab, namespace=args.namespace)
executable = build / ("CocoaWayGPULab.app/Contents/MacOS/g2-host" if presentation else "g2-host")
environment = dict(os.environ)
environment.pop("G2_TIMELINE", None)
if args.timeline:
    environment["G2_TIMELINE"] = args.timeline
environment.pop("G2_AETHER_PRESENT", None)
if args.aether_present:
    if not (presentation and wayland and re.fullmatch(r"metal-vz-graphics-present-wl-p-0\d\d-hd", args.namespace)):
        parser.error("Aether presentation requires a paced 1080p stress workload")
    environment["G2_AETHER_PRESENT"] = "1"
if lab:
    for name in ["home", "tmp", "cache"]:
        (build / name).mkdir(mode=0o700, exist_ok=True)
        checked(build / name, directory=True)
    environment.update(HOME=str(build / "home"), TMPDIR=str(build / "tmp") + "/",
                       XDG_CACHE_HOME=str(build / "cache"))
sources = ["G1/Core.swift", "G2/Lifetime.swift", "G2/LabProtocol.swift", "G2/MetalBacking.swift",
           "G2/BlobProvider.swift", "G2/BlobDevice.swift", "G2/Device.swift", "G2/Host.swift",
           "G2/Guest/g2_shared62.c", "G2/Guest/Makefile", "G2/Guest/gpu-contract.c",
           "G2/Arch/guest-run.sh", "G2/Paths.py", "G2/Bounded.py", "G2/ProcessCleanup.py", "G2/Check.py", "G2/MetalCheck.py", "G2/MetalVMCheck.py", "entitlements.plist",
           "scripts/g2-build.sh", "scripts/g2-prepare.py", "scripts/g2-run.py", "scripts/g2-inspect.py",
           str(executable), str(evidence / "clone.json"), str(kernel), str(initrd)]
vee_env = {}
if venus:
    from VenusGraphicsReceipt import provider_environment, vee_sources
    if any(key.startswith(("VK_", "MVK_", "VIRGL_", "RENDER_SERVER_")) for key in os.environ):
        raise SystemExit("unexpected inherited renderer/Vulkan override")
    # The pinned renderer dlopens libMoltenVK on first context/blob use.
    # Keep the same owned-process loader path as Renderer/Run.py, not host settings.
    environment["DYLD_LIBRARY_PATH"] = str(brew_prefix() / "opt/molten-vk/lib")
    readiness = checked(args.venus_readiness or root / "evidence/venus-guest-readiness-20261105.json")
    if not readiness.is_relative_to(root / "evidence"):
        raise SystemExit("Venus readiness must remain in owned G2 evidence")
    ready = json.loads(readiness.read_text())
    if bool(ready.get("presentation")) != presentation:
        raise SystemExit("native window labs require an explicitly staged presentation bundle")
    if bool(ready.get("benchmark")) != benchmark:
        raise SystemExit("benchmark labs require matching staged shader binaries")
    if ready.get("orbit", False) is not orbit:
        raise SystemExit("indexed and fullscreen benchmark inputs cannot be mixed")
    if bool(ready.get("full_hd")) != ((benchmark or wayland) and args.namespace.endswith("-hd")):
        raise SystemExit("full HD requires matching staged assets and a lab name ending in -hd")
    if bool(ready.get("wsi")) != wsi:
        raise SystemExit("headless WSI labs require an explicitly staged WSI workload")
    if bool(ready.get("zink")) != zink:
        raise SystemExit("Zink labs require the matching EGL workload")
    if ready.get("dmabuf", False) is not dmabuf or ready.get("dmabuf_slot", False) is not slot:
        raise SystemExit("DMA-BUF and its bound stage must match")
    if ready.get("fex_vk") != args.allow_fex_vk:
        raise SystemExit("the FEX Vulkan route differs from its bound stage")
    if bool(ready.get("wayland")) != wayland:
        raise SystemExit("Wayland labs require an explicitly staged xdg-shell workload")
    host = checked(ready.get("signed_host", root / ".build/venus-host-signed1-20261105/g2-host"))
    if not host.is_relative_to(root / ".build"):
        raise SystemExit("signed Venus Host must remain in owned G2 build")
    for path in (host, checked(executable)):
        if hashlib.sha256(path.read_bytes()).hexdigest() != ready["artifacts_sha256"][str(host)]:
            raise SystemExit("signed Venus Host differs from staged receipt")
    if presentation:
        bundle = executable.parents[2]
        subprocess.run(["/usr/bin/codesign", "--verify", "--strict", str(bundle)], check=True, timeout=10)
        for name in ("Contents/Info.plist", "Contents/_CodeSignature/CodeResources"):
            candidate = checked(bundle / name)
            if hashlib.sha256(candidate.read_bytes()).hexdigest() != ready["artifacts_sha256"][str(host.parents[2] / name)]:
                raise SystemExit("staged bundle metadata differs: " + name)
            sources.append(str(candidate))
    compile_receipt = checked(ready["guest_control_and_compile_receipt"])
    compiled = json.loads(compile_receipt.read_text())
    if bool(ready.get("app_window")) != app_window or bool(compiled.get("surface_kit")) != app_window:
        raise SystemExit("the CWT1 viewer and both host receipts must match")
    if (compiled.get("vk_slot", False) is not args.allow_vk_slot or
            ready.get("vk_slot", False) is not args.allow_vk_slot or
            (args.allow_vk_slot and not compiled.get("kosmickrisp"))):
        raise SystemExit("Vulkan slot experiment must match the pinned build, stage and explicit opt-in")
    if bool(ready.get("game_sha256")) != game:
        raise SystemExit("the stage must be pinned for this game profile")
    if bool(args.timeline) != bool(compiled.get("timeline")):
        raise SystemExit("timeline mode and instrumented renderer must match")
    if not compiled["pass"] or compiled["changed_inputs"]:
        raise SystemExit("successful source-bound Venus build receipt required")
    try:
        vee_env = provider_environment(root, compiled, args.allow_fex_vk, ready=ready)
    except (ValueError, OSError) as error:
        raise SystemExit(str(error)) from error
    vee_inputs = set()
    if vee_env:
        if not args.venus_graphics_lab or not compile_receipt.is_relative_to(root / "evidence"):
            raise SystemExit("Vee MoltenVK requires an owned graphics lab receipt")
        validator = checked(root / "VenusGraphicsReceipt.py")
        for path in (compile_receipt, validator):
            if ready["artifacts_sha256"].get(str(path)) != hashlib.sha256(path.read_bytes()).hexdigest():
                raise SystemExit("unbound Vee MoltenVK stage input: " + str(path))
        environment.update(vee_env)
        vee_inputs = vee_sources(root)
        sources.append(str(validator))
    elif compiled.get("kosmickrisp"):
        if not args.venus_graphics_lab:
            raise SystemExit("KosmicKrisp requires the isolated graphics lab")
        import KosmicKrisp
        environment.pop("DYLD_LIBRARY_PATH")
        environment.update(KosmicKrisp.environment(root, Path(compiled["build"]), build / "cache"))
    if args.aether_present and not compiled.get("aether_present"):
        raise SystemExit("staged Host lacks the pinned Aether presenter")
    # Do not treat a stale binary as the current Swift/C provider implementation.
    for name, expected in compiled["hashes"].items():
        path = Path(name)
        if name in vee_inputs or path.suffix in {".swift", ".c", ".h", ".sh", ".dylib", ".a", ".metal", ".modulemap"} or (
                compiled.get("kosmickrisp") and path.suffix in {".m", ".patch", ".py", ".json", ".comp"}) or (
                compiled.get("timeline") and path.suffix in {".inc", ".py", ".json", ".ninja"}):
            if hashlib.sha256(checked(path).read_bytes()).hexdigest() != expected:
                raise SystemExit("Venus build input changed: " + name)
            sources.append(name)
    if args.venus_lab or reset:
        stage = checked(ready["guest_stage"], directory=True) if reset else root / ".build/venus-guest-stage"
        if not stage.is_relative_to(root / ".build") or reset and not re.fullmatch(r"venus-reset-stage[0-9]{1,3}", stage.name):
            raise SystemExit("owned reset stage required")
        staged = json.loads(checked(stage / "receipt.json").read_text())
        for name, expected in staged["source_sha256"].items():
            path = checked(root / name)
            if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
                raise SystemExit("staged Guest source changed: " + name)
            sources.append(str(path))
        if hashlib.sha256(checked(stage / "venus-queue.aarch64").read_bytes()).hexdigest() != staged["binary_sha256"]:
            raise SystemExit("staged Linux ELF changed")
        sources += [str(stage / name) for name in ("receipt.json", "venus-queue.aarch64", "binary.sha256", "sources.sha256")]
    sources += [str(readiness), str(compile_receipt), "G2/Renderer/GuestBoundary.swift",
                "G2/Renderer/GuestDevice.swift", "G2/Renderer/BlobAdapter.swift",
                "G2/Renderer/Shim.c", "G2/Renderer/Shim.h", "G2/Guest/venus-run.sh",
                "G2/VenusVMCheck.py"]
    if stock_icd:
        sources += ["G2/Guest/venus-icd-smoke.c", "G2/Guest/venus-icd-run.sh", "G2/VenusICDCheck.py"]
    if args.venus_graphics_lab:
        sources += ["G2/Renderer/Presentation.swift"]
        graphics_inputs = ["Guest/venus-graphics.c", "Guest/venus-graphics.vert", "Guest/venus-graphics.frag",
                           "Guest/venus-graphics-run.sh", "Guest/venus-present.h"]
        if wsi:
            graphics_inputs.append("Guest/venus-wsi-smoke.c")
        if zink:
            graphics_inputs.extend(("Guest/zink.c", "Guest/zink-caps.c"))
        if dmabuf:
            graphics_inputs.extend(("Guest/dmabuf-caps.c", "Guest/dmabuf-caps.sh"))
        if slot:
            graphics_inputs.extend(("Guest/dmabuf-slot.c", "Guest/dmabuf-slot.sh"))
            sources.append("G2/Renderer/SharedSlot.swift")
        if fex_vk:
            graphics_inputs.extend(fex_files(root, args.allow_fex_vk))
        if game:
            from Games.kit import files
            graphics_inputs.extend(files(root, ready["game_sha256"]))
        elif app_window:
            graphics_inputs.append("Guest/app-window.sh")
            if "-trace-keys-" in args.namespace or "-pace-keys-" in args.namespace:
                graphics_inputs.append("Guest/venus-pacing.c")
            if "-slot-" in args.namespace:
                kit_meta = checked(Path(compiled["surface_kit"]) / "kit.json")
                if json.loads(kit_meta.read_text()).get("app_slot") != "CWT1_SLOT1":
                    raise SystemExit("the slot experiment needs a matched CWT1_SLOT1 kit")
                graphics_inputs.append("Guest/app-slot.c")
        if wayland:
            graphics_inputs.append("Guest/venus-wayland.c")
            if re.search(r"-wl-[ap]-", args.namespace):
                graphics_inputs.append("Guest/venus-pacing.c")
        sources += [f"G2/{name}" for name in graphics_inputs] + ["G2/VenusGraphicsCheck.py"]
        for name in graphics_inputs + ["Guest/venus-icd-run.sh", "VenusGraphicsCheck.py"]:
            path = checked(root / name)
            if hashlib.sha256(path.read_bytes()).hexdigest() != ready["artifacts_sha256"].get(str(path)):
                raise SystemExit("workload missing from source-bound readiness: " + name)
    if reset:
        sources += ["G2/Guest/venus-reset-run.sh", "G2/VenusResetCheck.py"]
    if args.venus_fault_lab: sources += ["G2/VenusFaultCheck.py"]
with operation_lock(root):
    receipt = clone_record(root, pristine=True, metal=lab, namespace=args.namespace)
    if volume(root)["uuid"] != receipt["volume"]["uuid"]:
        raise SystemExit("clone volume changed")
    disk = build / "root.ext4"
    for path in [disk, Path(receipt["source"])]:
        stopped(path)
    if stock_icd or reset:
        preclone = json.loads(checked(evidence / "preclone.json").read_text())
        required = dict(ready["artifacts_sha256"])
        required[str(readiness)] = hashlib.sha256(readiness.read_bytes()).hexdigest()
        if preclone["runtime_sha256"] != required:
            raise SystemExit("ICD source hashes were not bound before cloning")
        for name, expected in required.items():
            if hashlib.sha256(checked(name).read_bytes()).hexdigest() != expected:
                raise SystemExit("ICD runtime changed after clone: " + name)
    # One boot per clone, including failed attempts: never reuse a mutated disk.
    with build.joinpath("boot-attempt.json").open("x") as output:
        json.dump({"run": args.name, "disk": str(disk),
                   **({"vee_mvk_readiness": str(readiness)} if vee_env else {}),
                   "profile": "venus-presentation" if presentation else "venus-wayland" if wayland else "venus-headless-wsi" if wsi else "venus-graphics" if args.venus_graphics_lab else "venus-fault" if args.venus_fault_lab else "venus-reset" if args.venus_reset_lab else "venus-icd" if args.venus_icd_lab else "venus" if args.venus_lab else "metal" if args.metal_lab else "default",
                   "owned_environment": {key: environment[key] for key in
                       ("HOME", "TMPDIR", "XDG_CACHE_HOME", "DYLD_LIBRARY_PATH",
                        "VK_DRIVER_FILES", "VK_LOADER_LAYERS_DISABLE", "MESA_SHADER_CACHE_DIR",
                        "MESA_SHADER_CACHE_MAX_SIZE", "G2_AETHER_PRESENT", "G2_TIMELINE") if key in environment}}, output)
    sources.append(receipt["source_closeout"])
    manifest = {name: hashlib.sha256(checked(root.parent / name).read_bytes()).hexdigest() for name in sources}
    if stock_icd:
        guest_inputs = ["Guest/venus-icd-smoke.c", "Guest/venus-icd-run.sh", "Arch/guest-run.sh"]
        if args.venus_graphics_lab:
            guest_inputs += graphics_inputs
        if app_window:
            kit = checked(compiled["surface_kit"], directory=True)
            for name in ("cocoa-way-viewer", "cocoa-way-bridge"):
                source = checked(kit / name)
                dest = build / name
                if not 512 <= source.stat().st_size <= 32 << 20:
                    raise SystemExit("invalid kit asset size")
                payload = source.read_bytes()
                digest = hashlib.sha256(payload).hexdigest()
                if digest != required[str(source)] or digest != compiled["hashes"][str(source)]:
                    raise SystemExit("the kit changed after binding")
                with dest.open("xb") as output:
                    output.write(payload)
                dest.chmod(0o500)
                manifest[str(dest)] = digest
                if name == "cocoa-way-bridge":
                    guest_inputs.append(str(dest.relative_to(root)))
                else:
                    subprocess.run(["/usr/bin/codesign", "--verify", "--strict", dest], check=True, timeout=10)
        if benchmark or wayland:
            assets = ["xdg-shell.xml"] if wayland else ["vert.spv", "frag.spv"]
            if orbit:
                assets.extend(["orbit.c", "orbit.h"])
            for filename in assets:
                source = checked((host.parents[3] if presentation else host.parent) / filename)
                target = build / filename
                payload = source.read_bytes()
                limit = 65536 if wayland or filename in ("orbit.c", "orbit.h") else 8192
                if (not 20 <= len(payload) <= limit
                        or hashlib.sha256(payload).hexdigest() != required[str(source)]):
                    raise SystemExit("invalid graphics lab asset: " + filename)
                with target.open("xb") as output:
                    output.write(payload)
                manifest[str(target)] = required[str(source)]
                guest_inputs.append(str(target.relative_to(root)))
        with build.joinpath("icd-inputs.sha256").open("x") as output:
            for name in guest_inputs:
                output.write(hashlib.sha256(checked(root / name).read_bytes()).hexdigest() + "  " + name + "\n")
        path = str(build / "icd-inputs.sha256")
        manifest[path] = hashlib.sha256(checked(path).read_bytes()).hexdigest()
    if reset:
        with build.joinpath("reset-stage.txt").open("x") as output: output.write(stage.name + "\n")
        path = str(build / "reset-stage.txt")
        manifest[path] = hashlib.sha256(checked(path).read_bytes()).hexdigest()
    with evidence.joinpath(f"{args.name}.sources.json").open("x") as output:
        json.dump(manifest, output, indent=2)
    command = [str(executable), "--allow-boot", "--root", str(root),
               "--image", str(disk), "--kernel", str(kernel), "--initrd", str(initrd)]
    if args.metal_lab: command.append("--metal-lab")
    if args.venus_lab: command.append("--venus-lab")
    if stock_icd: command.append("--venus-graphics-lab" if args.venus_graphics_lab else "--venus-icd-lab")
    if args.venus_reset_lab: command.append("--venus-reset-lab")
    if args.venus_fault_lab: command.append("--venus-fault-lab")
    if args.namespace: command += ["--namespace", args.namespace]
    result = subprocess.run([sys.executable, str(root / "Bounded.py"), "--root", str(root),
                             "--seconds", "180", "--log", args.name + ".log", "--", *command],
                            cwd=root.parent, env=environment, timeout=185)
    stopped(disk)
    clone_record(root, metal=lab, namespace=args.namespace)
raise SystemExit(result.returncode)
