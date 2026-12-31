import json
import os
import re
import stat
import subprocess
import sys

BACKEND = "d3d11-dxvk26"
MAX_FILES = 2048
MAX_BYTES = 512 << 20
MAX_MAPPED = 64
MAX_TOTAL = 8 << 30
MAX_MANIFEST = 1 << 20
SUM = "/usr/bin/sha256sum"
# These belong to the checked UMU kit. They are never fields of a game profile.
RUNNER = {
    "proton": "ccb67e21ef0d81cc4142ee3af74a16702292623bad11ec7047dbd6c97be62eed",
    "filelock.py": "c50e07ad2bc2245c30037034f940581ad18b15d084b0702b33242fff7015ee34",
}
WAYLAND = {
    "files/lib/wine/aarch64-unix/winewayland.so": (172000, "b4cff7a4cbf4ef9c175873bc2ea51b3afbf1c9668b4dab9eaaaf0e9e10b9ee84"),
    "files/lib/wine/aarch64-windows/winewayland.drv": (27136, "b64368c4b22eee5fe6f22a33d8032794bb7d46cc3604f76811bec12d49d200ad"),
}
DXVK = {
    "d3d11.dll": "eda4d175dfdc5822380f1339b69894980c973539c50ade87a85082d412025636",
    "dxgi.dll": "c971b1435e74d3a871dec12e08d6650ad67b209f72c48f731a960a40f11ebd92",
}
SDL = {'sdl2.dll': (1586176, 'b37740a72a7a9706216df9f0134894bb7a850b356fd149398c67d874cbcfacb4'), 'sdl3.dll': (2876416, '6cffcf8abea2d0368ac7685e1e9bdf02a4f8d02bc33f623801f5898de70c9aa1')}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def relative(path):
    require(isinstance(path, str) and 0 < len(path) <= 180, "relative name")
    parts = path.split("/")
    require(len(parts) <= 12, "path depth")
    for part in parts:
        require(re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_. ()+-]{0,95}", part)
                and not part.endswith((" ", "."))
                and not re.fullmatch(r"con|prn|aux|nul|(?:com|lpt)[0-9]", part.split(".")[0].rstrip().lower()),
                "unsafe or ambiguous Windows path")


def parents(files):
    return {path[:i] for path in files for i, c in enumerate(path) if c == "/"}


def body_size(files, mapped):
    return sum(item["bytes"] for name, item in files.items() if name not in mapped)


