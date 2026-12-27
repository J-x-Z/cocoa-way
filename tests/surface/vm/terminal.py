"""Offline ARM64 Weston terminal fixture. No shell, package scripts or host fonts."""
import hashlib
import io
from pathlib import Path
import runpy
import stat
import subprocess
import tarfile

WESTON = runpy.run_path(str(Path(__file__).with_name("weston.py")))
LIB = WESTON["LIB"]
BASE = {Path(path).name.split("_")[0]: (path, digest)
        for path, digest, _ in WESTON["PACKAGES"]}

# Debian trixie main/binary-arm64/Packages.xz SHA-256, from the HTTPS InRelease:
# 5b9a010e6730e4019e90fcb81c92ad59f061955890d691b7d111637d3f8d3dab (13.8)
# trixie-security: 0690eeaff19960dc6a5e21b1e83aabbf7ccd5e43483bae28e52fdd9963838c69
# Only the DT_NEEDED closure. Store regular files under their SONAME, never links.
LIBRARIES = [
    (*BASE["libc6"], [("libm.so.6", "libm.so.6")]),
    ("debian/pool/main/g/gcc-14/libatomic1_14.2.0-19_arm64.deb",
     "7ccff90234484bf21ae5ecb79d25b6a84b2f4038f65dd139085b2e3a937cd8dc",
     [("libatomic.so.1.2.0", "libatomic.so.1")]),
    ("debian/pool/main/u/util-linux/libblkid1_2.41.5-0+deb13u1_arm64.deb",
     "d7d122b4c7a0a8ae6135a1687c9c4ce80a88f9e498c01998f634dd32caab9016",
     [("libblkid.so.1.1.0", "libblkid.so.1")]),
    ("debian/pool/main/b/brotli/libbrotli1_1.1.0-2+deb13u1_arm64.deb",
     "a8caceeddd3a407888234ef488e0a773299e05fac703c8695166a0a9bc86587f",
     [("libbrotlicommon.so.1.1.0", "libbrotlicommon.so.1"),
      ("libbrotlidec.so.1.1.0", "libbrotlidec.so.1")]),
    ("debian/pool/main/b/bzip2/libbz2-1.0_1.0.8-6_arm64.deb",
     "3537fe4fc577a60c8a9568873cd577db7ebc135eb8bb1825f18caf8972d9d2f2",
     [("libbz2.so.1.0.4", "libbz2.so.1.0")]),
    ("debian/pool/main/c/cairo/libcairo2_1.18.4-1+b1_arm64.deb",
     "de0e190f4566b51942387fb84fe85f064d23da896b8e2080930d53879a11630d",
     [("libcairo.so.2.11804.4", "libcairo.so.2")]),
    ("debian/pool/main/libd/libdatrie/libdatrie1_0.2.13-3+b1_arm64.deb",
     "d513d0602836c4df782c15dc9472c17ab5a815343aabc9ebe7dc9604c0acfaa0",
     [("libdatrie.so.1.4.0", "libdatrie.so.1")]),
    ("debian/pool/main/e/expat/libexpat1_2.9.0-1~deb13u1_arm64.deb",
     "d9e1c50fcdad079fe16d77f1578adcc763be1bf7f2da7fa8adca7010b0c84c83",
     [("libexpat.so.1.13.0", "libexpat.so.1")]),
    ("debian/pool/main/f/fontconfig/libfontconfig1_2.15.0-2.3_arm64.deb",
     "872781cf62926b68c34a4302a3caae334ff8d4d83a2b2477f8fb454460aadc99",
     [("libfontconfig.so.1.12.1", "libfontconfig.so.1")]),
    ("debian/pool/main/f/freetype/libfreetype6_2.13.3+dfsg-1+deb13u2_arm64.deb",
     "e743a5b04183fcc2fc8347abadcecb30c82528012bd446f8168195bd1552721a",
     [("libfreetype.so.6.20.2", "libfreetype.so.6")]),
    ("debian/pool/main/f/fribidi/libfribidi0_1.0.16-1_arm64.deb",
     "5f5bfdf6ef126b0a38f8ebb8751cbbb845fe2cd4e1dd5258d241be243e09897f",
     [("libfribidi.so.0.4.0", "libfribidi.so.0")]),
    ("debian/pool/main/g/glib2.0/libglib2.0-0t64_2.84.4-3~deb13u5_arm64.deb",
     "d446f0ea85fb9dc411219ce861e59e5eabe1981c796918771a7d2aa97cc72481",
     [("libgio-2.0.so.0.8400.4", "libgio-2.0.so.0"),
      ("libglib-2.0.so.0.8400.4", "libglib-2.0.so.0"),
      ("libgmodule-2.0.so.0.8400.4", "libgmodule-2.0.so.0"),
      ("libgobject-2.0.so.0.8400.4", "libgobject-2.0.so.0")]),
    ("debian/pool/main/g/graphite2/libgraphite2-3_1.3.14-2+deb13u1_arm64.deb",
     "b0c3414b113de62be1dc28fa2c899ac0856256e2f094d92c36c3275a5053311a",
     [("libgraphite2.so.3.2.1", "libgraphite2.so.3")]),
    ("debian/pool/main/h/harfbuzz/libharfbuzz0b_10.2.0-1+deb13u1_arm64.deb",
     "3ff928f981b54b491ee12e4cf68558cc5d61c652bdab276cd4c4c3fbbcee16ca",
     [("libharfbuzz.so.0.61020.0", "libharfbuzz.so.0")]),
    ("debian/pool/main/libj/libjpeg-turbo/libjpeg62-turbo_2.1.5-4_arm64.deb",
     "e4989073bb0bac8a6ec043c7adb80e1dfe601d8552233da48bb24ab45d1a1d4a",
     [("libjpeg.so.62.3.0", "libjpeg.so.62")]),
    ("debian/pool/main/u/util-linux/libmount1_2.41.5-0+deb13u1_arm64.deb",
     "14e2d555459f3c0b1442bb49dd2d266ea202a003198c86f65508a1dbfaa18732",
     [("libmount.so.1.1.0", "libmount.so.1")]),
    ("debian/pool/main/p/pango1.0/libpango-1.0-0_1.56.3-1_arm64.deb",
     "5c5c6061afdff84a76418c9c2cf8bd4f3b6174aa7bf39ddf58bfa7702a59d3f2",
     [("libpango-1.0.so.0.5600.3", "libpango-1.0.so.0")]),
    ("debian/pool/main/p/pango1.0/libpangocairo-1.0-0_1.56.3-1_arm64.deb",
     "1bb68c8dfa0f829cf9834a2dec4af49f82a8dd211e3a9c1fa0446b3f32fa6991",
     [("libpangocairo-1.0.so.0.5600.3", "libpangocairo-1.0.so.0")]),
    ("debian/pool/main/p/pango1.0/libpangoft2-1.0-0_1.56.3-1_arm64.deb",
     "f0e32d579c7b40dee0ed43355dd832857cf5d477cfb50b0bda56097eca8a81c0",
     [("libpangoft2-1.0.so.0.5600.3", "libpangoft2-1.0.so.0")]),
    ("debian/pool/main/p/pcre2/libpcre2-8-0_10.46-1~deb13u3_arm64.deb",
     "1a02b7129990690ea095fd35d7ace6853742923d158019e1fb4ef27efd2c51a7",
     [("libpcre2-8.so.0.14.0", "libpcre2-8.so.0")]),
    ("debian/pool/main/p/pixman/libpixman-1-0_0.44.0-3_arm64.deb",
     "b502cd8b1ece222f42b44c42c33a300d84152c20089660167b9422ad2ebb6132",
     [("libpixman-1.so.0.44.0", "libpixman-1.so.0")]),
    ("debian/pool/main/libp/libpng1.6/libpng16-16t64_1.6.48-1+deb13u6_arm64.deb",
     "57177299a638e30032a7191cc32a1b25fe4de7565164d770685d6d7f56771317",
     [("libpng16.so.16.48.0", "libpng16.so.16")]),
    ("debian/pool/main/libs/libselinux/libselinux1_3.8.1-1_arm64.deb",
     "fc13da4c7783b8f4361d92ef1045931f298d1b0ac78ed1a85c2232615f49fc6f",
     [("libselinux.so.1", "libselinux.so.1")]),
    ("debian/pool/main/libw/libwebp/libsharpyuv0_1.5.0-0.1_arm64.deb",
     "5a37f40f806df4b67a2bdaa750add7a9ff29abd3119a8ceac773b886cbf3d9f9",
     [("libsharpyuv.so.0.1.1", "libsharpyuv.so.0")]),
    ("debian/pool/main/libt/libthai/libthai0_0.1.29-2+b1_arm64.deb",
     "4ea5b9d09449023a30e4d5237b8a69e19d6b3e576e36570818c87a093e2b5eec",
     [("libthai.so.0.3.1", "libthai.so.0")]),
    ("debian/pool/main/w/wayland/libwayland-cursor0_1.23.1-3_arm64.deb",
     "824c1ca46458530a670bfd003f1c083e66e395e1800c294a22af38641ccdc11a",
     [("libwayland-cursor.so.0.23.1", "libwayland-cursor.so.0")]),
    ("debian/pool/main/libw/libwebp/libwebp7_1.5.0-0.1_arm64.deb",
     "d5ebdb920770ee135c4e319babb2bcef61e9f37283a37a8cb4e673769dd0d676",
     [("libwebp.so.7.1.10", "libwebp.so.7")]),
    ("debian/pool/main/libx/libx11/libx11-6_1.8.12-1_arm64.deb",
     "646f2d3f2165c8eebceb7f4aaca31e97a818bb11a045964833a9f764b738bac2",
     [("libX11.so.6.4.0", "libX11.so.6")]),
    ("debian/pool/main/libx/libxau/libxau6_1.0.11-1_arm64.deb",
     "ac1061728670f4626adaa1288953a0e6fb801c9cae72ee1c3231e63e2609d23a",
     [("libXau.so.6.0.0", "libXau.so.6")]),
    ("debian/pool/main/libx/libxcb/libxcb-render0_1.17.0-2+b1_arm64.deb",
     "7d6faf0afad0b27a047bbf320bf80999e94b7e6a0f73e42069e8b08958910466",
     [("libxcb-render.so.0.0.0", "libxcb-render.so.0")]),
    ("debian/pool/main/libx/libxcb/libxcb-shm0_1.17.0-2+b1_arm64.deb",
     "e9e871dc5d2f9265eb5d3028f0d0545cb6f8b748a68997b4c43f5a9416c7ead7",
     [("libxcb-shm.so.0.0.0", "libxcb-shm.so.0")]),
    ("debian/pool/main/libx/libxcb/libxcb1_1.17.0-2+b1_arm64.deb",
     "d0178198e80ed4cacdececabe2c112ec88c7a9258cc11a55b8e267ab14a90d82",
     [("libxcb.so.1.1.0", "libxcb.so.1")]),
    ("debian/pool/main/libx/libxdmcp/libxdmcp6_1.1.5-1_arm64.deb",
     "e10bbb0802181992ecf091e9425171850eee16068729c109214ba4924f81fb52",
     [("libXdmcp.so.6.0.0", "libXdmcp.so.6")]),
    ("debian/pool/main/libx/libxext/libxext6_1.3.4-1+b3_arm64.deb",
     "27cf208c6d2924b22ed3b9ceff304b992e1f07ef7b0ef00239585595581dac99",
     [("libXext.so.6.4.0", "libXext.so.6")]),
    ("debian/pool/main/libx/libxkbcommon/libxkbcommon0_1.7.0-2_arm64.deb",
     "866888d3cfeb32388dd88a2615c4f78ebf8dd7b272821a83494cba260d8fa7d1",
     [("libxkbcommon.so.0.0.0", "libxkbcommon.so.0")]),
    ("debian/pool/main/libx/libxrender/libxrender1_0.9.12-1_arm64.deb",
     "28396c96e460288d5851913121b053609f7ff34f996d78d7a38c1d2b6ab9f006",
     [("libXrender.so.1.3.0", "libXrender.so.1")]),
    ("debian/pool/main/z/zlib/zlib1g_1.3.dfsg+really1.3.1-1+deb13u1_arm64.deb",
     "0e41b3d7ad8ad7fcd36dd4d61ca91a70018478fc4af652e044f4be770784ddff",
     [("libz.so.1.3.1", "libz.so.1")]),
]

