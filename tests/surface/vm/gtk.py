"""Offline ARM64 GTK 3 Widget Factory. Ctrl+D toggles dark mode; Ctrl+Q quits."""
import hashlib
import io
from pathlib import Path
import runpy
import shutil
import stat
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
TERMINAL = runpy.run_path(str(HERE / "terminal.py"))
CACHE = HERE.parents[2] / "target/gtk-debs"
SCHEMAS = "usr/share/glib-2.0/schemas"
ICONS = "usr/share/icons"

# The bridge uses /example.xkb and supplies WAYLAND_SOCKET or WAYLAND_DISPLAY.
COMMAND = "/gtk-app"
ARGS = ()
ENV = {
    "LD_LIBRARY_PATH": "/lib", "XDG_RUNTIME_DIR": "/tmp", "HOME": "/tmp",
    "LC_ALL": "C.UTF-8", "XDG_DATA_DIRS": "/usr/share",
    "FONTCONFIG_FILE": "/etc/fonts/fonts.conf", "XCOMPOSEFILE": "/" + TERMINAL["COMPOSE"],
    "GDK_BACKEND": "wayland", "GDK_GL": "disable", "GSETTINGS_BACKEND": "memory",
    "GIO_USE_VFS": "local", "NO_AT_BRIDGE": "1", "GTK_IM_MODULE": "gtk-im-context-simple",
    "GDK_PIXBUF_MODULE_FILE": "/etc/loaders.cache",
}


def libraries(*pairs):
    return [(TERMINAL["LIB"] + src, "lib/" + dst) for src, dst in pairs]


def schemas(prefix, names):
    return [("./" + SCHEMAS + "/" + prefix + name + ".xml", prefix + name + ".xml")
            for name in names]


def icons(theme, names):
    return [(f"./{ICONS}/{theme}/{name}", f"{ICONS}/{theme}/{name}") for name in names]


GTK_APP = [("./usr/bin/gtk3-widget-factory", "gtk-app")] + icons("hicolor", [
    "16x16/apps/gtk3-widget-factory.png", "48x48/apps/gtk3-widget-factory.png",
])
GTK_SCHEMAS = schemas("org.gtk.Settings.", [
    "ColorChooser.gschema", "Debug.gschema", "EmojiChooser.gschema", "FileChooser.gschema",
])
DESKTOP_SCHEMAS = schemas("org.gnome.desktop.", [
    "enums", "a11y.gschema", "a11y.interface.gschema", "interface.gschema",
    "peripherals.gschema", "privacy.gschema", "sound.gschema", "wm.preferences.gschema",
])
OVERRIDES = b"""[org.gnome.desktop.interface]
enable-animations=false
cursor-blink=false
font-name='DejaVu Sans Mono 10'
"""

# GDK builds a fallback keymap before the compositor keymap arrives.
XKB = "usr/share/X11/xkb"
PC105 = {
    "rules": "evdev",
    "keycodes": "evdev aliases",
    "types": "complete basic pc iso9995 extra level5 numpad mousekeys",
    "compat": "complete basic iso9995 mousekeys accessx misc xfree86 level5 caps ledcaps lednum ledscroll",
    "symbols": "pc us inet srvr_ctrl keypad kpdl",
}