def pack(entry, argv, files, cwd=".", mapped=None):
    """Consume reviewed pins, not a directory scan. No runner, environment or command text."""
    relative(entry)
    require(entry == "game.exe" and cwd == "." and type(files) is dict
            and 1 <= len(files) <= MAX_FILES and entry in files, "missing entry or inventory")
    require(type(argv) is list and len(argv) <= 64
            and all(isinstance(a, str) and re.fullmatch(r"[ -~]{1,512}", a) for a in argv)
            and sum(len(a) + 1 for a in argv) <= 8192, "fixed arguments")
    external = set()
    if mapped is not None:
        require(type(mapped) is list and 1 <= len(mapped) <= MAX_MAPPED
                and all(type(name) is str and name in files and name != entry for name in mapped)
                and mapped == sorted(set(mapped)), "mapped inventory")
        external = set(mapped)
    total = 0
    for path, item in files.items():
        relative(path)
        require(type(item) is dict and item.keys() == {"bytes", "sha256"}
                and type(item["bytes"]) is int and 0 <= item["bytes"] <= MAX_TOTAL
                and isinstance(item["sha256"], str) and re.fullmatch("[0-9a-f]{64}", item["sha256"]),
                "file pin")
        total += item["bytes"]
        if path in external:
            require(item["bytes"] > 0, "empty mapped asset")
        if path.lower() in SDL:
            require(path not in external and (item["bytes"], item["sha256"]) == SDL[path.lower()],
                    "unapproved SDL")
        elif path != entry:
            for part in path.lower().split("/"):
                require(not part.endswith((".exe", ".dll", ".com", ".bat", ".cmd", ".drv", ".sys",
                                           ".py", ".pyd", ".pyc", ".scr", ".cpl", ".ocx", ".msi",
                                           ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
                                           ".msix", ".msp", ".hta", ".sh", ".jar", ".dylib", ".asi", ".lnk",
                                           ".pif", ".bash", ".zsh"))
                        and not re.search(r"\.(?:so|dll|exe)(?:\.|$)", part)
                        and part not in {"proton", "wine", "wine64", "wineserver", "dxvk.conf", "vkd3d.conf"},
                        "runtime override")
    require(total <= MAX_TOTAL and body_size(files, external) <= MAX_BYTES
            and files[entry]["bytes"] >= 256, "payload size")
    dirs = parents(files)
    require(len(dirs) <= MAX_FILES and (cwd is None or type(cwd) is str and (cwd == "." or cwd in dirs)),
            "working directory")
    names = [*dirs, *files, *(os.path.join(os.path.dirname(entry), dll) for dll in DXVK)]
    require(len(set(name.lower() for name in names)) == len(names), "path collision")
    doc = dict(version=1, backend=BACKEND, entry=entry, cwd=cwd, argv=argv, files=files)
    if mapped is not None:
        doc.update(version=2, mapped=mapped)
    raw = (json.dumps(doc, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")
    require(len(raw) <= MAX_MANIFEST, "manifest size")
    return raw


def decode(raw, pin):
    require(len(raw) <= MAX_MANIFEST and re.fullmatch("[0-9a-f]{64}", pin), "manifest pin")
    # This ramdisk provides coreutils; the trimmed Python need not have _hashlib.
    digest = subprocess.check_output([SUM], input=raw, env={"LC_ALL": "C"})
    require(digest == (pin + "  -\n").encode("ascii"), "manifest changed")
    doc = json.loads(raw.decode("ascii"))
    fields = {"version", "backend", "entry", "cwd", "argv", "files"}
    require(type(doc) is dict and doc.keys() == (fields | {"mapped"} if doc.get("version") == 2 else fields)
            and pack(doc["entry"], doc["argv"], doc["files"], doc["cwd"], doc.get("mapped")) == raw,
            "noncanonical or unsupported manifest")
    return doc


def regular(path, limit):
    st = os.lstat(path)
    require(stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and st.st_size <= limit
            and not st.st_mode & 0o7022, "unsafe file")
    return st


def tree(root, files, mapped):
    """Only explicitly projected leaves may be symlinks in the private app."""
    dirs = parents(files)
    seen = set()

    def visit(folder, prefix):
        require(stat.S_ISDIR(os.lstat(folder).st_mode), "expected relative directory")
        with os.scandir(folder) as children:
            for item in children:
                rel = prefix + item.name
                if rel in dirs:
                    visit(item.path, rel + "/")
                else:
                    require(rel in files and rel not in seen, "unexpected file or directory")
                    if rel in mapped:
                        st = os.lstat(item.path)
                        require(stat.S_ISLNK(st.st_mode) and st.st_uid == os.getuid() and st.st_nlink == 1
                                and os.readlink(item.path) == mapped[rel], "unexpected mapped link")
                    else:
                        st = regular(item.path, files[rel]["bytes"])
                        require(st.st_size == files[rel]["bytes"] and stat.S_IMODE(st.st_mode) == 0o444,
                                "asset size or mode")
                    seen.add(rel)
    visit(root, "")
    require(seen == files.keys(), "incomplete payload")


def install(src, dst, size):
    fd = os.open(src, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as source:
        require(os.path.samestat(os.fstat(fd), regular(src, size)), "source changed")
        with open(dst, "xb") as target:
            left = size
            while left:
                data = source.read(min(left, 256 << 10))
                require(data, "short read")
                target.write(data)
                left -= len(data)
            require(not source.read(1), "source grew")
            os.fchmod(target.fileno(), 0o444)


def x64(path):
    with open(path, "rb") as stream:
        dos = stream.read(64)
        offset = int.from_bytes(dos[60:64], "little")
        require(dos[:2] == b"MZ" and 64 <= offset <= 1 << 20, "DOS header")
        stream.seek(offset)
        pe = stream.read(94)
        sections = int.from_bytes(pe[6:8], "little")
        optional = int.from_bytes(pe[20:22], "little")
        require(len(pe) == 94 and pe[:6] == b"PE\0\0d\x86" and pe[24:26] == b"\x0b\x02"
                and 1 <= sections <= 96 and optional >= 112
                and offset + 24 + optional + sections * 40 <= os.fstat(stream.fileno()).st_size
                and int.from_bytes(pe[22:24], "little") & 0x2002 == 2
                and pe[92:94] in (b"\x02\0", b"\x03\0"), "expected x64 PE32+ application")


CWA = "/host/Payload/files.cwa"
ICD = "/host/.build/metal-vz-graphics-app-fte-ready-a1/icd-inputs.sha256"


def archive_pin():
    regular(ICD, 32768)
    with open(ICD, "rb") as sums:
        rows = sums.read(32769).splitlines()
    pins = [line[:64] for line in rows if line[64:] == b"  Payload/files.cwa"]
    require(len(pins) == 1 and re.fullmatch(b"[0-9a-f]{64}", pins[0]), "archive inventory")
    return pins[0].decode("ascii")


def stamp(st):
    return (st.st_dev, st.st_ino, st.st_mode, st.st_nlink, st.st_size, st.st_mtime_ns, st.st_ctime_ns)


def verify_mapped(path, item):
    # Authenticate the fixed host leaf via the opened fd, never via the app's
    # symlink. pread leaves stdin at zero for the guest's streaming sha256sum.
    size = item["bytes"]
    st = regular(path, size)
    require(st.st_size == size and stat.S_IMODE(st.st_mode) == 0o444, "mapped size or mode")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as source:
        require(stamp(os.fstat(fd)) == stamp(st) and os.fstatvfs(fd).f_flag & os.ST_RDONLY,
                "mapped source not read-only or changed")
        header = os.pread(fd, 4, 0)
        require(len(header) == min(4, size) and not header.startswith((b"MZ", b"\x7fELF", b"#!"))
                and header not in (b"\xfe\xed\xfa\xce", b"\xfe\xed\xfa\xcf", b"\xce\xfa\xed\xfe",
                                   b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"),
                "executable mapped asset")
        digest = subprocess.check_output([SUM], stdin=source, env={"LC_ALL": "C"})
        require(digest == (item["sha256"] + "  -\n").encode("ascii")
                and stamp(os.fstat(fd)) == stamp(st) == stamp(os.lstat(path)), "mapped asset changed")
    return stamp(st)


def application(kit, stage):
    root = os.path.dirname(CWA)
    require(os.path.realpath(CWA) == CWA and os.statvfs(root).f_flag & os.ST_RDONLY,
            "read-only application source")
    st = regular(CWA, 72 + MAX_MANIFEST + MAX_BYTES)
    require(stat.S_IMODE(st.st_mode) == 0o444, "archive mode")
    fd = os.open(CWA, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as source:
        require(stamp(st) == stamp(os.fstat(fd)) and os.fstatvfs(fd).f_flag & os.ST_RDONLY,
                "archive changed")
        head = source.read(72)
        n = int.from_bytes(head[4:8], "little")
        require(len(head) == 72 and 0 < n <= MAX_MANIFEST
                and (head[:4] == b"CWA1" or MAX_MAPPED > 0 and head[:4] == b"CWA2"), "CWA header")
        raw = source.read(n)
        require(len(raw) == n, "short manifest")
        doc = decode(raw, head[8:].decode("ascii"))
        # Host paths depend solely on the canonical list position, not the name.
        mapped = {name: os.path.join(root, f"d{i:03d}") for i, name in enumerate(doc.get("mapped", ()))}
        require(head[:4] == (b"CWA2" if mapped else b"CWA1")
                and 72 + n + body_size(doc["files"], mapped) == st.st_size, "CWA version or length")
        inventory = {"files.cwa", *(os.path.basename(path) for path in mapped.values())}
        require(set(os.listdir(root)) == inventory, "application source inventory")
        result = prepare(doc, source, kit, stage, mapped)
        require(stamp(os.lstat(CWA)) == stamp(st) == stamp(os.fstat(fd))
                and set(os.listdir(root)) == inventory,
                "archive replaced")
        return result


def unpack(source, app, files):
    for name in sorted(files):
        left = files[name]["bytes"]
        with open(os.path.join(app, name), "xb") as target:
            first = True
            while left:
                data = source.read(min(left, 256 << 10))
                require(data, "short asset")
                if first and name != "game.exe" and name.lower() not in SDL:
                    require(not data.startswith((b"MZ", b"\x7fELF", b"#!")), "executable asset")
                first = False
                target.write(data)
                left -= len(data)
            os.fchmod(target.fileno(), 0o444)
    require(not source.read(1), "CWA trailing data")


def prepare(doc, source, kit, stage, mapped):
    app = os.path.join(kit, "app")
    files = doc["files"].copy()
    require(os.path.realpath(app) == app and stat.S_IMODE(os.stat(app).st_mode) == 0o700
            and os.stat(app).st_uid == os.getuid(), "private app directory")
    if stage:
        require(not os.listdir(app), "app directory already used")
        space = os.statvfs(app)
        require(space.f_bavail * space.f_frsize >= body_size(files, mapped) + (128 << 20),
                "insufficient private scratch")
        for name in sorted(parents(files)):
            os.mkdir(os.path.join(app, name), 0o700)
        unpack(source, app, {name: item for name, item in files.items() if name not in mapped})
        for name, target in mapped.items():
            os.symlink(target, os.path.join(app, name))
    for dll, pin in DXVK.items():
        name = os.path.join(os.path.dirname(doc["entry"]), dll)
        src = os.path.join(kit, "dxvk26", dll)
        size = regular(src, 32 << 20).st_size
        if stage:
            install(src, os.path.join(app, name), size)
        files[name] = dict(bytes=size, sha256=pin)
    tree(app, files, mapped)
    for name in RUNNER:
        regular(os.path.join(kit, name), 1 << 20)
    compiler = {'files/lib/wine/aarch64-windows/d3dcompiler_47.dll': '56a38cd3420a958f4227aa256a4bbc6977eeaba96311b46df5be57f8c7b690c0', 'files/lib/wine/aarch64-windows/wined3d.dll': '50b73c8e12f7dd6e662d9f9636e36f002f454ff06c0f3b5fd9a7cff272f4db04'}
    for name in compiler:
        regular(os.path.join(kit, name), 128 << 20)
    pins = {**RUNNER, **compiler, CWA: archive_pin(),
            **{"app/" + name: info["sha256"] for name, info in files.items() if name not in mapped}}
    for name, (size, pin) in WAYLAND.items():
        require(regular(os.path.join(kit, name), size).st_size == size, "Wayland module size")
        pins[name] = pin
    checks = "".join(f"{pin}  {name}\n" for name, pin in pins.items()).encode("ascii")
    result = subprocess.run([SUM, "--strict", "--quiet", "-c", "-"], cwd=kit, input=checks,
                            env={"LC_ALL": "C"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    require(result.returncode == 0, "application or runtime digest mismatch")
    if mapped:
        checked = {target: verify_mapped(target, files[name]) for name, target in mapped.items()}
        # Earlier leaves must still name the files checked before later large reads.
        tree(app, files, mapped)
        require(all(stamp(os.lstat(path)) == identity for path, identity in checked.items()),
                "projection changed")
    entry = os.path.join(app, doc["entry"])
    x64(entry)
    cwd = app
    command = [kit + "/python/bin/python3.12", "-B", "-E", "-s", "-S",
               kit + "/proton", "runinprefix", entry, *doc["argv"]]
    return cwd, command


# CWI1/CWO1: a fixed private exchange, never a mounted filesystem. Keep this
# list in step with game_session/saves.rs. Do not walk the whole Wine profile.
SAVE_MAX = (8 << 20) - 72
SAVE_ROOTS = ("Saved Games", "Documents/My Games", "AppData/LocalLow",
              "AppData/Roaming/Godot/app_userdata")
SAVE_EXT = set("sav save dat json ini cfg bin xml res tres rpgsave rmmzsave bak slot profile settings prefs config".split())
SAVE_SKIP = {"steam", "valve", "steamapps", "userdata", "temp", "cache", "logs"}


def save_dir(parent, part, create=False):
    if create:
        try:
            os.mkdir(part, 0o700, dir_fd=parent)
        except FileExistsError:
            pass
    fd = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)
    if os.fstat(fd).st_uid != os.getuid():
        os.close(fd)
        raise ValueError("save directory")
    return fd


def save_path(root, parts, create=False):
    fd = os.dup(root)
    try:
        for part in parts:
            child = save_dir(fd, part, create)
            os.close(fd)
            fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise


def save_part(part):
    return (0 < len(part.encode("utf8")) <= 128 and not part.startswith(".")
            and not part.endswith((" ", ".")) and part.lower() not in SAVE_SKIP
            and not re.search(r'[\x00-\x1f\x7f-\x9f\\:<>"|?*]', part))


def save_entries(data):
    require(len(data) <= SAVE_MAX, "save size")
    rows, seen = [], set()
    pos = 0
    while pos < len(data):
        require(pos + 6 <= len(data) and len(rows) < 512, "save count")
        n = int.from_bytes(data[pos:pos+2], "little")
        size = int.from_bytes(data[pos+2:pos+6], "little")
        pos += 6
        require(n <= 512 and pos + n + size <= len(data), "save bounds")
        name = data[pos:pos+n].decode("utf8")
        parts = name.split("/")
        pos += n
        raw = data[pos:pos+size]
        pos += size
        require(len(parts) <= 12 and all(map(save_part, parts))
                and (any(name.startswith(r + "/") for r in SAVE_ROOTS)
                     or re.fullmatch(r"AppData/Local/[^/]+/Saved/(?:SaveGames|Config)/.+", name))
                and parts[-1].rpartition(".")[2].lower() in SAVE_EXT and "." in parts[-1]
                and name.lower() not in seen and not raw.startswith((b"MZ", b"\x7fELF", b"#!")),
                "save record")
        seen.add(name.lower())
        rows.append((parts, raw))
    require(not seen.intersection(parents(seen)), "save conflict")
    return rows


def save_restore(root, data):
    rows = save_entries(data)
    # Create real directories before Wine can map known folders elsewhere.
    for path in ("Saved Games", "Documents/My Games", "AppData/LocalLow"):
        os.close(save_path(root, path.split("/"), True))
    for parts, raw in rows:
        parent = save_path(root, parts[:-1], True)
        try:
            fd = os.open(parts[-1], os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                         0o600, dir_fd=parent)
            with os.fdopen(fd, "wb") as out:
                out.write(raw)
        finally:
            os.close(parent)


def save_capture(root):
    data = bytearray()
    visited = 0

    def walk(parent, prefix):
        nonlocal visited
        names = []
        with os.scandir(parent) as items:
            for item in items:
                visited += 1
                require(visited <= 4096, "save directory limit")
                if save_part(item.name):
                    names.append(item.name)
        for name in sorted(names):
            path = prefix + "/" + name
            info = os.stat(name, dir_fd=parent, follow_symlinks=False)
            if prefix == "AppData/Local":
                if stat.S_ISDIR(info.st_mode):
                    for leaf in ("SaveGames", "Config"):
                        visit(path + "/Saved/" + leaf)
                continue
            require(path.count("/") < 12, "save depth")
            if stat.S_ISDIR(info.st_mode):
                visit(path)
                continue
            if "." not in name or name.rpartition(".")[2].lower() not in SAVE_EXT:
                continue
            key = path.encode("utf8")
            require(stat.S_ISREG(info.st_mode) and info.st_uid == os.getuid() and info.st_nlink == 1
                    and len(key) <= 512 and len(data) + 6 + len(key) + info.st_size <= SAVE_MAX,
                    "save file")
            fd = os.open(name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=parent)
            with os.fdopen(fd, "rb") as source:
                require(stamp(info) == stamp(os.fstat(fd)), "save identity")
                raw = source.read(info.st_size + 1)
                require(len(raw) == info.st_size and stamp(info) == stamp(os.fstat(fd)), "save changed")
            data.extend(len(key).to_bytes(2, "little") + len(raw).to_bytes(4, "little") + key + raw)

    def visit(path):
        try:
            fd = save_path(root, path.split("/"))
        except FileNotFoundError:
            return
        try:
            walk(fd, path)
        finally:
            os.close(fd)

    for path in (*SAVE_ROOTS, "AppData/Local"):
        visit(path)
    save_entries(bytes(data))
    return bytes(data)


def save_digest(data):
    out = subprocess.check_output([SUM], input=data, env={"LC_ALL": "C"})
    require(re.fullmatch(b"[0-9a-f]{64}  -\n", out), "save checksum")
    return bytes.fromhex(out[:64].decode("ascii"))


def save_exchange(root, fd, phase):
    head = os.pread(fd, 72, 0)
    require(len(head) == 72 and head[:4] == b"CWI1" and re.fullmatch(b"[0-9a-f]{32}", head[4:36]),
            "save input")
    size = int.from_bytes(head[36:40], "little")
    require(size <= SAVE_MAX, "save capacity")
    if phase == "restore":
        data = os.pread(fd, size, 72)
        require(len(data) == size and save_digest(data) == head[40:], "save input digest")
        save_restore(root, data)
    else:
        require(phase == "capture", "save phase")
        data = save_capture(root)
        # Publish the success marker last. An interrupted write is never input.
        require(os.pwrite(fd, data, 72) == len(data), "save body")
        os.fsync(fd)
        out = b"CWO1" + head[4:36] + len(data).to_bytes(4, "little") + save_digest(data)
        require(os.pwrite(fd, out, 0) == len(out), "save completion")
        os.fsync(fd)


def main(phase):
    require(phase in ("stage", "dispatch", "restore", "capture") and sys.platform == "linux" and sys.flags.isolated
            and sys.flags.no_site and sys.dont_write_bytecode
            and os.getuid() == os.geteuid() == os.getgid() == os.getegid() == 65534 and not os.getgroups(),
            "expected unprivileged Ready guest")
    app = os.getcwd()
    require(re.fullmatch(r"/tmp/g2-proton\.[A-Za-z0-9]{8}/kit/app", app)
            and os.statvfs("/host").f_flag & os.ST_RDONLY
            and os.listdir("/sys/class/net") == ["lo"], "private offline staging only")
    kit = os.path.dirname(app)
    state = os.path.dirname(kit)
    python = kit + "/python/bin/python3.12"
    unix = kit + "/files/lib/wine/aarch64-unix"
    require(sys.executable == python and os.path.realpath(python) == python
            and os.environ.get("HOME") == state + "/home" and os.environ.get("PATH") == "/usr/bin:/bin"
            and os.environ.get("LD_LIBRARY_PATH") == f"{unix}:{state}/addon/usr/lib:{kit}/arm-libs:/usr/lib",
            "wrong UMU interpreter or environment")
    if phase in ("restore", "capture"):
        pfx = kit + "/files/share/default_pfx_arm64"
        user = pfx + "/drive_c/users/steamuser"
        require(os.path.realpath(state + "/compat/pfx") == pfx and os.path.realpath(user) == user
                and stat.S_ISBLK(os.fstat(6).st_mode) and os.path.samestat(os.fstat(6), os.stat("/dev/vdb")),
                "private profile")
        root = save_dir(None, user)
        try:
            save_exchange(root, 6, phase)
        finally:
            os.close(root)
        return
    cwd, command = application(kit, phase == "stage")
    if phase == "stage":
        return
    env = os.environ
    runtime = env.get("XDG_RUNTIME_DIR", "")
    display = runtime + "/wayland-coast"
    require(re.fullmatch(r"/run/g2-efte\.[A-Za-z0-9]{8}", runtime)
            and env.get("WAYLAND_DISPLAY") == display and stat.S_ISSOCK(os.lstat(display).st_mode)
            and os.lstat(display).st_uid == os.getuid()
            and not {"DISPLAY", "WAYLAND_SOCKET", "CW_PRIMARY_FD", "LD_PRELOAD"} & env.keys()
            and env.get("PROTON_USE_ARM64") == "1" and env.get("WINEPREFIX") == state + "/compat/pfx/"
            and env.get("WINESERVER") == kit + "/files/bin-arm64/wineserver"
            and env.get("WINELOADER") == unix + "/wine"
            and env.get("WINEDLLOVERRIDES") == 'mscoree,mshtml,winemenubuilder.exe,winedbg.exe,winex11.drv=;winewayland.drv=b;vulkan-1,winevulkan,d3dcompiler_47=b;dxgi,d3d11=n'
            and env.get("VK_DRIVER_FILES") == "/usr/share/vulkan/icd.d/virtio_icd.json",
            "expected private Ready display and UMU environment")
    # Replace this interpreter, preserving timeout -> Python -> Wine parentage.
    os.chdir(cwd)
    os.execv(python, command)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("expected stage|dispatch")
    try:
        main(*sys.argv[1:])
    except (OSError, ValueError, TypeError, RecursionError, subprocess.CalledProcessError) as error:
        sys.exit("CWA refused: " + type(error).__name__)