ICONS = ("icon_window.png", "sign_close.png", "sign_maximize.png", "sign_minimize.png")
FONTS = ("DejaVuSansMono.ttf", "DejaVuSansMono-Bold.ttf")
LOCALE = "usr/lib/locale/C.utf8"
CATEGORIES = ("LC_ADDRESS", "LC_COLLATE", "LC_CTYPE", "LC_IDENTIFICATION", "LC_MEASUREMENT",
              "LC_MESSAGES/SYS_LC_MESSAGES", "LC_MONETARY", "LC_NAME", "LC_NUMERIC",
              "LC_PAPER", "LC_TELEPHONE", "LC_TIME")
COMPOSE = "usr/share/X11/locale/en_US.UTF-8/Compose"
FONTCONFIG = b"""<?xml version="1.0"?>
<fontconfig>
  <dir>/usr/share/fonts</dir>
  <cachedir>/tmp/fontconfig</cachedir>
</fontconfig>
"""

# foot 1.21 requires wl_subcompositor. Weston 14's SHM terminal only needs
# the existing toplevel, and --shell=/absolute/helper uses execl without a shell.
PACKAGES = [
    (*BASE["weston"],
     [("./usr/bin/weston-terminal", "weston-terminal")] +
     [("./usr/share/weston/" + name, "usr/share/weston/" + name) for name in ICONS]),
    ("debian/pool/main/f/fonts-dejavu/fonts-dejavu-mono_2.37-8_all.deb",
     "3003e98a5debfdeadc7040a7f715fe9fe6fb67f68deacf6049b54e30f07fc014",
     [("./usr/share/fonts/truetype/dejavu/" + name, "usr/share/fonts/" + name)
      for name in FONTS]),
    ("debian-security/pool/updates/main/g/glibc/libc-bin_2.41-12+deb13u6_arm64.deb",
     "4974b72a1dbe563e3331c9072a670707773bd4c416cb06d3aad7c1962703e468",
     [(f"./{LOCALE}/{name}", f"{LOCALE}/{name}") for name in CATEGORIES]),
    ("debian/pool/main/libx/libx11/libx11-data_1.8.12-1_all.deb",
     "c54f87069888f80ba4da586da6147d74c7598ccdd8b90906dbc4271fa414c738",
     [("./" + COMPOSE, COMPOSE)]),
]
PACKAGES.extend((path, digest, [(LIB + member, "lib/" + soname) for member, soname in members])
                for path, digest, members in LIBRARIES)


