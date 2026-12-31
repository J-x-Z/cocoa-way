"""Build only the private, offline CWNC1 ARM64 supervisor and its fixed media."""
from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import struct
import subprocess
import tempfile

import audit
import lab_paths
import winarm_lab as w
from audit import CLIENT, CLIENT_SHA, NAME, SCENE
from toolmedia import coast
from winarm_lab import require as need

HERE = Path(__file__).absolute().parent
ROOT = HERE.parents[2]
SIZE = 96 << 20
GO_VERSION = "go1.27.1"
MTOOLS_SHA = "9aa9a311833f8cb02117ca491fea1e19fcece0295f8efb4a70212b39f3d5b86d"
V7_MEDIA = "d5faa5380889f117fbcfdcada1f93345feea2f29287d223c68bbe070df01e2fb"
V7_PROOF = "582f49670ca4a874e1d22f52303595acf3c9d9c317aafee1f6991432f048b503"
SIGNED = {
    "VERIFY.EXE": (4071424, "58a6cc2178fb40e9224bec07346ac65516d1358ec316192b733fc20a4d290bd7"),
    "SERIAL/vioser.cat": (12114, "0bcb9f09fad4fe5a37cd2dd9178b12f767efdac0c2d29475ebe187eca9fd3b6f"),
    "SERIAL/vioser.inf": (2623, "2c10f90d6103bac965505f7523d8733a111f7299fc4b61bd65cbcdb8edb00d19"),
    "SERIAL/vioser.sys": (97984, "a97ba64cd5e098fa615d61312d338ed6ebd25dd6d4371aaf161348d35806ea71"),
}
GUARD = {
    "display_windows.go": "eb655244f5bb73b3a894b1d0a611f04d0694db2f79bc608fb3d13701d2a84424",
    "main_windows.go": "1614560e2523c177ba95206efb078d802b225ced8f34fcbd252f178718663b96",
    "media_windows.go": "d9dc4566bc8f71bbfc2f2945fdc1a823481c99007ad59f629397b5b678215645",
    "plan.go": "bf54851b1b9874fb9fbdd3e173f95ad1a1bdeed5141f7be8688eb95e4d76a53e",
    "serial_windows_arm64.go": "8ab80842edd2676ba8efba1803493ccf81040ca78096e7a02792103580a42765",
    "plan_test.go": "f80ff06a38b21d65aa5f94d6cddf6057b459382ffceea38e13e0a24f7baaaf19",
}
MARK = b"CW-LAB03-NEPTUNE-CWNC1\r\n"
CMD = coast.crlf(r"""@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "ERRORLEVEL="
if /I not "%~dp0"=="D:\" exit /b 1
if exist D:\QA.LOG exit /b 1
pushd "%~dp0" || exit /b 1
ver >QA.LOG
set "NPT_PERF=no_fence_feedback"
set NPT_PERF>>QA.LOG
echo arch=%PROCESSOR_ARCHITECTURE%>>QA.LOG
echo Starting the signed serial driver and CWSCENE. Wait for display recovery.
D:\MTEST.EXE >MT.LOG 2>MT.ERR
set "RC=%ERRORLEVEL%"
>>QA.LOG echo MTEST=%RC%
>>QA.LOG echo done
type QA.LOG
popd
exit /b %RC%
""")
WINDOWS_DIRS = {"SYSTEM VOLUME INFORMATION/", "SYSTEM~1/", "$RECYCLE.BIN/", "$RECYC~1/"}


def sha(data):
    return sha256(data).hexdigest()


def pin(data):
    return dict(bytes=len(data), sha256=sha(data))


def encode(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False) + "\n").encode()


def raw(path, expected=None, *, size=None, limit=8 << 20, private=False):
    before = lab_paths.owned(path, ROOT.stat().st_dev, directory=False)
    need(0 < before.st_size <= limit and not before.st_mode & 0o7000
         and (not private or stat.S_IMODE(before.st_mode) == 0o600)
         and (size is None or before.st_size == size), "input size or mode: " + path.name)
    with os.fdopen(os.open(path, os.O_RDONLY | w.NOFOLLOW | os.O_NONBLOCK), "rb") as f:
        need(os.path.samestat(before, os.fstat(f.fileno())), "replaced input")
        data = f.read(before.st_size + 1)
    after = lab_paths.owned(path, before.st_dev, directory=False)
    need(w.stamp(before) == w.stamp(after) and len(data) == before.st_size
         and (expected is None or sha(data) == expected), "changed input: " + path.name)
    return data


def check_pe(data, machine, *, dll=False, built=False):
    need(len(data) >= 160 and data[:2] == b"MZ", "not PE")
    off, = struct.unpack_from("<I", data, 60)
    need(64 <= off <= len(data) - 94 and struct.unpack_from("<4sH", data, off) == (b"PE\0\0", machine)
         and struct.unpack_from("<H", data, off + 24)[0] == 0x20b
         and bool(data[off + 23] & 0x20) == dll
         and struct.unpack_from("<H", data, off + 92)[0] == (2 if dll else 3)
         and (not built or data[off + 8:off + 12] == bytes(4)), "wrong PE32+ identity")


