"""Build the GTK guests offline from gtk.py's initrd library entries."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

SOURCE = Path(__file__).resolve().with_suffix(".c")
LIBRARIES = ("libgtk-3.so.0", "libgdk-3.so.0", "libgobject-2.0.so.0",
             "libcairo.so.2", "libc.so.6")


def build(cache: Path, libraries: dict[str, bytes], *, menu=False, tree=False, audio=False) -> bytes:
    """Return a Linux AArch64 PIE for /gtk-app, using only the supplied DSOs."""
    clang = shutil.which("clang")
    linker = shutil.which("ld.lld")
    if not clang or not linker:
        raise ValueError("clang and ld.lld required for the GTK fixture")
    source = SOURCE.with_name("gtk_menu.c") if menu else SOURCE
    names = LIBRARIES
    if tree:
        source = SOURCE.with_name("gtk_subsurface.c")
        names += ("libwayland-client.so.0",)
    elif not menu:
        names += ("libgdk_pixbuf-2.0.so.0",)
    if audio:
        names += ("libasound.so.2",)
    with tempfile.TemporaryDirectory(dir=cache) as tmp:
        directory = Path(tmp).resolve()
        env = {"LC_ALL": "C", "HOME": str(directory), "TMPDIR": str(directory),
               "PATH": os.environ.get("PATH", os.defpath)}
        for name in names:
            (directory / name).write_bytes(libraries["lib/" + name])
        subprocess.run([clang, "--target=aarch64-linux-gnu", "-std=c11", "-nostdinc",
                        "-O2", "-fPIE", "-Wall", "-Wextra", "-Werror",
                        f"-DCW_AUDIO={int(audio)}", "-c", str(source), "-o", "windows.o"],
                       cwd=directory, env=env, check=True, timeout=30)
        subprocess.run([linker, "-m", "aarch64elf", "-pie", "-z", "now", "-e", "_start",
                        "--dynamic-linker=/lib/ld-linux-aarch64.so.1",
                        "-o", "gtk-app", "windows.o", *names],
                       cwd=directory, env=env, check=True, timeout=30)
        return (directory / "gtk-app").read_bytes()