# Widget Factory and GTK controls, not the theme's cursors or a whole desktop.
# GTK tries -ltr/-rtl first, then the direction-neutral name (e.g. user-home).
SYMBOLIC = {
    "actions": (
        "bookmark-new call-start call-stop color-select document-new document-open "
        "document-open-recent document-save document-save-as document-send edit-clear "
        "edit-clear-all edit-copy edit-cut edit-delete edit-find edit-paste edit-select-all "
        "find-location folder-new format-indent-less format-indent-more format-justify-center "
        "format-justify-left format-justify-right insert-image insert-link insert-object "
        "list-add list-remove media-eject media-record object-select open-menu send-to "
        "star-new system-run value-decrease value-increase view-continuous view-dual "
        "view-fullscreen view-grid view-list view-paged view-refresh zoom-in zoom-original zoom-out"
    ),
    "devices": ("audio-headphones audio-input-microphone audio-speakers camera-photo camera-video "
                "camera-web drive-harddisk drive-multidisk drive-optical network-wired network-wireless phone"),
    "emotes": "face-monkey face-smile",
    "legacy": "preferences-desktop-locale",
    "mimetypes": "application-x-executable font-x-generic",
    "places": ("folder folder-documents folder-download folder-music folder-pictures folder-publicshare "
               "folder-remote folder-templates folder-videos network-server user-desktop user-home user-trash"),
    "status": ("appointment-soon audio-volume-high audio-volume-low audio-volume-medium audio-volume-muted "
               "changes-allow changes-prevent dialog-password dialog-question dialog-warning image-missing "
               "microphone-sensitivity-high microphone-sensitivity-low microphone-sensitivity-medium "
               "microphone-sensitivity-muted starred user-trash-full weather-clear-night weather-few-clouds-night "
               "weather-fog weather-overcast weather-severe-alert weather-showers weather-snow"),
    "ui": "pan-down pan-end pan-start pan-up window-close window-maximize window-minimize window-restore",
}
LEGACY = "document-new document-save edit-find emblem-default emblem-important emblem-system insert-image"

# The ARM64 query-loaders tool cannot run on the host. Use the pinned module's
# format, MIME type and signatures for the uncompressed SVGs in this fixture.
SVG_LOADER = "libpixbufloader_svg.so"
LOADERS = f"""\
"/lib/{SVG_LOADER}"
"svg" 6 "gdk-pixbuf" "Scalable Vector Graphics" "LGPL"
"image/svg+xml" ""
"svg" ""
" <svg" "*    " 100
" <!DOCTYPE svg" "*             " 100

""".encode("ascii")
# GIO also sniffs unnamed streams. GTK's own bullet SVG starts with an XML
# declaration and an Inkscape comment, so search the first 256 offsets.
MIME_MAGIC = (b"MIME-Magic\0\n[80:image/svg+xml]\n>0=\0\x04<svg+256\n"
              b"[50:image/png]\n>0=\0\x08\x89PNG\r\n\x1a\n\n")
MIME_GLOBS = b"50:image/svg+xml:*.svg\n50:image/png:*.png\n"

