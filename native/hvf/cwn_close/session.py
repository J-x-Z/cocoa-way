#!/usr/bin/env python3
"""One owner-authorized offline CWSCENE session. No default start, install or retry."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import re
import secrets
import stat
import subprocess
import sys
import tempfile


HERE = Path(__file__).absolute().parent
ROOT = HERE.parents[2]
WINDOWS = ROOT / "tests/hvf/windows"
CONTROLLER = {
    "native/hvf/cwn_close/owner.py": "4c55b385569b54731822daff63a5735609c5fdb15a67d151326d386eae5483ff",
    "native/hvf/cwn_close/console.py": "519ed5cc302a310d9dc146b7da2476836c5a967ffa1c9e2c4c7426774d4249e9",
    "native/hvf/cwn_close/payload.py": "1de8d55ec84a6c96e1c8b5cfef30046c56db4c3b3368385053b9dbdbd36befb3",
    "native/hvf/cwn_close/board.py": "6485a961b85a9d936629b119449b80923488c90f703f8fc6bbb13fc3d72ab002",
    "native/hvf/cwn_close/audit.py": "2b197515b3dfcd064d764dbf257059c4bf7688be9550cde754d062b4ec6f44af",
    "tests/hvf/windows/lab_paths.py": "2e980641dce33da6ff28fd443539b3e5fc9caed7de8441c5c87ace56dc40d2af",
    "tests/hvf/windows/winarm_lab.py": "fcaa537b98ff92d090886d09ab25186ebefa23690dad925ef1d7ba554156a979",
    "tests/hvf/windows/toolmedia/coast.py": "d5976dd531135b90ae0de454cd638e075d3486a856ad296d40824dca8333f052",
    "tests/hvf/windows/diagnostics/__init__.py": "22b61b28e4a6ea01a66120547168bda3f90f107dd3a0ae735ff470f82ef5ba3d",
    "tests/hvf/windows/diagnostics/boot.py": "8cc43974ce303345a42b34b2ea31c310b202639c38a1abaf2114219adb21578a",
}
HELPER_SHA = "00fdab8ed9eabb0009bd8c2c20729d1af1641517d26bc0219a814e79764a4f24"
VIRGL_SHA = "f97c9801da38729a5652d0bce0323f8be2fed944d79da46ecceb00e3fe46a72e"
MVK_SHA = "e21bceade8d0638bb2bc041f3166fbd54da19fa0958d8bbaff584afd7958d542"
# The offline packager does not grant boot rights. Each approved build
# receipt fixes a complete host, VMM, OpenSSL and frame-source combination.
SOURCE_RECEIPTS = {
    "copy": "176ba224ad3b6d22a005397d4fd96a9eb942d1bd8011412604befbd6f7133ba4",
    "pair": "481dff3a4b41c8bdde1228dc30b3079e995f58311476643f3a6703ecc8143468",
}
HOST = {
    "cocoa-way-neptune-server": "ba2b371db911eadf51041e163340acedd226a5a20784127f4a38522a3c5b1024",
    "cocoa-way-neptune-sponsor.bundle": "c5a66497d87d015200cf9567c708d43ed0b50034689e6e845cb25a8a678d54db",
    "libdxmt-native.dylib": "088e417ab59cfafe60b1a91f2d243fcc7f6886eef0eec462b9d07809f6ef6f84",
    "libcw12.dylib": "faaded70381f093d76a2bb96b27c8bf67030779778b3fd9e1e08c4889b9aac05",
}


def sources():
    if not (sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode
            and not sys.flags.optimize and os.getuid() == os.geteuid() != 0):
        raise ValueError("use python3 -IBS as a non-root owner")
    if HERE != ROOT / "native/hvf/cwn_close" or HERE.resolve(strict=True) != HERE:
        raise ValueError("wrong controller root")
    seals = {}
    for name in (*CONTROLLER, "native/hvf/cwn_close/session.py"):
        path = ROOT / name
        st = path.lstat()
        if (not stat.S_ISREG(st.st_mode) or st.st_nlink != 1 or st.st_mode & 0o7022
                or st.st_uid != os.geteuid() or st.st_dev != ROOT.stat().st_dev
                or not 0 < st.st_size <= 256 << 10 or path.resolve(strict=True) != path):
            raise ValueError("unsafe controller input: " + name)
        seals[name] = sha256(path.read_bytes()).hexdigest()
        if name in CONTROLLER and seals[name] != CONTROLLER[name]:
            raise ValueError("changed controller input: " + name)
    return seals


SEALS = sources()
sys.path[:0] = [str(HERE), str(WINDOWS)]
import audit
import board
import console
import lab_paths
import owner
import payload as media
import winarm_lab as w
from winarm_lab import require as need


def runtime_search(server, commands, mvk):
    """Check the pinned server's actual dyld lookup, not a nearby unused file."""
    roots = []
    for entry in re.findall(r"^\s+path (.+) \(offset \d+\)$", commands, re.M):
        for token in ("@loader_path/", "@executable_path/"):
            if entry.startswith(token):
                entry = os.path.normpath(server.parent / entry[len(token):])
        root = Path(entry)
        need(root.is_absolute() and ".." not in root.parts, "unresolved renderer RPATH")
        roots.append(root)
    def locate(name):
        for root in roots:
            candidate = root / name
            if os.path.lexists(candidate):
                return candidate.resolve(strict=True)
        raise ValueError("missing renderer dependency: " + name)
    need(locate(mvk.name) == mvk, "renderer does not resolve the pinned MoltenVK")
    # Static virgl builds need no extra file. Never mistake the VMM's
    # independently checked client for a different dynamic dependency.
    deps = re.findall(r"^\s+name (.+) \(offset \d+\)$", commands, re.M)
    virgl = [s for s in deps if Path(s).name.startswith("libvirglrenderer")]
    if virgl:
        need(len(virgl) == 1 and virgl[0].startswith("@rpath/"), "unknown renderer dependency")
        return locate(Path(virgl[0]).name)
    return None


