"""Match a specific local vkQuake build with the offline ARM64 dependencies."""
import hashlib
import re
from Paths import checked

# LibreQuake v0.09-beta lite (gameplay only), Arch Linux ARM SDL3 3.4.22-1,
# xkbcommon 1.13.3-1. The binary is built separately from source on a clone.
FIXTURE = {
    "id1/pak0.pak": "0dd895a425e75d9908025dcfe340f75f5b8166ada68b2d7ee54d8d91d29378ff",
    "id1/pak1.pak": "28423c01836341d9e3c6465b407a44ae94e4e29e954544a67739686850e39365",
    "lib/usr/lib/libSDL3.so.0.4.22": "7321c6d5e81a26ee31c929ee8b7d71b0d5117b447d0addab61e457883ea4a520",
    "lib/usr/lib/libxkbcommon.so.0.13.3": "43a31c6b983d972ba24eef78e4d022dc60fce08dfb8a51b352248a5e170f2227",
}


def files(root, engine_hash):
    if not re.fullmatch("[0-9a-f]{64}", engine_hash):
        raise ValueError("expected SHA256 of locally built ARM64 vkQuake")
    names = ["Games/kit.py", "Games/play.sh", "Games/cwprobe.cfg"]
    for name, digest in {**FIXTURE, "vkquake": engine_hash}.items():
        path = checked(root / ".build/play" / name)
        if not 256 < path.stat().st_size <= 64 << 20:
            raise ValueError("unexpected game file size: " + name)
        with path.open("rb") as f:
            if hashlib.file_digest(f, "sha256").hexdigest() != digest:
                raise ValueError("game input changed: " + name)
            if name == "vkquake":
                f.seek(0)
                header = f.read(20)
                if header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\xb7\0":
                    raise ValueError("expected little-endian ARM64 ELF")
        names.append(str(path.relative_to(root)))
    return names