# Same pinned trixie and trixie-security binary-arm64 indexes as terminal.py.
ICON_PACKAGES = [
    ("debian/pool/main/a/adwaita-icon-theme/adwaita-icon-theme_48.1-1_all.deb",
     "f60b0577aee314d43d6908ca7f0b8f07dc48e2bb766e7e25035330817e0e827c",
     icons("Adwaita", ["index.theme"] + [
         f"symbolic/{part}/{name}-symbolic.svg"
         for part, names in SYMBOLIC.items() for name in names.split()])),
    ("debian/pool/main/a/adwaita-icon-theme-legacy/adwaita-icon-theme-legacy_46.2-2_all.deb",
     "0320628c9ee4e93fcbcd9e84a8a78930a00bb5d923feec32d988dff3f0aa087d",
     icons("AdwaitaLegacy", ["index.theme"] + [f"16x16/legacy/{name}.png" for name in LEGACY.split()])),
    ("debian/pool/main/h/hicolor-icon-theme/hicolor-icon-theme_0.18-2_all.deb",
     "d91fef83a186d3fc9fff293bfd7da4f684f736d15459d258a5a0d251168c1a35",
     icons("hicolor", ["index.theme"])),
    ("debian/pool/main/libr/librsvg/librsvg2-common_2.60.0+dfsg-1+deb13u1_arm64.deb",
     "c7a7da91316697e7f526a136d0a33ec9affdb648ebc8fa91d6f8d398f59a77dc",
     libraries(("gdk-pixbuf-2.0/2.10.0/loaders/" + SVG_LOADER, SVG_LOADER))),
    ("debian/pool/main/libr/librsvg/librsvg2-2_2.60.0+dfsg-1+deb13u1_arm64.deb",
     "f0ce936ee724964f62d7c31a4f826a5f13e13b7d44cd44ccae2f241c1b08ad2b",
     libraries(("librsvg-2.so.2.60.0", "librsvg-2.so.2"))),
    ("debian/pool/main/libx/libxml2/libxml2_2.12.7+dfsg+really2.9.14-2.1+deb13u3_arm64.deb",
     "a66b9c960acef8ed9653223cbd00b155a92ebb758ea13a788c41609246c23bc7",
     libraries(("libxml2.so.2.9.14", "libxml2.so.2"))),
    ("debian/pool/main/x/xz-utils/liblzma5_5.8.1-1+deb13u2_arm64.deb",
     "88f3aa499dc30edf01b9209ab40f11e37edfbecef971f84f4721de1874ed4827",
     libraries(("liblzma.so.5.8.1", "liblzma.so.5"))),
    ("debian/pool/main/g/gcc-14/libgcc-s1_14.2.0-19_arm64.deb",
     "1108bc87879833d6d9a145f22a4a15cddb34e065b4b5f4b97bee586adbac2851",
     libraries(("libgcc_s.so.1", "libgcc_s.so.1"))),
    ("debian/pool/main/d/dav1d/libdav1d7_1.5.1-1_arm64.deb",
     "bcb430fa4c5f05bc3fa4dd9f18b7b0498ec9701c23e83bf57a29996216c3a245",
     libraries(("libdav1d.so.7.0.0", "libdav1d.so.7"))),
]
PACKAGES = [
    ("debian/pool/main/x/xkeyboard-config/xkb-data_2.42-1_all.deb",
     "196ff18533382f64e057ea49df2bb486bd4275a4cc0917361edb560b8756dada",
     [(f"./{XKB}/{part}/{name}", f"{XKB}/{part}/{name}")
      for part, names in PC105.items() for name in names.split()]),
    ("debian/pool/main/g/gsettings-desktop-schemas/gsettings-desktop-schemas_48.0-1_all.deb",
     "151133be02bff0bff4c860260a3418378821fad8c5d11133f588d4de760797a5",
     DESKTOP_SCHEMAS),
    ("debian/pool/main/g/gtk+3.0/gtk-3-examples_3.24.49-3_arm64.deb",
     "46dcee8b18d3ad1bd0e39f9b952a57d35bbfdf20591b594ef230cc8b59af0221",
     GTK_APP),
    ("debian/pool/main/a/at-spi2-core/libatk-bridge2.0-0t64_2.56.2-1+deb13u2_arm64.deb",
     "b86030826a7f81a3a2a8442d58a8a61a7d01376a97ba62c1f2d410f5e6f1b885",
     libraries(("libatk-bridge-2.0.so.0.0.0", "libatk-bridge-2.0.so.0"))),
    ("debian/pool/main/a/at-spi2-core/libatk1.0-0t64_2.56.2-1+deb13u2_arm64.deb",
     "c35cd1a2bd7f6750e56a0755571b091a13fdb606354312088626ba639719c953",
     libraries(("libatk-1.0.so.0.25611.1", "libatk-1.0.so.0"))),
    ("debian/pool/main/a/at-spi2-core/libatspi2.0-0t64_2.56.2-1+deb13u2_arm64.deb",
     "0b5266747ef215e161152772081ce3b2990d72d02447185faa1af661e11e2d39",
     libraries(("libatspi.so.0.0.1", "libatspi.so.0"))),
    ("debian/pool/main/c/cairo/libcairo-gobject2_1.18.4-1+b1_arm64.deb",
     "470185fcc3aa8e3fea4e0108bc842ce9179918da44d4d0cf7d67598d3470fd1a",
     libraries(("libcairo-gobject.so.2.11804.4", "libcairo-gobject.so.2"))),
    ("debian/pool/main/libc/libcap2/libcap2_2.75-10+deb13u1+b3_arm64.deb",
     "863aa5b9cdf6f80010b48982d4639126b09a89eeef2c0c5c7be226297c811581",
     libraries(("libcap.so.2.75", "libcap.so.2"))),
    ("debian/pool/main/libc/libcloudproviders/libcloudproviders0_0.3.6-2_arm64.deb",
     "ee5b472cdf4c7d40ef0ff5b120d9d1407ace49dc3fbf61f8a88edf5c802d1466",
     libraries(("libcloudproviders.so.0.3.6", "libcloudproviders.so.0"))),
    ("debian-security/pool/updates/main/d/dbus/libdbus-1-3_1.16.6-0+deb13u1_arm64.deb",
     "7d13d05db22254e52543a80774e1218ac0acb1a8cb95a492090467d60263c489",
     libraries(("libdbus-1.so.3.38.5", "libdbus-1.so.3"))),
    ("debian/pool/main/libe/libepoxy/libepoxy0_1.5.10-2_arm64.deb",
     "905fbc7fb73bd620a10c1c02118bb760d42826a7212bfddadcda9d10d5a23d81",
     libraries(("libepoxy.so.0.0.0", "libepoxy.so.0"))),
    ("debian-security/pool/updates/main/g/gdk-pixbuf/libgdk-pixbuf-2.0-0_2.42.12+dfsg-4+deb13u1_arm64.deb",
     "2090d2ee768d27c3bfad89d34b6915453d3034fa778d4bf15f5144a3fb4a0c78",
     libraries(("libgdk_pixbuf-2.0.so.0.4200.12", "libgdk_pixbuf-2.0.so.0"))),
    ("debian/pool/main/g/gtk+3.0/libgtk-3-0t64_3.24.49-3_arm64.deb",
     "84f5dfbeadf9fc8c1e12f18a2010b1cce45481aba5c3db427d98d6601d95ec82",
     libraries(("libgdk-3.so.0.2417.32", "libgdk-3.so.0"),
               ("libgtk-3.so.0.2417.32", "libgtk-3.so.0"))),
    ("debian/pool/main/g/gtk+3.0/libgtk-3-common_3.24.49-3_all.deb",
     "9161bd6b9933384073ac5bacd6a3bb1e2998877a605411d73041fb0b7fadd605",
     GTK_SCHEMAS),
    ("debian/pool/main/s/systemd/libsystemd0_257.13-1~deb13u1_arm64.deb",
     "d2f63c408549c29eaefb6f4c948393edce99f45ee8e43c991391bef63fb7d54b",
     libraries(("libsystemd.so.0.40.0", "libsystemd.so.0"))),
    ("debian/pool/main/w/wayland/libwayland-egl1_1.23.1-3_arm64.deb",
     "fe01fb2f3c5d5b54784563d9826fa505fab61dc30333d71343352bddd3812b18",
     libraries(("libwayland-egl.so.1.23.1", "libwayland-egl.so.1"))),
    ("debian/pool/main/libx/libxcomposite/libxcomposite1_0.4.6-1_arm64.deb",
     "0fa60d7733d6354c94cea0b0b8e772a2e317db7040dee4ac84df5d844918a79c",
     libraries(("libXcomposite.so.1.0.0", "libXcomposite.so.1"))),
    ("debian/pool/main/libx/libxcursor/libxcursor1_1.2.3-1_arm64.deb",
     "76d13a27c444f88c44cf50e209e8f9dc5088da330680bd35f6eba0430662a4b5",
     libraries(("libXcursor.so.1.0.2", "libXcursor.so.1"))),
    ("debian/pool/main/libx/libxdamage/libxdamage1_1.1.6-1+b2_arm64.deb",
     "7803f925e0940b720594f47bab4bc55bea1bdf6f2a3216442c78e53a77f4e19a",
     libraries(("libXdamage.so.1.1.0", "libXdamage.so.1"))),
    ("debian/pool/main/libx/libxfixes/libxfixes3_6.0.0-2+b4_arm64.deb",
     "d29134cbb9230a50ba1d097743d4d4fcf7826c6b48a2d8a303a0e3fc20b837e6",
     libraries(("libXfixes.so.3.1.0", "libXfixes.so.3"))),
    ("debian/pool/main/libx/libxi/libxi6_1.8.2-1_arm64.deb",
     "b7148d371c908fa81bf45153fdcb3e7d178fe11e15f9907e29ce6e9ed9aaad24",
     libraries(("libXi.so.6.1.0", "libXi.so.6"))),
    ("debian/pool/main/libx/libxinerama/libxinerama1_1.1.4-3+b4_arm64.deb",
     "780e97f2d0a3f399eeecd616bbadeb5e4417875f271994dc4eaee7bbf9a2239e",
     libraries(("libXinerama.so.1.0.0", "libXinerama.so.1"))),
    ("debian/pool/main/libx/libxrandr/libxrandr2_1.5.4-1+b3_arm64.deb",
     "607a23d6d2cb920e000b24870531a86821cf4e141a4eb0bf38212b47b892d597",
     libraries(("libXrandr.so.2.2.0", "libXrandr.so.2"))),
] + ICON_PACKAGES