def source_pins(host, contents, route):
    root = host.parent.parent
    need(route in SOURCE_RECEIPTS and host.parent.name == "host" and root.parent == w.TARGET
         and re.fullmatch(r"neptune-offline-[A-Za-z0-9_-]{1,48}", root.name)
         and contents.parent.parent == w.TARGET and contents.parent.name.startswith("winarm-cwnc-"),
         "expected separately assembled offline host and source-built VMM")
    path = root / "receipt.json"
    digest = SOURCE_RECEIPTS[route]
    record = json.loads(media.raw(path, digest, limit=4096))
    need(record["boot_authorized"] is False and record["executed"] is False
         and record["extra_virgl"] is False and ("borrow_receipt" in record) == (route == "pair"),
         "wrong build profile")
    crypto = w.crypto_library()
    need(w.digest(crypto) == record["openssl"]["sha256"], "changed OpenSSL; review the new build")
    # Only use names from the exact reviewed record, never arbitrary paths
    # from the user's plan. Re-pin the binaries again at the hand-off.
    pins = {path: digest}
    for folder, section in ((host.parent, "host"), (contents, "vmm")):
        for rel, value in record[section].items():
            pins[folder / rel] = value
        for sub in {Path(name).parent for name in record[section]}:
            need(set((folder / sub).iterdir()) == {folder / k for k in record[section] if Path(k).parent == sub},
                 "unexpected files in " + str(sub))
    return pins


def binaries(host, contents, route=None):
    need(platform.system() == "Darwin" and platform.machine() == "arm64"
         and not any(k.startswith("DYLD_") for k in os.environ), "native Mac ARM64 host required")
    need(host.name == "MacOS" and (route is not None or host.parent.parent == w.TARGET),
         "expected renderer MacOS directory")
    frameworks = host.parent / "Frameworks"
    for folder in (host, frameworks, contents, contents / "Resources", contents / "Frameworks"):
        lab_paths.target_directory(folder)
    helper = contents / w.HELPER
    server = host / "cocoa-way-neptune-server"
    virgl = contents / "Frameworks/libvirglrenderer.1.dylib"
    need(contents.name == "Contents" and os.access(helper, os.X_OK) and os.access(server, os.X_OK),
         "missing executable server or helper")
    mvk = frameworks / "libMoltenVK.dylib"
    if route is not None:
        pairs = source_pins(host, contents, route)
    else:
        pairs = {helper: HELPER_SHA, contents / w.TPMS: w.PINS[w.TPMS], virgl: VIRGL_SHA, mvk: MVK_SHA}
        for name, digest in HOST.items():
            pairs[(frameworks if name.endswith(".dylib") else host) / name] = digest
    for path, digest in pairs.items():
        w.pinned(path, path.name, expected=digest)
    # The packaged 1.4.2 image must also be the one dyld will resolve.
    env = dict(PATH="/usr/bin:/bin", XCRUN_NO_CACHE="1")
    for path in (helper, virgl, contents / w.TPMS):
        subprocess.run(["/usr/bin/codesign", "--verify", "--strict", path], check=True, timeout=15, env=env)
    tools, _ = lab_paths.xcode()
    otool = tools / "otool"
    need(otool.is_file() and os.access(otool, os.X_OK), "missing Xcode otool")

    def linked(mode, path):
        return subprocess.check_output([otool, mode, path], text=True, timeout=15, env=env)

    crypto = w.crypto_library()
    need(any(s.strip().startswith(str(crypto) + " (") for s in linked("-L", contents / w.TPMS).splitlines()[1:]),
         "libtpms does not reference the selected OpenSSL installation")
    extra = runtime_search(server, linked("-l", server), mvk)
    need(route is None or extra is None, "unexpected dynamic renderer dependency")
    if extra:
        lab_paths.target_directory(extra.parent)
        w.pinned(extra, extra.name, expected=VIRGL_SHA)
        pairs[extra] = VIRGL_SHA
    return dict(server=server, library=host / "cocoa-way-neptune-sponsor.bundle",
                dxmt=frameworks / "libdxmt-native.dylib", d3d12=frameworks / "libcw12.dylib"), {
        str(path): digest for path, digest in pairs.items()}