def check_tools():
    lab_paths.target_directory(coast.MTOOLS.parent)
    w.pinned(coast.MTOOLS, "mtools", expected=MTOOLS_SHA)
    need(coast.ROOT == ROOT == lab_paths.ROOT and (coast.IMAGE, coast.START, coast.SECTOR)
         == ("coast.raw", 2048, 512), "wrong lab or FAT layout")


def signed(directory):
    # Do not accept loose drivers or a locally restamped receipt. Only the
    # approved V7 source image is read, never attached, mounted or repacked in place.
    lab_paths.target_directory(directory)
    witness = json.loads(raw(directory / "receipt.json", V7_PROOF))
    meta = json.loads(raw(directory / "media.json", V7_MEDIA))
    need(witness["passed"] is True and witness["stop"] == "guest-off" and witness["mode"] == "script"
         and witness["pins"]["media"] == V7_MEDIA and witness["source_before"] == witness["source_after"]
         and witness["checks"]["guest"]["verified"]["release"] == "0.1-299", "wrong V7 witness")
    # media.json authenticates the inputs before boot. The archived FAT
    # volume contains the guest's QA results, so its seal is the receipt's
    # post-shutdown digest. Each driver must still match its original bytes.
    disk = directory / coast.IMAGE
    need(witness["disks_match"] is True and witness["host_writeback"] is True,
         "V7 host or test disk not confirmed")
    before = w.pinned(disk, "V7", 16 << 20, expected=witness["after"])
    w.node(disk, 0o600)
    profile = '(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (literal "/dev/null"))'
    env = dict(HOME=str(directory), TMPDIR=str(directory), PATH="/usr/bin:/bin",
               LC_ALL="en_US.UTF-8", SOURCE_DATE_EPOCH=coast.EPOCH, TZ="UTC")
    result = {}
    for name, (size, digest) in SIGNED.items():
        data = subprocess.check_output(
            ["/usr/bin/sandbox-exec", "-p", profile, coast.MTOOLS, "-c", "mcopy",
             "-i", f"{disk}@@{1 << 20}", "::/" + name, "-"],
            cwd=directory, env=env, stdin=subprocess.DEVNULL, timeout=15)
        need(pin(data) == meta["inputs"][name] == dict(bytes=size, sha256=digest), "signed member changed")
        result[name] = data
    need(w.pinned(disk, "V7", 16 << 20, expected=witness["after"]) == before, "replaced V7 media")
    check_pe(result["VERIFY.EXE"], 0xAA64)
    return result


def payload(qa, tag):
    need(type(tag) is bytes and len(tag) == 32 and any(tag), "invalid media ID")
    check_tools()
    lab_paths.target_directory(qa)
    files = signed(qa / "v7")
    files["CWNC.ID"] = tag
    for name, digest, size in ((NAME, SCENE, 1824256), (CLIENT, CLIENT_SHA, 1004032)):
        data = raw(qa / name, digest, size=size)
        check_pe(data, 0x8664, dll=name == CLIENT)
        need(b"CWNeptuneContextReadyV1" in data, "missing Start Gate: " + name)
        files["APPS/" + name] = data
    files.update({"MTEST.QA": MARK, "QA.CMD": CMD})
    return files


def sources(inputs):
    required = {"CWNC.ID", "APPS/" + NAME, "APPS/" + CLIENT, "MTEST.QA", "QA.CMD"}
    need(set(inputs) == set(SIGNED) | required, "unexpected supervisor inputs")
    src = {n: raw(HERE / (n + ".in"), h).decode("ascii") for n, h in GUARD.items()}
    test = src.pop("plan_test.go")
    marker = "\t\t// CWNC_INPUTS\n"
    need(src["main_windows.go"].count(marker) == 1, "missing controller hash slot")
    # The per-plan media ID and all non-driver inputs are embedded, not read
    # from a guest-supplied manifest. Driver pins also live in the serial guard.
    pins = "".join(f'\t\t"{k}": "{sha(inputs[k])}",\n' for k in sorted(required))
    src["main_windows.go"] = src["main_windows.go"].replace(marker, pins)
    return src, test