def package_files(cache, path, digest, members, *, package_mib=8, member_mib=None):
    source = cache / Path(path).name
    if (source.resolve() != source or not source.is_file()
            or not 0 < source.stat().st_size <= package_mib << 20):
        raise ValueError(f"Place https://deb.debian.org/{path} in {cache}")
    deb = source.read_bytes()
    if hashlib.sha256(deb).hexdigest() != digest:
        raise ValueError(f"unexpected Debian package: {source.name}")
    blob = subprocess.check_output(["/usr/bin/tar", "-xOf", "-", "data.tar.xz"],
                                   input=deb, timeout=30)
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:xz") as archive:
        for member, destination in members:
            entry = archive.getmember(member)
            sizes = member_mib or {"lib/libgtk-3.so.0": 9, "lib/librsvg-2.so.2": 6}
            limit = sizes.get(destination, 4) << 20
            if not entry.isfile() or not 0 < entry.size <= limit:
                raise ValueError(f"unexpected package member: {member}")
            payload = archive.extractfile(entry).read()
            if (destination == "gtk-app" or destination.startswith("lib/")) and (
                    payload[:6] != b"\x7fELF\x02\x01" or payload[18:20] != b"\xb7\0"):
                raise ValueError(f"wrong ELF architecture: {member}")
            yield destination, payload