def package(host, contents, qa, tag, base, *, test=False, route=None):
    paths, pins = binaries(host, contents, route)
    inputs = media.payload(qa, tag)
    inputs["MTEST.EXE"] = media.compile_guard(inputs, test=test)
    need(sources() == SEALS, "controller changed")
    plan = dict(schema="cw.neptune.cold.v3", base=base, tag=tag.hex(), controller=SEALS,
                host=str(host), contents=str(contents), qa=str(qa), binaries=pins,
                guard=media.GUARD, go=media.GO_VERSION, start_gate=True,
                media={name: media.pin(blob) for name, blob in inputs.items()},
                extent=[960, 540], subject=audit.NAME, network=False, source_host=route)
    return paths, inputs, plan


def save(path, value):
    with path.open("xb") as f:
        f.write(media.encode(value))
        f.flush()
        os.fsync(f.fileno())


def plan_root(token):
    need(re.fullmatch("[0-9a-f]{64}", token), "full local plan digest required")
    return w.TARGET / ("winarm-cwnc-plan-" + token[:16])


def prepare(host, contents, base, qa, *, check=False, route=None):
    need(w.external_volume()["free_bytes"] > console.FLOOR + (512 << 20), "external build reserve")
    lab_paths.target_directory(qa)
    with board.locked(base) as fd:
        before, identity = board.base98(base, fd, qa)
        _, files, plan = package(host, contents, qa, secrets.token_bytes(32), identity, test=check, route=route)
        need(board.base98(base, fd, qa) == (before, identity), "changed source")
        if check:
            with tempfile.TemporaryDirectory(dir=w.TARGET / "tmp", prefix="cw-media-") as tmp:
                info = media.stage(Path(tmp), files)
                print("checked FAT16", info["image"], "items", len(files), "no boot")
            return
        token = media.sha(media.encode(plan))
        root = plan_root(token)
        root.mkdir(mode=0o700)
        w.node(root, 0o700, directory=True)
        save(root / "plan.json", plan)
        print("Base #98 clone only, offline; verified vioser installation and temporary display change.")
        print("Owner only: D:\\QA.CMD on the reviewed desktop; separate show/deny for the native window.")
        print("Renderer:", route or "legacy copy")
        print("Application:", audit.NAME, audit.SCENE)
        print("Client:", audit.CLIENT, audit.CLIENT_SHA)
        print("Plan:", root / "plan.json")
        print("To launch this one plan: --boot", token)


