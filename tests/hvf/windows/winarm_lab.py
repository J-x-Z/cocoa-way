"""Offline BridgeVM probe with a private, persistent board. Not an installer driver."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager, ExitStack
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import socket
import stat
import struct
import subprocess
import tempfile
from threading import Event
import time
import uuid


import lab_paths
from lab_paths import TARGET, VOLUME, external_volume
BRIDGE = TARGET / "references/bridgevm"
CODE = BRIDGE / "crates/bridgevm-hvf/firmware/edk2-aarch64-secure-code.fd"
POLICY = (BRIDGE / "apps/macos/Sources/BridgeVMControl/Resources"
          / "secureboot-microsoft-windows-transition-aarch64-v1.6.5.json")
HELPER = "Resources/bridge-hvf"
TPMS = "Frameworks/libtpms.0.dylib"
REV = "e505c35acb14c782d678617199ea2156289d93dd"
OPTIMIZED_HELPER = "1e52efb5c033b5ed065f989d33e56dd358c6ba5ee9d11f22424ef2571b2a63ca"
INTERACTIVE_HELPER = "27d8659df3490ff4e0657bbdf4ea4b40f06350a497fd7bd6ffe651aaf5eef6c5"
NOTIFY_HELPER = "bbc097eafe60eaf3e752a660c0356a831bd39ae908e2505238469c737ce8f1cf"
PINS = {
    HELPER: "efaedb77b8b5a78721c1bfe332165a0211e7a7c01c783e3dbadcbb1353a0e233",
    TPMS: "fab1c31e79fb1a658eb1fcc4a1b54ca3fc2a894751f5cc84a704a3d56c6c38dc",
    "code.fd": "241ce0117723bf30008e83ce1329528c3486398ce6256d943cd1300defffd8ff",
    "template": "b3b855c5a80310168051164986855692d1bdb06e67619856177965cd87c6774f",
    "policy": "bf112b43c1d5082733e277ec4c6020a6716e95a8d97f69554d06bf75fcd23cae",
    "installer": "d81048c2725cc4d713f8212f3b185950e88605ce66107a0114b88e52ac7b6feb",
}
# A removable disk is not part of the persistent board identity.
COAST_PINS = {
    "coast16": "6d42410271d967743850e14cbe7b3b4e2ca2e68a8c62e32f1ebcb5cb44b083de",
    "coast32": "83e4152dbba90039d494a919a716f0e83ed4e8b467c29683a9305a2864df48ea",
}
DISK_BYTES = 64 << 30
VARS_BYTES = 64 << 20
MEDIA_BYTES = 6805258240
LOG_LIMIT = 32 << 20
KIND = "cw-winarm-persistent-v1"
NOFOLLOW = getattr(os, "O_NOFOLLOW_ANY", os.O_NOFOLLOW)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def template():
    return lab_paths.installed(lab_paths.brew(), "share/qemu/edk2-arm-vars.fd")


def crypto_library():
    return lab_paths.installed(lab_paths.brew(), "opt/openssl@4/lib/libcrypto.4.dylib")


def node(path, mode=None, directory=False):
    s = path.lstat()
    require(path.is_relative_to(TARGET) and path.resolve(strict=True) == path
            and s.st_dev == TARGET.stat().st_dev and s.st_uid == os.geteuid()
            and (stat.S_ISDIR(s.st_mode) if directory else stat.S_ISREG(s.st_mode) and s.st_nlink == 1)
            and (stat.S_IMODE(s.st_mode) == mode if mode else not s.st_mode & 0o022),
            f"unsafe path, link, owner or mode: {path}")
    return s


def lab_path(lab):
    require(lab.parent == TARGET and re.fullmatch(r"winarm-[A-Za-z0-9][A-Za-z0-9_-]{0,47}", lab.name),
            "use an absolute, direct target/winarm-NAME path")


def stamp(s):
    return dict(inode=s.st_ino, size=s.st_size, mtime_ns=s.st_mtime_ns, ctime_ns=s.st_ctime_ns)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as src:
        for chunk in iter(lambda: src.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def pinned(path, name, size=None, *, expected=None):
    expected = PINS[name] if expected is None else expected
    before = path.stat() if name == "template" else node(path)
    require(stat.S_ISREG(before.st_mode) and
            (before.st_size == size if size else 0 < before.st_size <= 32 << 20),
            f"unexpected size: {path}")
    require(digest(path) == expected and stamp(before) == stamp(path.stat()),
            f"changed or unrecognized {name}: {path}")
    return dict(stamp(before), sha256=expected)


def installer_identity(path):
    require(path == TARGET / "ms-win11-setup.raw", "only the pinned external installer is allowed")
    return pinned(path, "installer", MEDIA_BYTES)


def coast_identity(path):
    require(path == TARGET / "winarm-coast-tools-qa/coast.raw", "not the lab Coast disk")
    size = node(path, 0o400).st_size
    require(size in (16 << 20, 32 << 20), "unexpected Coast disk size")
    name = f"coast{size >> 20}"
    return pinned(path, name, size, expected=COAST_PINS[name])


def check_runtime(bundle, code, pins=None):
    pins = PINS if pins is None else pins
    require(pins in (PINS, {**PINS, HELPER: OPTIMIZED_HELPER}, {**PINS, HELPER: INTERACTIVE_HELPER},
                     {**PINS, HELPER: NOTIFY_HELPER}),
            "unknown runtime pin set")
    require(platform.system() == "Darwin" and platform.machine() == "arm64"
            and subprocess.check_output(["/usr/sbin/sysctl", "-n", "kern.hv_support"],
                                        timeout=5).strip() == b"1", "native arm64 HVF required")
    require(bundle.name == "Contents" and os.access(bundle / HELPER, os.X_OK),
            "expected a runnable Contents bundle")
    node(bundle, directory=True)
    crypto = crypto_library()
    for name in (HELPER, TPMS):
        pinned(bundle / name, name, expected=pins[name])
        subprocess.run(["/usr/bin/codesign", "--verify", "--strict", bundle / name],
                       check=True, timeout=60)
    # The pinned libtpms has an absolute install name. A different prefix is not a substitute.
    links = subprocess.check_output(["/usr/bin/otool", "-L", bundle / TPMS], text=True,
                                    env={"PATH": "/usr/bin:/bin", "XCRUN_NO_CACHE": "1"}, timeout=15)
    require(any(row.strip().startswith(str(crypto) + " (") for row in links.splitlines()[1:]),
            "libtpms does not reference the selected OpenSSL installation")
    pinned(code, "code.fd")


def policy_records(data):
    # HvfSecureBootProvisioner / HvfWindowsBootSeed.authVariable, only on the
    # pinned pristine ArmVirt template. Never merge with an existing varstore.
    require(hashlib.sha256(data).hexdigest() == PINS["policy"], "unexpected Secure Boot policy")
    policy = json.loads(data)
    entries = policy["variables"]
    require(policy["firmware"]["sha256"] == PINS["code.fd"]
            and [v["name"] for v in entries] == ["dbx", "db", "KEK", "PK"],
            "incompatible firmware or Secure Boot policy")
    records = bytearray()
    for item in entries:
        value = base64.b64decode(item["payloadBase64"], validate=True)
        require(item["attributes"] == 0x27 and hashlib.sha256(value).hexdigest() == item["sha256"],
                "invalid authenticated variable")
        name = (item["name"] + "\0").encode("utf-16le")
        records += struct.pack("<HBBI28xII16s", 0x55aa, 0x3f, 0, 0x27, len(name), len(value),
                               uuid.UUID(item["vendorGuid"]).bytes_le)
        records += name + value
        records += b"\xff" * (-len(records) % 4)
    return records


def preflight(bundle):
    pins = PINS
    if node(bundle / HELPER).st_size <= 32 << 20 and digest(bundle / HELPER) == OPTIMIZED_HELPER:
        pins = {**PINS, HELPER: OPTIMIZED_HELPER}
    check_runtime(bundle, CODE, pins)
    pinned(template(), "template", VARS_BYTES)
    pinned(POLICY, "policy")
    policy_records(POLICY.read_bytes())
    return dict(revision=REV, pins=pins, secure_boot_enabled=None, tpm_guest_verified=False,
                host_only=True, disk_bytes=DISK_BYTES)


def seed_vars(path, records, *, opener=None):
    # Pinned 0x48-byte FV header and 28-byte variable-store header.
    with open(path, "r+b", opener=opener) as out:
        out.seek(0x64)
        require(0 < len(records) <= 0x40000 - 0x64 and out.read(len(records)) == b"\xff" * len(records),
                "not an empty template")
        out.seek(0x64)
        out.write(records)
        out.flush()
        os.fsync(out.fileno())
        out.seek(0x64)
        require(out.read(len(records)) == records, "Secure Boot policy write did not persist")


def write_json(path, data, *, opener=None):
    with open(path, "x", encoding="utf-8", opener=opener) as out:
        os.fchmod(out.fileno(), 0o600)
        json.dump(data, out, indent=2)
        out.write("\n")
        out.flush()
        os.fsync(out.fileno())


def read_json(path):
    require(node(path, 0o600).st_size <= 65536, "oversized lab receipt")
    data = json.loads(path.read_bytes())
    require(isinstance(data, dict), "invalid lab receipt")
    return data


@contextmanager
def locked(lab):
    lab_path(lab)
    node(lab, 0o700, directory=True)
    path = lab / ".lock"
    expected = node(path, 0o600)
    fd = os.open(path, os.O_RDWR | NOFOLLOW | os.O_NONBLOCK)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        require(os.path.samestat(expected, os.fstat(fd)) and os.path.samestat(expected, node(path, 0o600)),
                "lock changed")
        yield fd
    finally:
        os.close(fd)


def snapshot(lab):
    disk = node(lab / "system.raw", 0o600)
    variables = node(lab / "vars.fd", 0o600)
    require(disk.st_size == DISK_BYTES and variables.st_size == VARS_BYTES, "wrong disk or flash size")
    state_dir = lab / "tpm"
    tpm_dir = node(state_dir, 0o700, directory=True)
    tpm = {}
    for item in state_dir.iterdir():
        require(item.name in (".lock", "tpm2-00.permall", "tpm2-00.volatilestate", "tpm2-00.savestate"),
                "unexpected or incomplete TPM state")
        size = node(item, 0o600).st_size
        require(size <= 16 << 20 and (size or item.name == ".lock"), "invalid TPM file size")
        if item.name != ".lock":
            tpm[item.name] = digest(item)
    return dict(disk=stamp(disk), allocated=disk.st_blocks * 512, vars_sha256=digest(lab / "vars.fd"),
                tpm_dir=tpm_dir.st_ino, tpm=tpm)


def copy_new(src, dst, mode=0o600, *, opener=None):
    with src.open("rb") as source, open(dst, "xb", opener=opener) as out:
        os.fchmod(out.fileno(), mode)
        shutil.copyfileobj(source, out, 1 << 20)
        out.flush()
        os.fsync(out.fileno())
        return os.fstat(out.fileno())


@contextmanager
def new_private_tree(root):
    # Hold the actual new objects through commit, including partially written files.
    # Never rediscover ownership from a post-failure directory listing.
    require(root.parent == TARGET, "expected a new private target directory")
    with ExitStack() as stack:
        owned = {}

        def hold(fd):
            stack.callback(os.close, fd)
            return fd

        parent = hold(os.open(TARGET, os.O_RDONLY | os.O_DIRECTORY | NOFOLLOW))

        def mkdir(path):
            base = parent if path == root else owned[path.parent]
            os.mkdir(path.name, 0o700, dir_fd=base)
            owned[path] = hold(os.open(path.name, os.O_RDONLY | os.O_DIRECTORY | NOFOLLOW, dir_fd=base))
            require(os.path.samestat(os.fstat(owned[path]), node(path, 0o700, directory=True)),
                    "new directory changed")

        def opener(name, flags):
            path = Path(name)
            if path == root / "vars.fd":
                if not flags & os.O_CREAT:
                    return os.dup(owned[path])  # Seed only our copy, never a replacement.
                flags = (flags & ~os.O_WRONLY) | os.O_RDWR
            require(flags & os.O_EXCL and flags & os.O_CREAT and path not in owned, "expected a new file")
            fd = hold(os.open(path.name, flags | NOFOLLOW, 0o600, dir_fd=owned[path.parent]))
            owned[path] = fd
            return os.dup(fd)

        def verify():
            for path, fd in owned.items():
                info = os.fstat(fd)
                directory = stat.S_ISDIR(info.st_mode)
                require(os.path.samestat(node(path, directory=directory), info), "new lab changed")
                if directory:
                    children = {child.name for child in owned if child.parent == path}
                    require(set(os.listdir(fd)) == children, "unexpected lab contents")
                else:
                    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)

        mkdir(root)
        try:
            yield mkdir, opener, verify
        except BaseException:
            try:
                # Check the entire set before touching anything. The duplicated lock
                # descriptor stays open until rollback has finished.
                verify()
                for path, fd in reversed(owned.items()):
                    base = parent if path == root else owned[path.parent]
                    current = os.stat(path.name, dir_fd=base, follow_symlinks=False)
                    require(os.path.samestat(current, os.fstat(fd)), "lab entry replaced")
                    if stat.S_ISDIR(current.st_mode):
                        os.rmdir(path.name, dir_fd=base)
                    else:
                        require(current.st_nlink == 1, "lab file linked elsewhere")
                        os.unlink(path.name, dir_fd=base)
            except (OSError, ValueError):
                pass  # Preserve ambiguous state and propagate the original failure.
            raise


def create(lab, bundle):
    volume = external_volume()
    lab_path(lab)
    require(not os.path.lexists(lab), "never reuse, reset or overwrite an existing lab")
    pins = preflight(bundle)["pins"]
    require(shutil.disk_usage(TARGET).free > DISK_BYTES + (12 << 30), "insufficient external headroom")
    with new_private_tree(lab) as (mkdir, opener, verify), open(lab / ".lock", "xb", opener=opener) as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        for name in ("tpm", "runs", "Contents", "Contents/Resources", "Contents/Frameworks"):
            mkdir(lab / name)
        local = lab / "Contents"
        for name in (HELPER, TPMS):
            copy_new(bundle / name, local / name, 0o700 if name == HELPER else 0o600, opener=opener)
            pinned(local / name, name, expected=pins[name])
        copy_new(CODE, lab / "code.fd", opener=opener)
        pinned(lab / "code.fd", "code.fd")
        copy_new(template(), lab / "vars.fd", opener=opener)
        require(digest(lab / "vars.fd") == PINS["template"], "template changed")
        seed_vars(lab / "vars.fd", policy_records(POLICY.read_bytes()), opener=opener)
        with open(lab / "system.raw", "xb", opener=opener) as disk:
            os.fchmod(disk.fileno(), 0o600)
            disk.truncate(DISK_BYTES)
            os.fsync(disk.fileno())
        initial = snapshot(lab)
        require(initial["allocated"] < DISK_BYTES, "external filesystem did not create a sparse disk")
        manifest = dict(kind=KIND, path=str(lab), root=lab.stat().st_ino, lock=os.fstat(lock.fileno()).st_ino,
                        pins=pins, revision=REV, volume=volume, initial=initial, secure_boot_policy_seeded=True,
                        secure_boot_enabled=None, tpm_state_encrypted=False)
        write_json(lab / "manifest.json", manifest, opener=opener)
        verify()
        return manifest


def no_partition_metadata(disk):
    # WinPE may stamp an otherwise unused disk with a four-byte MBR ID.
    # Look at both ends, including the backup GPT. Never infer an installed OS.
    with disk.open("rb") as stream:
        head = stream.read(34 * 512)
        stream.seek(-33 * 512, os.SEEK_END)
        tail = stream.read(33 * 512)
    return (len(head) == 34 * 512 and len(tail) == 33 * 512
            and not any(head[:440]) and not any(head[444:]) and not any(tail))


def inspect_locked(lab, fd):
    manifest = read_json(lab / "manifest.json")
    require(manifest.get("kind") == KIND and manifest.get("path") == str(lab)
            and manifest.get("root") == lab.stat().st_ino and manifest.get("lock") == os.fstat(fd).st_ino
            and manifest.get("pins") in (PINS, {**PINS, HELPER: OPTIMIZED_HELPER}) and manifest.get("revision") == REV,
            "not the original private board")
    require(not any(lab.glob(".bridgevm-pair-*")), "managed media redirection not allowed")
    runs = lab / "runs"
    node(runs, 0o700, directory=True)
    history = sorted(runs.iterdir())
    for index, path in enumerate(history, 1):
        require(path.name == f"{index:06d}", "unexpected or missing run directory")
        node(path, 0o700, directory=True)
    current = snapshot(lab)
    initial = manifest.get("initial")
    require(isinstance(initial, dict) and isinstance(initial.get("disk"), dict)
            and initial["disk"].get("inode") == current["disk"]["inode"]
            and initial.get("tpm_dir") == current["tpm_dir"], "system disk or TPM directory replaced")
    expected, saved = initial, True
    if history:
        receipt = history[-1] / "receipt.json"
        last = read_json(receipt) if os.path.lexists(receipt) else {}
        expected = last.get("after")
        saved = (last.get("persisted") is True and last.get("run") == len(history)
                 and last.get("phase") in (("installer",) if len(history) == 1 else ("installer", "system"))
                 and "tpm2-00.permall" in current["tpm"])
    eligible = saved and current == expected
    retry = bool(eligible and history and last["phase"] == "installer"
                 and no_partition_metadata(lab / "system.raw"))
    allowed = (["installer"] if not history else ["installer", "system"] if retry else ["system"]) if eligible else []
    return dict(lab=str(lab), runs=len(history), current=current, matches_previous=current == expected,
                last_persisted=saved if history else None, secure_boot_enabled=None,
                next_boot=allowed[0] if allowed else None, allowed_boot=allowed, windows_booted=None,
                optimized=manifest["pins"][HELPER] == OPTIMIZED_HELPER,
                last_stop=last.get("stop") if history else None,
                guest_fault=last.get("guest_fault") if history else None)


def status(lab):
    volume = external_volume()
    with locked(lab) as fd:
        state = inspect_locked(lab, fd)
        result = dict(state, volume=volume)
        if state["matches_previous"] and state["last_persisted"]:
            result["boot_files"] = boot_files(lab)
        return result


def boot_files(lab):
    from diagnostics import inspect_boot_files
    raw = lab / "system.raw"
    disk = node(raw, 0o600)
    fd = os.open(raw, os.O_RDONLY | NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as src:
        require(os.path.samestat(os.fstat(fd), disk), "system disk changed")
        try:
            result = inspect_boot_files(src, include_path=True)
        except ValueError as error:
            return dict(complete=False, error=str(error))
    return dict(result, complete=all(entry["exists"] and entry["size"] for entry in result["files"].values()))


@contextmanager
def console_tool():
    external_volume()
    src = TARGET.parent / "native/hvf/console"
    sources = [src / (name + ".swift") for name in
               ("BridgeInput", "BridgeSurface", "ConsoleView", "BootMark", "InputSocket",
                "ConsoleMetal", "WindowsConsole")]
    with tempfile.TemporaryDirectory(dir=TARGET, prefix="windows-console-") as work:
        work = Path(work)
        node(work, 0o700, directory=True)
        tool = work / "WindowsConsole"
        subprocess.run(["/usr/bin/xcrun", "swiftc", "-parse-as-library", "-swift-version", "5",
                        "-warnings-as-errors", "-O", "-module-cache-path", work / "modules",
                        "-D", "WINDOWS_LAB_QA", *sources, TARGET.parent / "tests/hvf/console/GuestQA.swift",
                        TARGET.parent / "tests/hvf/console/CursorTrial.swift",
                        "-o", tool], check=True, cwd=work, timeout=150,
                       env=dict(PATH="/usr/bin:/bin", HOME=str(work), TMPDIR=str(work)))
        node(tool)
        yield tool


def preview(lab):
    """No VM and no input. Match the last signed-off scanout, not an arbitrary bitmap."""
    external_volume()
    with locked(lab) as fd:
        state = inspect_locked(lab, fd)
        require(state["runs"] and state["allowed_boot"], "no verified previous run")
        run = lab / "runs" / f'{state["runs"]:06d}'
        frame = read_json(run / "receipt.json").get("ramfb")
        surface = run / "display.fb"
        require(frame and node(surface, 0o600).st_size <= (64 << 20) + 64
                and digest(surface) == frame["sha256"], "unexpected display file")
        with console_tool() as tool:
            output = subprocess.check_output([tool, "--preview"], cwd=run, stdin=subprocess.DEVNULL,
                                             env=dict(PATH="/usr/bin:/bin", TMPDIR=str(tool.parent),
                                                      HOME=str(tool.parent)), timeout=15)
        result = json.loads(output)
        require(result == dict(lastDrawn=frame["sequence"], width=frame["width"], height=frame["height"])
                and digest(surface) == frame["sha256"], "preview does not match the saved frame")
        return dict(run=state["runs"], preview=result, input=False, vm_started=False)


def environment(lab, run, phase, media, seconds, tools=None, *, record=False):
    require(phase in ("installer", "system") and (media is not None) == (phase == "installer"),
            "media must be present only on installer boot")
    config = dict(AARCH64_UEFI_CODE=lab / "code.fd", AARCH64_UEFI_VARS=lab / "vars.fd",
                  AARCH64_UEFI_VARS_WRITABLE=1, TPM_STATE_DIR=lab / "tpm", SMP_CPUS=4, RAM_MIB=4096,
                  NVME_DISK=lab / "system.raw", NVME_DISK_WRITABLE=1, RAMFB=1,
                  GUEST_RESOLUTION="1280x800", DISPLAY_EXPORT_FB=run / "display.fb",
                  RAMFB_DISPLAY_EXPORT_MS=100, EXIT_ON_RESET=1, RESET_GENERATION=0,
                  BOOT_PROBE_SERIAL_OUT=run / "serial.log")
    if seconds is None:
        # Installation may exceed a probe's watchdog. Only the explicit local console
        # can select this mode. Guest reset/off and the owning terminal remain in control.
        config.update(BOOT_PROBE_WATCHDOG_DISABLED=1, INPUT_CONTROL=run / "input.ctl")
    else:
        config["BOOT_PROBE_WATCHDOG_MS"] = (seconds + 30) * 1000
    require(not record or (phase == "system" and seconds is None and tools == run / "coast.raw"),
            "only the current console run may attach its own disposable writable tools")
    if phase == "installer":
        require(tools is None, "Coast tools are for a system boot only")
        config.update(NVME_DISK=media, NVME_DISK_WRITABLE=0,
                      NVME_DISK2=lab / "system.raw", NVME_DISK2_WRITABLE=1)
    elif tools:
        config.update(NVME_DISK2=tools, NVME_DISK2_WRITABLE=int(record))
    # No inherited device/agent/input options, extra disks, DYLD overrides or network.
    env = {"PATH": "/usr/bin:/bin", "TMPDIR": str(run), "HOME": str(run)}
    env.update({"BRIDGEVM_" + key: str(value) for key, value in config.items()})
    return env


@contextmanager
def view_process(run, tool, *, physical, qa, metal, endpoint=None, notify=None):
    command = [tool, "--physical"] if physical else [tool]
    if qa:
        command.append("--qa")
    env = dict(PATH="/usr/bin:/bin", HOME=str(tool.parent), TMPDIR=str(tool.parent))
    if metal:
        env["CW_CONSOLE_METAL"] = str(metal)
    fds = ()
    if endpoint is not None:
        fds = (endpoint.fileno(),)
        env["CW_CONSOLE_FD"] = str(fds[0])
    if notify is not None:
        fds += (notify.fileno(),)
        env["CW_CONSOLE_NOTIFY_FD"] = str(fds[-1])
    with subprocess.Popen(command, cwd=run, env=env, pass_fds=fds,
                          stdin=None if qa else subprocess.DEVNULL,
                          start_new_session=True, umask=0o077) as view:
        if endpoint is not None:
            endpoint.close()
        if notify is not None:
            notify.close()
        try:
            yield view
        finally:
            if view.poll() is None:
                view.terminate()
                try:
                    view.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    view.kill()
                    view.wait(timeout=4)


@contextmanager
def local_input(run, tool, *, physical=False, qa=False, metal=0):
    # This particular BridgeVM runtime consumes a pinned, locked append file.
    # Never resume or archive a key stream from an earlier run.
    path = run / "input.ctl"
    with path.open("xb") as output:
        os.fchmod(output.fileno(), 0o600)
        identity = os.fstat(output.fileno()).st_ino
    try:
        with view_process(run, tool, physical=physical, qa=qa, metal=metal) as view:
            yield view
    finally:
        require(node(path, 0o600).st_ino == identity, "control file replaced")
        path.unlink()


def copy_engine_log(source, log, ready=None):
    try:
        _filter_engine_log(source, log, ready)
    except (ValueError, OSError):
        # Keep the pipe moving until the engine has saved the board. A full
        # log must not deadlock writeback or trigger a forced power cut.
        while source.read(65536):
            pass
        raise


def _filter_engine_log(source, log, ready=None):
    # BridgeVM prints the contents of accepted input commands. Drop them before
    # writing anything to disk, including partial or oversized input records.
    total = 0
    while line := source.readline(16385):
        if not line.endswith(b"\n"):
            while line and not line.endswith(b"\n"):
                line = source.readline(16385)
            continue
        if ready is not None and line.rstrip(b"\r\n") == b"BVINPUT open":
            ready.set()
        if b"live input" in line or b"BVINPUT" in line:
            continue
        total += len(line)
        require(total <= LOG_LIMIT, "engine log exceeded limit")
        log.write(line)


def supervise(helper, run, env, seconds, lock, view=None, *, direct=None, notify=False):
    require(view is None or direct is None, "choose exactly one input path")
    require(not notify or direct is not None, "notifications require socket input")
    require((seconds is None) == (view is not None or direct is not None) == ("BRIDGEVM_INPUT_CONTROL" in env),
            "input and interactive view must be paired")
    with ExitStack() as stack:
        engine_fds = []
        viewer_fds = []
        if direct is not None:
            # The inheriting VMM and viewer must be direct children of this
            # supervisor. No socket path, inherited network listener or input log.
            env = env.copy()
            del env["BRIDGEVM_INPUT_CONTROL"]
            for variable in (["CW_INPUT_FD", "CW_FRAME_NOTIFY_FD"] if notify else ["CW_INPUT_FD"]):
                engine, console = socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM)
                engine_fds.append(stack.enter_context(engine))
                viewer_fds.append(stack.enter_context(console))
                env[variable] = str(engine.fileno())

        def start_view():
            for endpoint in engine_fds:
                endpoint.close()
            return stack.enter_context(direct(*viewer_fds))

        inherited = (lock,) + tuple(s.fileno() for s in engine_fds)
        return _run_engine(helper, run, env, seconds, inherited, view, start_view if direct else None)


def _run_engine(helper, run, env, seconds, fds, view, start_view):
    ready = Event() if start_view else None
    start = time.monotonic()
    with (run / "engine.log").open("xb", buffering=0) as log, subprocess.Popen(
            [helper], cwd=run, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            pass_fds=fds, start_new_session=True, umask=0o077) as vm:
        os.fchmod(log.fileno(), 0o600)
        pool = ThreadPoolExecutor(max_workers=1)
        writer = pool.submit(copy_engine_log, vm.stdout, log, ready)
        try:
            if start_view:
                while not ready.wait(0.25):
                    require(not writer.done() and vm.poll() is None and time.monotonic() - start < 60,
                            "input socket not ready; inspect engine.log")
                view = start_view()
            while vm.poll() is None and (seconds is None or time.monotonic() - start < seconds):
                if view is not None and view.poll() is not None:
                    print("Console process exited. VM still running. Ctrl-C requests host stop.", flush=True)
                    view = None
                if writer.done():
                    writer.result()
                try:
                    vm.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    pass
        except KeyboardInterrupt:
            print("Host stop requested. Waiting for disk writeback.", flush=True)
        finally:
            try:
                if vm.poll() is None:
                    # This helper handles SIGTERM by saving media. Never send guest input.
                    vm.terminate()
                    try:
                        vm.wait(timeout=25)
                    except subprocess.TimeoutExpired:
                        vm.kill()
                        vm.wait(timeout=5)
            finally:
                pool.shutdown()
            writer.result()
    return vm.returncode


def stop_signature(fb, width, height, stride):
    # The pinned WinPE stop-code text line only. A different build, size or
    # language is unknown; absence of this signature never means success.
    if (width, height) != (1280, 800):
        return None
    with fb.open("rb") as src:
        src.seek(64 + 524 * stride)
        strip = src.read(18 * stride)
    roi = b"".join(strip[i*stride + 1104:i*stride + 2032] for i in range(18))
    if hashlib.sha256(roi).hexdigest() == "fb0bdcffa0e6013f44501e4dc036bf0d60245585822758f6a60796a86bfe5765":
        return "CLOCK_WATCHDOG_TIMEOUT"
    return None


def manager_started(uart, esp):
    if not esp.get("complete") or not esp.get("boot_path"):
        return False
    # After the first restart EDK2 uses Windows' GPT short-form path.
    path = re.escape(esp["boot_path"].encode("ascii"))
    return re.search(rb'BdsDxe: starting Boot[0-9a-f]{4} "Windows Boot Manager" from '
                     + path + rb'\r?$', uart, re.I | re.M) is not None


def evidence(lab, run, phase, code, tools=None, *, install_media=None, record=None):
    log = run / "engine.log"
    require(node(log, 0o600).st_size <= LOG_LIMIT, "oversized engine log")
    lines = log.read_text(errors="replace").splitlines()
    banner = "=== EDK2 boot probe (with Apple hv_gic) ==="
    report = lines[lines.index(banner) + 1:] if lines.count(banner) == 1 else []
    stops = {(0, "stop: PSCI 0x84000008 (system off)"): "guest-off",
             (0, "stop: host stop requested (SIGTERM)"): "host-stop",
             (42, "stop: PSCI 0x84000009 exiting for process recreation (exit 42)"): "guest-reset"}
    reason = stops.get((code, report[0])) if report else None
    subject = "NVMe target namespace (NSID 2)" if phase == "installer" else "NVMe disk"
    written = report[1:3] == [
        f"host media: UEFI vars written back: {lab}/vars.fd ({VARS_BYTES} bytes)",
        f"host media: {subject} written back: {lab}/system.raw ({DISK_BYTES} bytes)"]
    source = install_media or TARGET / "ms-win11-setup.raw"
    primary = (f"{source} ({MEDIA_BYTES} bytes, write_back=false)"
               if phase == "installer" else f"{lab}/system.raw ({DISK_BYTES} bytes, write_back=true)")
    expected = [f"NVMe raw disk attached: {primary}"]
    if phase == "installer":
        expected.append(f"{subject} attached: {lab}/system.raw (write_back=true)")
    elif tools:
        flag = "true" if record else "false"
        expected.append(f"NVMe target namespace (NSID 2) attached: {tools} (write_back={flag})")
    if record:
        size = record["bytes"]
        written = (written and tools == run / "coast.raw" and node(tools, 0o600).st_size == size
                   and report[3:4] == [f"host media: NVMe target namespace (NSID 2) written back: {tools} ({size} bytes)"])
    disks = [line for line in lines if line.startswith(("NVMe raw disk attached:",
                                                        "NVMe target namespace (NSID 2) attached:"))]
    index = 4 if record else 3
    tpm = (len(report) > index and re.match(
        r"TPM2 TIS command summary: commands=[1-9]\d* success=[1-9]\d* errors=\d+ backend_failures=0 ",
        report[index]) is not None and any(s.startswith("TPM2 TIS backend: libtpms,") for s in lines))
    serial = run / "serial.log"
    uart = b""
    if serial.exists() and node(serial, 0o600).st_size <= 8 << 20:
        uart = serial.read_bytes()
    frame = fault = None
    fb = run / "display.fb"
    if fb.exists():
        size = node(fb, 0o600).st_size
        if 64 <= size <= 64 + (64 << 20):
            with fb.open("rb") as src:
                magic, ver, w, h, stride, fmt, seq = struct.unpack("<6IQ", src.read(32))
            if (magic == 0x42564642 and ver == 1 and fmt == 0x34325258 and seq and not seq % 2
                    and 0 < w <= 16384 and 0 < h <= 16384 and w * 4 <= stride <= 65536
                    and h * stride <= size - 64):
                frame = dict(width=w, height=h, sequence=seq, sha256=digest(fb))
                fault = stop_signature(fb, w, h, stride)
    nvme_start = re.search(rb"BdsDxe: starting Boot[0-9a-fA-F]{4} [^\r\n]*NVMe\(0x1[,)]", uart)
    manager = phase == "system" and nvme_start is None and manager_started(uart, boot_files(lab))
    return dict(exit=code, stop=reason, guest_fault=fault, host_writeback=written, disks_match=disks == expected,
                tpm_commands=tpm, uefi_banner=b"UEFI firmware" in uart,
                uefi_nvme_start=nvme_start is not None or manager, uefi_manager_verified=manager,
                ramfb=frame, secure_boot_enabled=None, setup_visible=None, windows_booted=None)


def boot(lab, phase, media, seconds, *, console=None, coast=False, deploy=False, qa=False, record=False,
         input_bundle=None, fd_input=False, notify=False, metal=0, performance=False, check_drivers=False):
    volume = external_volume()
    require(not coast or phase == "system", "Coast tools are for a system boot only")
    require(not record or (qa and not coast), "record requires QA and is incompatible with --coast")
    require(record or not (performance or check_drivers), "extra probes require --record")
    require(metal in (0, 1, 2) and (not metal or qa), "Metal depth requires QA and must be 1 or 2")
    require(not fd_input or input_bundle is not None, "socket input requires --input-bundle")
    require(not notify or fd_input, "frame notification requires --fd-input")
    helper_pin = None
    if input_bundle is not None:
        require(qa and input_bundle.name == "Contents" and input_bundle.parent.parent == TARGET
                and re.fullmatch("winarm-build-[a-z0-9_]+", input_bundle.parent.name),
                "expected an external QA runtime under target/winarm-build-*/Contents")
        node(input_bundle, directory=True)
        node(input_bundle / HELPER)
        helper_pin = digest(input_bundle / HELPER)
        require(helper_pin == NOTIFY_HELPER or (not notify and helper_pin == INTERACTIVE_HELPER),
                "unrecognized QA runtime or missing frame notification support")
    if deploy:
        require(phase == "installer" and seconds == 2700 and console is None and media is None,
                "offline deployment requires a fresh board with no console or extra disks")
    elif console is None:
        require(isinstance(seconds, int) and 30 <= seconds <= 600,
                "time limit must be between 30 and 600 seconds")
    else:
        require(seconds is None and console.name == "WindowsConsole"
                and console.parent.parent == TARGET, "invalid console selection")
        node(console)
    with locked(lab) as fd:
        state = inspect_locked(lab, fd)
        require(phase in state["allowed_boot"],
                "wrong phase, changed storage or incomplete prior run; inspect status and logs")
        require((media is not None or deploy) == (phase == "installer"), "wrong installer selection")
        if qa:
            require(phase == "system" and console and state["optimized"]
                    and read_json(lab / "runs/000001/receipt.json").get("deploy") is True
                    and boot_files(lab)["complete"], "QA inputs require a deployed offline Windows lab")
        check_runtime(lab / "Contents", lab / "code.fd", read_json(lab / "manifest.json")["pins"])
        if input_bundle is not None:
            check_runtime(input_bundle, lab / "code.fd", {**PINS, HELPER: helper_pin})
        if deploy:
            from deploy_media import verified
            require(state["optimized"] and not state["runs"] and state["current"]["allocated"] == 0
                    and no_partition_metadata(lab / "system.raw"), "deploy: expected a new empty board")
            media, identity = verified()
        else:
            identity = installer_identity(media) if media else None
        tools = TARGET / "winarm-coast-tools-qa/coast.raw" if coast or record else None
        tools_id = coast_identity(tools) if tools else None
        require(shutil.disk_usage(TARGET).free > 12 << 30, "external volume low on space")
        require(not media or not any(TARGET.glob(".bridgevm-pair-*")), "ambiguous installer media")
        require(inspect_locked(lab, fd) == state, "lab changed during preflight")
        if media:
            require(stamp(node(media)) == {k: v for k, v in identity.items() if k != "sha256"},
                    "installer changed before launch")
        number = state["runs"] + 1
        run = lab / "runs" / f"{number:06d}"
        attached = run / "coast.raw" if record else tools
        env = environment(lab, run, phase, media, seconds, attached, record=record)
        if state["optimized"]:
            env["CW_NVME_NO_DSM"] = "1"
        recording = None
        if record:
            from toolmedia.record import attach
            recording = attach(run, tools, performance=performance, check_drivers=check_drivers)
        else:
            run.mkdir(mode=0o700)
        mode = (f"headless, host stop after {seconds}s unless guest exits" if console is None else
                "local console; use guest shutdown or restart; Ctrl-C is NOT guest shutdown")
        print(f"Run: {run} ({mode})", flush=True)
        before = state["current"]
        receipt = dict(run=number, phase=phase, before=before, installer=identity, persisted=False,
                       helper=helper_pin or read_json(lab / "manifest.json")["pins"][HELPER],
                       direct_input=fd_input, frame_notify=notify, metal_depth=metal,
                       volume=volume, local_console=console is not None, coast=tools_id, qa=qa, recording=recording,
                       optimized=state["optimized"], trim_advertised=not state["optimized"], deploy=deploy)
        try:
            helper = (input_bundle or lab / "Contents") / HELPER
            if console is None:
                code = supervise(helper, run, env, seconds, fd)
            elif fd_input:
                def direct(endpoint, notifier=None):
                    return view_process(run, console, physical=True, qa=True, metal=metal, endpoint=endpoint,
                                        notify=notifier)
                code = supervise(helper, run, env, seconds, fd, direct=direct, notify=notify)
            else:
                with local_input(run, console, physical=state["optimized"], qa=qa, metal=metal) as view:
                    code = supervise(helper, run, env, seconds, fd, view)
            receipt.update(evidence(lab, run, phase, code, attached, install_media=media, record=recording))
            if recording:
                recording["after_stamp"] = stamp(node(attached, 0o600))
                recording["after_sha256"] = digest(attached)
                require(stamp(node(attached, 0o600)) == recording["after_stamp"], "recording changed")
            after = receipt["after"] = snapshot(lab)
            if deploy:
                receipt["boot_files"] = boot_files(lab)
            if tools:
                receipt["coast_unchanged"] = coast_identity(tools) == tools_id
            if media:
                receipt["installer_stat_unchanged"] = stamp(node(media)) == {
                    k: v for k, v in identity.items() if k != "sha256"}
            receipt["persisted"] = bool(
                receipt["stop"] and receipt["host_writeback"] and receipt["disks_match"]
                and receipt["tpm_commands"] and "tpm2-00.permall" in after["tpm"]
                and before["tpm_dir"] == after["tpm_dir"] and before["disk"]["inode"] == after["disk"]["inode"]
                and receipt.get("installer_stat_unchanged", True) and receipt.get("coast_unchanged", True))
        finally:
            write_json(run / "receipt.json", receipt)
        require(receipt["persisted"], f"unverified stop or persistence: {run}/receipt.json")
        require(not receipt["guest_fault"], f"guest stop: {receipt['guest_fault']}: {run}/receipt.json")
        if deploy:
            require(receipt["stop"] == "guest-off", f"deployment did not shut down: {run}/receipt.json")
            require(receipt["boot_files"]["complete"], f"missing Windows EFI files: {run}/receipt.json")
        require(receipt["uefi_banner"] and receipt["ramfb"], f"missing UEFI or scanout: {run}/receipt.json")
        require(receipt["uefi_nvme_start"], f"UEFI only; no NVMe boot start observed: {run}/receipt.json")
        return receipt