def compile_schemas(cache, sources):
    # Only verified XML and the fixture defaults enter the host GLib compiler.
    compiler = shutil.which("glib-compile-schemas")
    if not compiler:
        raise ValueError("glib-compile-schemas required for the GTK fixture")
    directory = cache / "gtk3-schemas"
    if directory.resolve() != directory:
        raise ValueError("unexpected schema cache path")
    directory.mkdir(mode=0o700, exist_ok=True)
    if set(p.name for p in directory.iterdir()) - sources.keys():
        raise ValueError("unexpected schema input")
    for name, content in sources.items():
        path = directory / name
        if not path.exists():
            with path.open("xb") as out:
                out.write(content)
        if path.is_symlink() or not path.is_file() or path.read_bytes() != content:
            raise ValueError(f"unexpected schema input: {name}")
    output = cache / "gschemas.compiled"
    if output.is_symlink():
        raise ValueError("unexpected schema output")
    subprocess.run([compiler, "--strict", "--targetdir", str(cache), str(directory)],
                   env={"LC_ALL": "C", "HOME": str(cache), "TMPDIR": str(cache)},
                   check=True, timeout=15)
    return output.read_bytes()


def base_files(cache):
    # Reuse the pinned manifests, not either Weston client or its assets.
    yield "tmp", stat.S_IFDIR | 0o1777, b""
    for directory in ("lib", "etc", "etc/fonts", "usr/share/fonts", "usr/share/X11",
                      "usr/share/X11/xkb", "usr/share/X11/locale", "usr/share/X11/locale/en_US.UTF-8",
                      "usr/lib", "usr/lib/locale", TERMINAL["LOCALE"], TERMINAL["LOCALE"] + "/LC_MESSAGES"):
        yield directory, stat.S_IFDIR | 0o755, b""
    yield "etc/fonts/fonts.conf", stat.S_IFREG | 0o444, TERMINAL["FONTCONFIG"]
    for package in TERMINAL["WESTON"]["PACKAGES"] + TERMINAL["PACKAGES"]:
        if Path(package[0]).name.split("_")[0] not in ("weston", "libsharpyuv0", "libwebp7"):
            yield from TERMINAL["package_files"](cache, *package)