def operate(run, base, fd, qa, before, plan, paths, files, out):
    host, contents = Path(plan["host"]), Path(plan["contents"])
    clone = board.Clone(run, Path(tempfile.mkdtemp(prefix="clone-", dir=run)))
    seat = None
    try:
        fresh = clone.create(base, before)
        out["initial"] = media.sha(media.encode(fresh))
        out["recording"] = media.stage(run, files)
        need(board.base98(base, fd, qa) == (before, out["before"]) and w.snapshot(clone.path) == fresh
             and sources() == SEALS and binaries(host, contents, plan["source_host"])[1] == plan["binaries"],
             "stale owner plan")
        console.foreground()
        with owner.sponsor(**paths, temporary=run) as seat:
            try:
                console.boot(run, clone.path, fd, contents / w.HELPER, seat, out)
            finally:
                out["renderer"] = seat.report
        clone.collect(fresh, out)
    finally:
        if seat is not None:
            out.update(renderer_stopped=seat.stopped, renderer_status=seat.status)
        try:
            clone.reclaim(out)
        finally:
            _, out["after"] = board.base98(base, fd, qa)
            out["source_unchanged"] = out["after"] == out["before"]
            need(out["source_unchanged"], "original board or Coast changed")

    disk = run / "coast.raw"
    board.stopped([disk])
    final = media.inspect(run, files, closed=True)
    out["after_sha256"] = final["image"]
    need(final["stamp"]["inode"] == out["recording"]["stamp"]["inode"]
         and final["image"] != out["recording"]["image"] and out["reclaimed"]
         and out["initial"] != out["final"] and out["notify_bytes"] > 0 and out["pipes_closed"],
         "unconfirmed guest or record")
    need(seat.stopped and seat.status == 0 and seat.report and out.get("approved") is True
         and not out.get("window_error") and out["candidate"]["group"] == seat.pid
         and len({out["vm_pid"], seat.pid, out["candidate"]["worker"]}) == 3,
         "unconfirmed window or renderer")
    console.verify_trace(out["actions"])
    audit.transport(media.raw(run / "engine.log", private=True, limit=w.LOG_LIMIT))
    out["assessment"] = media.assess(run, seat.report, borrow_pair=plan["source_host"] == "pair")
    need(w.digest(disk) == final["image"] and w.stamp(w.node(disk, 0o600)) == final["stamp"],
         "changed record")
    out["passed"] = True
    print("verified:", out["assessment"]["scene"])


def launch(token):
    console.foreground()
    console.require_start(w.external_volume()["free_bytes"])
    root = plan_root(token)
    w.node(root, 0o700, directory=True)
    original = media.raw(root / "plan.json", token, private=True, limit=128 << 10)
    config = json.loads(original)
    need(set(root.iterdir()) == {root / "plan.json"}, "plan already consumed")
    need(config["schema"] == "cw.neptune.cold.v3" and config["controller"] == SEALS
         and config["start_gate"] is True, "not this Start Gate controller")
    base = Path(config["base"]["path"])
    host, contents, qa = (Path(config[k]) for k in ("host", "contents", "qa"))
    lab_paths.target_directory(qa)
    with board.locked(base) as fd:
        before, identity = board.base98(base, fd, qa)
        paths, files, plan = package(host, contents, qa, bytes.fromhex(config["tag"]), identity,
                                     route=config["source_host"])
        need(media.encode(plan) == original, "changed input; prepare a new plan")
        free = w.external_volume()["free_bytes"]
        console.require_start(free)
        out = dict(plan=token, passed=False, free=free, low=free, before=identity, reclaimed=False)
        run = root / "runs/000001"
        # mkdir is the irreversible one-use claim. Never reopen a failed run.
        for path in (run.parent, run):
            path.mkdir(mode=0o700)
            w.node(path, 0o700, directory=True)
        try:
            operate(run, base, fd, qa, before, plan, paths, files, out)
        except (Exception, KeyboardInterrupt) as exc:
            out["error"] = (type(exc).__name__ + ": " + str(exc))[:240]
            raise
        finally:
            save(run / "result.json", out)
            print("private receipt:", run / "result.json", "clone reclaimed:", out["reclaimed"])


if __name__ == "__main__":
    os.umask(0o077)
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    actions = cli.add_mutually_exclusive_group(required=True)
    actions.add_argument("--check", action="store_true", help="cross-build and verify temporary media; no boot")
    actions.add_argument("--prepare", action="store_true", help="write one approval-bound plan only")
    actions.add_argument("--boot", metavar="SHA256", help="consume a plan at the owning foreground terminal")
    cli.add_argument("--host", type=Path, help="renderer MacOS directory with ../Frameworks")
    cli.add_argument("--source-host", choices=tuple(SOURCE_RECEIPTS),
                     help="use the matching pinned offline host/MacOS and require copy or borrowed pairs")
    cli.add_argument("--contents", type=Path, help="verified --start-gate helper Contents")
    cli.add_argument("--base", type=Path, help="original, closed winarm-lab03 at run 98 (read only)")
    cli.add_argument("--qa", type=Path, help="CWSCENE.EXE, CW12X.DLL, base98.json and v7/ in this target")
    args = cli.parse_args()
    inputs = args.host, args.contents, args.base, args.qa
    if args.boot is not None:
        if any(inputs) or args.source_host:
            cli.error("boot takes only the prepared plan digest")
        launch(args.boot)
    elif all(inputs):
        prepare(*inputs, check=args.check, route=args.source_host)
    else:
        cli.error("--host, --contents, --base and --qa are required")