def package_files(cache, path, digest, members):
    source = cache / Path(path).name
    if (source.resolve(strict=False) != source or not source.is_file()
            or not 0 < source.stat().st_size <= 8 << 20):
        raise ValueError(f"Place https://deb.debian.org/{path} in {cache}")
    deb = source.read_bytes()
    if hashlib.sha256(deb).hexdigest() != digest:
        raise ValueError(f"unexpected Debian package: {source.name}")
    blob = subprocess.check_output(["/usr/bin/tar", "-xOf", "-", "data.tar.xz"],
                                   input=deb, timeout=30)
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:xz") as archive:
        for member, destination in members:
            entry = archive.getmember(member)
            if not entry.isfile() or not 0 < entry.size < 4 << 20:
                raise ValueError(f"unexpected package member: {member}")
            payload = archive.extractfile(entry).read()
            executable = destination == "weston-terminal" or destination.startswith("lib/")
            if executable and (payload[:6] != b"\x7fELF\x02\x01" or payload[18:20] != b"\xb7\x00"):
                raise ValueError(f"wrong ELF architecture: {member}")
            yield destination, stat.S_IFREG | (0o755 if executable else 0o444), payload


def files(cache):
    # /weston-simple-shm is also the PID 1 mode selector. Never include both.
    for entry in WESTON["files"](cache):
        if entry[0] != "weston-simple-shm":
            yield entry
    # archive() supplies usr and usr/share. libxkbcommon needs an include
    # directory even with the bridge's fully expanded /example.xkb.
    for directory in ("etc", "etc/fonts", "usr/share/fonts", "usr/share/weston",
                      "usr/share/X11", "usr/share/X11/xkb", "usr/share/X11/locale",
                      "usr/share/X11/locale/en_US.UTF-8", "usr/lib", "usr/lib/locale",
                      LOCALE, LOCALE + "/LC_MESSAGES"):
        yield directory, stat.S_IFDIR | 0o755, b""
    yield "etc/fonts/fonts.conf", stat.S_IFREG | 0o444, FONTCONFIG
    for package in PACKAGES:
        yield from package_files(cache, *package)
