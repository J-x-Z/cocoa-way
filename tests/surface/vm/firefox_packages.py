"""Debian trixie arm64, from the main and security indexes pinned in terminal.py.

Only regular members. Materialize Debian's linked browser defaults directly at
their runtime paths, without following archive links or changing preferences.
"""

APP = "usr/lib/firefox-esr"
PROGRAMS = ("firefox-esr", "crashhelper", "glxtest", "vaapitest", "vulkantest")
LIBRARIES = (
    "libfreeblpriv3.so", "libgkcodecs.so", "liblgpllibs.so", "libmozavcodec.so",
    "libmozavutil.so", "libmozgtk.so", "libmozsandbox.so", "libmozsqlite3.so",
    "libmozwayland.so", "libnss3.so", "libnssutil3.so", "libsmime3.so",
    "libsoftokn3.so", "libssl3.so", "libxul.so",
)
RESOURCES = (
    "application.ini", "browser/omni.ja", "defaults/pref/channel-prefs.js",
    "dependentlibs.list", "omni.ja", "platform.ini",
)
DEFAULTS = "browser/defaults/preferences/"
FIREFOX = (
    "debian-security/pool/updates/main/f/firefox-esr/firefox-esr_153.9.0esr-1~deb13u1_arm64.deb",
    "dcb26f2e6a31f6f7b1279d4894f2d9bcb960bd4f45e0e6a17d526c959694b7c1",
    [("./etc/firefox-esr/firefox-esr.js", APP + "/browser/defaults/syspref/firefox-esr.js")]
    + [("./" + APP + "/" + name, APP + "/" + name)
       for name in sorted(PROGRAMS + LIBRARIES + RESOURCES)]
    + [("./usr/share/firefox-esr/" + DEFAULTS + name, APP + "/" + DEFAULTS + name)
       for name in ("debugger.js", "firefox-branding.js", "firefox.js", "vendor.js")],
)

# Per-member MiB ceilings for the few large resources and binaries.
MEMBER_MIB = {dst: 1 for _, dst in FIREFOX[2]}
MEMBER_MIB.update({
    APP + "/browser/omni.ja": 52, APP + "/omni.ja": 42, APP + "/libxul.so": 164,
    APP + "/libgkcodecs.so": 5, APP + "/libmozsqlite3.so": 2, APP + "/crashhelper": 2,
})

# Inputs relative to usr/lib/aarch64-linux-gnu, installed under their SONAME.
PACKAGES = [
    ("debian/pool/main/a/alsa-lib/libasound2t64_1.2.14-1+deb13u1_arm64.deb",
     "9c808d819ccddc37c793dd3186c2ecd858b2feb2474cebb883f70386e7890d39",
     [("libasound.so.2.0.0", "lib/libasound.so.2")]),
    ("debian/pool/main/libe/libevent/libevent-2.1-7t64_2.1.13-stable-1~deb13u1_arm64.deb",
     "27669a5555ca1d3bd97806dfdbc2d838eae41f27a6b1a122a5d87659973672f0",
     [("libevent-2.1.so.7.0.2", "lib/libevent-2.1.so.7")]),
    ("debian/pool/main/n/nspr/libnspr4_4.36-1_arm64.deb",
     "b8cd0221e4c35a77ec6e3b89959ca96deb75919a3c55b6735ca0288a1b61bdbb",
     [("libnspr4.so", "lib/libnspr4.so"), ("libplc4.so", "lib/libplc4.so"),
      ("libplds4.so", "lib/libplds4.so")]),
    ("debian/pool/main/libv/libvpx/libvpx9_1.15.0-2.1+deb13u1_arm64.deb",
     "96b7d384a6f090cf11f4634a9ad443a767ce7fa930b9b3136c27886a17e21d41",
     [("libvpx.so.9.1.0", "lib/libvpx.so.9")]),
    ("debian/pool/main/libx/libx11/libx11-xcb1_1.8.12-1_arm64.deb",
     "1eafaa4295e129d6a81e742ab8da43194daa6b916199923c8cef8ad358985894",
     [("libX11-xcb.so.1.0.0", "lib/libX11-xcb.so.1")]),
]
