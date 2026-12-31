"""Offline diskless sound fixture. Run python3 -B tests/surface/vm/sound.py for Image."""
from contextlib import contextmanager
import hashlib
import lzma
import os
from pathlib import Path
import stat
import sys
import tarfile


CACHE = Path(__file__).resolve().parents[3] / "target/sound-debs"
RELEASE = "6.12.117+deb13-arm64"
# deb.debian.org/debian/pool/main/l/linux-signed-arm64/ (Debian arm64 Packages)
DEB = f"linux-image-{RELEASE}_6.12.117-1_arm64.deb"
DEB_SHA256 = "73805585385c78e048e63fdfba66da36bab724c2cdebd96a3055a8a4f1ae287a"
DEB_SIZE = 93_443_312
DATA_XZ_SIZE = 93_305_228
KERNEL = "0c57da85c644612106cba32d3528151c73b752ad72eb0f20b898f677406e5e65"
IMAGE_SIZE = 37_732_288

# The diskless boot needs early randomness for the PID 1 readiness token.
# VirtIO PCI, console and devtmpfs are built in. Load signed modules in order.
MODULES = {
    "drivers/char/hw_random/virtio-rng.ko": (14678, "d87d08cc52d2220cff1f53e53555e3229e3cffa0f53956e7b0c6fd85ff56a06b"),
    "sound/soundcore.ko": (22359, "8734f5397ca1ab970c9c474efc882404fe2be1c7b8241ae5ce3f829706d95093"),
    "sound/core/snd.ko": (203175, "dc6b6dffbb57e13048242227b2d86babd3ada1a945fcd115f1953ed21f3f924f"),
    "sound/core/snd-timer.ko": (77568, "7765d019518f133ce86bd1bb5cf7de983d488a8314832cc8d7bf6e79e196fcb0"),
    "sound/core/snd-pcm.ko": (260312, "f7a55a1178fac41948db862d8189ea2e62bbc2f803f111da4d3d93495a27175c"),
    "sound/virtio/virtio_snd.ko": (84775, "31630ea619c383c2ab91b618a4fb970273d113b1efa5628ddc4a3ee081505d49"),
}

ALSA = ("debian/pool/main/a/alsa-lib/libasound2t64_1.2.14-1+deb13u1_arm64.deb",
        "9c808d819ccddc37c793dd3186c2ecd858b2feb2474cebb883f70386e7890d39",
        [("./usr/lib/aarch64-linux-gnu/libasound.so.2.0.0", "lib/libasound.so.2")])


def fixture(terminal):
    yield from modules()
    yield from terminal["package_files"](CACHE, *ALSA)
    yield "alsa.conf", stat.S_IFREG | 0o444, b"pcm.cwqa { type hw card 0 device 0 }\n"


@contextmanager
def _directory():
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    target = os.open(CACHE.parent, flags)
    try:
        directory = os.open(CACHE.name, flags, dir_fd=target)
        try:
            yield directory
        finally:
            os.close(directory)
    finally:
        os.close(target)


@contextmanager
def _regular(directory, name, size):
    fd = os.open(name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW, dir_fd=directory)
    with os.fdopen(fd, "rb") as source:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_size != size:
            raise ValueError(f"unexpected file or size: {name}")
        yield source


def _verify(source, size, digest, output=None):
    sha = hashlib.sha256()
    while size:
        block = source.read(min(size, 256 << 10))
        if not block:
            raise ValueError("truncated sound fixture")
        if digest == KERNEL and size == IMAGE_SIZE and block[56:60] != b"ARM\x64":
            raise ValueError("missing arm64 Image magic")
        sha.update(block)
        if output is not None:
            output.write(block)
        size -= len(block)
    if sha.hexdigest() != digest:
        raise ValueError("unexpected sound fixture SHA-256")


@contextmanager
def _archive(directory):
    with _regular(directory, DEB, DEB_SIZE) as package:
        _verify(package, DEB_SIZE, DEB_SHA256)
        # In this exact ar, data.tar.xz is the last member. Stream from the
        # verified descriptor without unpacking control files or staging a tar.
        package.seek(-DATA_XZ_SIZE - 60, os.SEEK_END)
        header = package.read(60)
        if header[:16].rstrip() != b"data.tar.xz" or int(header[48:58]) != DATA_XZ_SIZE:
            raise ValueError("unexpected Debian data member")
        with tarfile.open(fileobj=package, mode="r|xz", bufsize=64 << 10) as archive:
            yield archive


def modules():
    """Return only the root-level, uncompressed .ko entries for archive()."""
    base = f"./usr/lib/modules/{RELEASE}/kernel/"
    wanted = {base + path + ".xz": path for path in MODULES}
    result = {}
    with _directory() as directory, _archive(directory) as archive:
        for entry in archive:
            if entry.offset_data + entry.size > 180_000_000:
                raise ValueError("oversized Debian archive")
            path = wanted.get(entry.name)
            if path is None:
                continue
            if path in result or not entry.isfile() or not 0 < entry.size <= 64 << 10:
                raise ValueError(f"unexpected module member: {entry.name}")
            size, digest = MODULES[path]
            decoder = lzma.LZMADecompressor(format=lzma.FORMAT_XZ, memlimit=16 << 20)
            data = decoder.decompress(archive.extractfile(entry).read(), max_length=size + 1)
            if (len(data) != size or not decoder.eof or decoder.unused_data
                    or hashlib.sha256(data).hexdigest() != digest):
                raise ValueError(f"unexpected kernel module: {path}")
            result[path] = data
    if result.keys() != MODULES.keys():
        raise ValueError("missing sound modules")
    return [(Path(path).name, stat.S_IFREG | 0o444, result[path]) for path in MODULES]


def _extract(directory, output):
    with _archive(directory) as archive:
        for entry in archive:
            if entry.offset_data + entry.size > 40 << 20:
                break
            if entry.name == f"./boot/vmlinuz-{RELEASE}":
                if not entry.isfile() or entry.size != IMAGE_SIZE:
                    raise ValueError("unexpected Debian kernel member")
                # EFI-stubbed (MZ) but already an uncompressed arm64 Image.
                _verify(archive.extractfile(entry), IMAGE_SIZE, KERNEL, output)
                return
    raise ValueError("missing Debian kernel")


def prepare():
    with _directory() as directory:
        try:
            with _regular(directory, "Image", IMAGE_SIZE) as existing:
                _verify(existing, IMAGE_SIZE, KERNEL)
        except FileNotFoundError:
            # Publish complete bytes only. link fails if another writer won.
            temp = f".Image-{os.getpid()}"
            fd = os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o444, dir_fd=directory)
            try:
                with os.fdopen(fd, "wb") as output:
                    _extract(directory, output)
                os.link(temp, "Image", src_dir_fd=directory, dst_dir_fd=directory)
            finally:
                os.unlink(temp, dir_fd=directory)
    return CACHE / "Image"


if __name__ == "__main__":
    if len(sys.argv) != 1:
        sys.exit("usage: python3 -B tests/surface/vm/sound.py")
    print(prepare())
