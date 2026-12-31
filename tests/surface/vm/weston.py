"""Pinned Debian clients. Never install packages, execute scripts or mount host directories."""
import hashlib
import io
from pathlib import Path
import shutil
import stat
import subprocess
import tarfile

# SHA-256 values published at packages.debian.org/trixie/<arch>/<package>/download.
LIB = "./usr/lib/aarch64-linux-gnu/"
PACKAGES = [
    ("debian/pool/main/w/weston/weston_14.0.2-1_arm64.deb",
     "712a752afbef1c0b75fd199ed2de87f9c225ffe4f03845bbf601add3df89a5a3",
     [("./usr/bin/weston-simple-shm", "weston-simple-shm")]),
    ("debian/pool/main/w/wayland/libwayland-client0_1.23.1-3_arm64.deb",
     "8abdc649e46470548c545f827e16f52e1bc16d05d4a3794e6dedb2d74ce58c9a",
     [(LIB + "libwayland-client.so.0.23.1", "lib/libwayland-client.so.0")]),
    ("debian/pool/main/libf/libffi/libffi8_3.4.8-2_arm64.deb",
     "d84a783b818f2386627604e64b793eb4ac5bb9ea1ba321a194a1c9c82fe09a01",
     [(LIB + "libffi.so.8.1.4", "lib/libffi.so.8")]),
    ("debian-security/pool/updates/main/g/glibc/libc6_2.41-12+deb13u6_arm64.deb",
     "ebcfd639bfc151e63d4826ea573aebc2a1cda2e0558b544fe712ea0fbd58ac30",
     [(LIB + "ld-linux-aarch64.so.1", "lib/ld-linux-aarch64.so.1"),
      (LIB + "libc.so.6", "lib/libc.so.6")]),
]


AMD64 = {
    "weston_14.0.2-1_amd64.deb": "cb2cddfc082a6f14d15e4682cdbb9778439f9b89123ed41356f108ccb3ebb48e",
    "libwayland-client0_1.23.1-3_amd64.deb": "d1607e1db1a7c5378a2e5c6ae7b20f64dc6acf134f953d84a7f5204b74339f33",
    "libffi8_3.4.8-2_amd64.deb": "0ebdc340de33333639c3c63874cd4b15ac2e83dfa1ef3053b7eefaf4919f4f68",
    "libc6_2.41-12+deb13u6_amd64.deb": "e9bb3497fa0def62266ef6300d07ce830ef52d52922352723417d3719ef87f0e",
}
# Uncompressed modules for the same signed-off kernel as the diskless fixture.
MODULES = {
    "fuse.ko": "98ca6b95e0ff6ad1c81504e43f4499d66748b9b18ae8edfcc272baea4edce70b",
    "virtiofs.ko": "1b72fd0dbccc56a8786ccb532490287e57cd765ec9094d9180d076290432c382",
}


def translated_member(member, destination):
    member = member.replace(LIB, "./usr/lib/x86_64-linux-gnu/")
    if member.endswith("/ld-linux-aarch64.so.1"):
        return "./usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2", "lib64/ld-linux-x86-64.so.2"
    return member, destination


def files(cache, modules=None):
    yield "tmp", stat.S_IFDIR | 0o1777, b""
    yield "lib", stat.S_IFDIR | 0o755, b""
    machine = 183  # EM_AARCH64
    if modules is not None:
        machine = 62  # EM_X86_64
        yield "lib64", stat.S_IFDIR | 0o755, b""
        for name, expected in MODULES.items():
            path = modules / name
            if (path.resolve(strict=True) != path or not path.is_file() or
                    not 0 < path.stat().st_size <= 16 << 20):
                raise ValueError(f"expected pinned module {name}")
            data = path.read_bytes()
            if hashlib.sha256(data).hexdigest() != expected:
                raise ValueError(f"unexpected kernel module {name}")
            yield name, stat.S_IFREG | 0o400, data
    for path, sha256, members in PACKAGES:
        if modules is not None:
            path = path.replace("_arm64.deb", "_amd64.deb")
            sha256 = AMD64[Path(path).name]
            members = [translated_member(*m) for m in members]
        source = cache / Path(path).name
        if (source.resolve(strict=False) != source or not source.is_file()
                or source.stat().st_size > 8 << 20):
            raise ValueError(f"Place https://deb.debian.org/{path} in {cache}")
        deb = source.read_bytes()
        if hashlib.sha256(deb).hexdigest() != sha256:
            raise ValueError(f"unexpected Debian package: {source.name}")
        blob = subprocess.check_output(["/usr/bin/tar", "-xOf", "-", "data.tar.xz"],
                                       input=deb, timeout=30)
        with tarfile.open(fileobj=io.BytesIO(blob), mode="r:xz") as archive:
            for member, destination in members:
                entry = archive.getmember(member)
                if not entry.isfile() or not 0 < entry.size < 4 << 20:
                    raise ValueError("unexpected package member")
                payload = archive.extractfile(entry).read()
                if payload[:6] != b"\x7fELF\x02\x01" or int.from_bytes(payload[18:20], "little") != machine:
                    raise ValueError(f"wrong ELF architecture: {member}")
                yield destination, stat.S_IFREG | 0o755, payload
    # Host builds a real expanded map, never a copy of the user's current layout.
    compiler = shutil.which("xkbcli")
    if not compiler:
        raise ValueError("xkbcli required for the keyboard fixture")
    keymap = subprocess.check_output([compiler, "compile-keymap", "--layout", "us"],
                                     timeout=15, env={"LC_ALL": "C", "PATH": "/usr/bin:/bin"})
    if not keymap.startswith(b"xkb_keymap {") or b"\0" in keymap or len(keymap) >= 1 << 20:
        raise ValueError("invalid XKB map")
    yield "example.xkb", stat.S_IFREG | 0o444, keymap + b"\0"