def keymap_for(cache, rules):
    compiler = shutil.which("xkbcli")
    if not compiler:
        raise ValueError("xkbcli required for the keyboard fixture")
    # Use the very same rule closure as GDK's fallback, not the host defaults.
    with tempfile.TemporaryDirectory(dir=cache) as tmp:
        for path, data in rules.items():
            file = Path(tmp) / Path(path).relative_to(XKB)
            file.parent.mkdir(exist_ok=True)
            file.write_bytes(data)
        keymap = subprocess.check_output([compiler, "compile-keymap", "--include", tmp, "--layout", "us"],
                                         timeout=15, env={"LC_ALL": "C", "PATH": "/usr/bin:/bin"})
    if not keymap.startswith(b"xkb_keymap {") or b"\0" in keymap or len(keymap) >= 1 << 20:
        raise ValueError("invalid XKB map")
    return keymap + b"\0"


def files(cache=CACHE, *, scratch=None, widget=True):
    """Yield initrd entries; the sibling terminal-debs cache is read-only."""
    cache = Path(cache).absolute()
    yield from base_files(cache.with_name("terminal-debs"))
    for part in PC105:
        yield f"{XKB}/{part}", stat.S_IFDIR | 0o755, b""

    for directory in ("usr/share/glib-2.0", SCHEMAS, "usr/share/mime"):
        yield directory, stat.S_IFDIR | 0o755, b""
    # archive() supplies usr/share, but not the icon tree.
    icon_dirs = {str(Path(ICONS) / parent) for _, _, members in PACKAGES for _, name in members
                 if name.startswith(ICONS + "/") for parent in Path(name).relative_to(ICONS).parents}
    for directory in sorted(icon_dirs):
        yield directory, stat.S_IFDIR | 0o755, b""
    yield ENV["GDK_PIXBUF_MODULE_FILE"][1:], stat.S_IFREG | 0o444, LOADERS
    yield "usr/share/mime/magic", stat.S_IFREG | 0o444, MIME_MAGIC
    yield "usr/share/mime/globs2", stat.S_IFREG | 0o444, MIME_GLOBS
    sources = {"99-gtk-fixture.gschema.override": OVERRIDES}
    rules = {}
    for package in PACKAGES:
        if not widget and package[2] == GTK_APP:
            continue
        for name, payload in package_files(cache, *package):
            if name.endswith(".xml"):
                sources[name] = payload
            elif name.startswith(XKB + "/"):
                rules[name] = payload
                yield name, stat.S_IFREG | 0o444, payload
            elif name.startswith(ICONS + "/"):
                yield name, stat.S_IFREG | 0o444, payload
            else:
                yield name, stat.S_IFREG | 0o755, payload
    yield "example.xkb", stat.S_IFREG | 0o444, keymap_for(scratch or cache, rules)
    yield SCHEMAS + "/gschemas.compiled", stat.S_IFREG | 0o444, compile_schemas(scratch or cache, sources)