def compile_guard(inputs, *, test=False):
    src, tests = sources(inputs)
    go = lab_paths.installed(lab_paths.brew(), "bin/go", executable=True)
    temporary = lab_paths.target_directory(w.TARGET / "tmp", create=True)
    with tempfile.TemporaryDirectory(dir=temporary, prefix="cwguard-") as tmp:
        base = Path(tmp)
        sandbox = lab_paths.sandbox(base)
        env = dict(PATH="/usr/bin:/bin", HOME=tmp, TMPDIR=tmp, LC_ALL="C", GOENV="off",
                   GOTOOLCHAIN="local", GOWORK="off", GO111MODULE="off", CGO_ENABLED="0",
                   GOPROXY="off", GOSUMDB="off", GOVCS="*:off", GOCACHE=str(base / 'cache'),
                   GOPATH=tmp + "/gopath", GOMAXPROCS="2", GOTELEMETRY="off")
        def run(*args):
            return subprocess.check_output([*sandbox, go, *args],
                                           env=env, cwd=tmp, stdin=subprocess.DEVNULL, timeout=180)
        need(run("env", "GOVERSION").strip().decode() == GO_VERSION, "Go version")
        flags = ["-p=2", "-trimpath", "-buildvcs=false"]
        for name, text in src.items():
            (base / name).write_bytes(text.encode("ascii"))
        if test:
            (base / "plan_test.go").write_bytes(tests.encode("ascii"))
            report = run("test", *flags, "-count=1", "-v", "plan.go", "plan_test.go")
            need(b"--- PASS: TestR8Only" in report and b"FAIL" not in report, "display plan tests")
        env.update(GOOS="windows", GOARCH="arm64", GOARM64="v8.0")
        run("build", *flags, "-ldflags=-s -w -buildid=", "-o", "MTEST.EXE", *src)
        exe = raw(base / "MTEST.EXE")
        check_pe(exe, 0xaa64, built=True)
        need(all(key in exe for key in (MARK, SCENE.encode(), CLIENT_SHA.encode(), b"--neptune-window",
               b"CWNC1 serial ready", b"pair modules pid=", b"restore verified twice",
               sha(inputs["CWNC.ID"]).encode())), "missing preflight or restore logic")
        return exe


def format_media(work):
    # Large enough for the ARM64 guard and verification logs. No mount.
    sectors = SIZE // coast.SECTOR - coast.START
    image = work / coast.IMAGE
    with image.open("xb") as disk:
        disk.write(coast.partition(sectors))
        disk.truncate(SIZE)
    coast.mtools(work, "mformat", "-H", str(coast.START), "-h", "255", "-n", "63",
                 "-T", str(sectors), "-c", "4", "-N", "434f4153", "-v", "CWCOAST", "::")
    with image.open("r+b") as disk:
        disk.seek(coast.START * coast.SECTOR + 62)
        disk.write(bytes(510 - 62))


def stage(directory, files):
    check_tools()
    w.node(directory, 0o700, directory=True)
    format_media(directory)
    coast.mtools(directory, "mlabel", "::CWNC1")
    coast.mtools(directory, "mmd", "::/APPS", "::/SERIAL", "::/RESULTS")
    for name, data in files.items():
        coast.mtools(directory, "mcopy", "-D", "s", "-", "::/" + name, data=data)
    return inspect(directory, files)


def inspect(directory, files, *, closed=False):
    check_tools()
    disk = directory / coast.IMAGE
    stamp = w.stamp(w.node(disk, 0o600))
    need(stamp["size"] == SIZE, "wrong record size")
    with disk.open("rb") as f:
        f.seek(coast.SECTOR * coast.START + 43)
        need(f.read(19) == b"CWNC1      FAT16   ", "wrong FAT16 label")
    def tool(op, *args):
        return coast.mtools(directory, op, *args)
    def listing(path):
        prefix = "::/" + path
        lines = tool("mdir", "-a", "-b", prefix).decode("ascii").upper().splitlines()
        need(all(x.startswith(prefix) for x in lines) and len(lines) == len(set(lines)),
               "ambiguous FAT name")
        return {x[len(prefix):] for x in lines}
    root = listing("")
    names = {k for k in files if "/" not in k} | {"SERIAL/", "APPS/", "RESULTS/"}
    if closed:
        names |= set(audit.LOGS + audit.SERIAL_LOGS)
        root -= WINDOWS_DIRS
    need(root == names and not listing("RESULTS/"), "unexpected guest files")
    for folder in ("SERIAL/", "APPS/"):
        need(listing(folder) == {k[len(folder):].upper() for k in files if k.startswith(folder)},
               "changed subdirectory: " + folder)
    for name, data in files.items():
        need(tool("mcopy", "::/" + name, "-") == data, "wrong input: " + name)
    result = dict(stamp=stamp, image=w.digest(disk))
    need(w.stamp(w.node(disk, 0o600)) == stamp, "record changed during read")
    return result


def assess(directory, report, *, borrow_pair=False):
    logs = {}
    for name in audit.LOGS + audit.SERIAL_LOGS:
        data = coast.mtools(directory, "mcopy", "::/" + name, "-")
        need(len(data) <= (160 << 10 if name == "MT.LOG" else 64 << 10), "oversized " + name)
        logs[name] = data
    return audit.assess(logs, report, borrow_pair=borrow_pair)
