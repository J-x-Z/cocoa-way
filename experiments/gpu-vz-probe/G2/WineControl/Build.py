#!/usr/bin/env python3
"""Build both controls. --verify runs separate, clock-free Mac readback probes only.

Use --fetch on a fresh tree for the two pinned release archives. Only extract
the provider and Wine inspection inputs, never a runnable prefix or launcher.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
G2 = HERE.parent
sys.dont_write_bytecode = True
sys.path.insert(1, str(G2))
from Paths import apple_gpu, brew_prefix, lab_root
OUT = G2 / ".build/wine-control-20261226"
BREW_PREFIX = brew_prefix()
LLVM = BREW_PREFIX / "opt/llvm/bin"
MVK = Path("MoltenVK/MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib")
WINE = Path("Wine Stable.app/Contents/Resources/wine")
DLL = WINE / "lib/wine/x86_64-windows"
ARCHIVES = (
    ("https://github.com/KhronosGroup/MoltenVK/releases/download/v1.4.2/MoltenVK-macos.tar",
     "f95765a6229cb7b915990a2890ce12ebe36a730b021545d3d52ae69ce4c4024e",
     [MVK]),
    ("https://github.com/Gcenx/macOS_Wine_builds/releases/download/11.0_1/wine-stable-11.0_1-macos-x64.tar.xz",
     "b50dc50ec7f41d58b115a6b685d4d1315ba3c797bd3aa0f49213f2703cb82388",
     [DLL / "vulkan-1.dll", DLL / "winevulkan.dll", WINE / "bin/wineserver",
      WINE / "lib/wine/x86_64-unix/ntdll.so"]),
)
HARNESS = "1fb03e6adb3956f2f65e3eef1de7f1c0205763f6058db0765aec62b4f4882483"
SHADERS = {"vert": "dcaf8fe7a4bd47c52e959a555bdb563c51d6479b5e2b31fe25ea913e37d27ea0",
           "frag": "e25b596be2753d3379febaa97bdbd8458eb062b9b54a96fd3b08a91e4d356d5e"}
FLAGS = ["-DG2_BENCH=1", "-DG2_FULL_HD=1"]
ENV = {"HOME": str(OUT / "home"), "CFFIXED_USER_HOME": str(OUT / "home"),
       "PATH": f"/usr/bin:/bin:/usr/sbin:/sbin:{BREW_PREFIX}/bin", "LC_ALL": "C",
       "XDG_CACHE_HOME": str(OUT / "cache"), "CLANG_MODULE_CACHE_PATH": str(OUT / "cache/clang"),
       "ZIG_GLOBAL_CACHE_DIR": str(OUT / "cache/zig"), "ZIG_LOCAL_CACHE_DIR": str(OUT / "cache/local"),
       **{key: str(OUT / "tmp") for key in ("TMPDIR", "TEMP", "TMP")}}


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def sha(path, expected=None):
    with Path(path).open("rb") as stream:
        value = hashlib.file_digest(stream, "sha256").hexdigest()
    require(not expected or value == expected, f"unexpected SHA-256: {path}: {value}")
    return value


def run(*args):
    return subprocess.run(args, env=ENV, check=True, text=True, stdout=subprocess.PIPE).stdout


def prepare():
    for url, expected, members in ARCHIVES:
        archive = Path(url.rsplit("/", 1)[1])
        if not archive.exists():
            run("curl", "-q", "-fsSL", "--proto", "=https", "--max-filesize", "190000000",
                "--max-time", "240", "--remove-on-error", "-o", archive, url)
        sha(archive, expected)
        if any(not member.exists() for member in members):
            run("tar", "-xf", archive, *members)


def generate():
    # Generate one translation unit for both targets. The original is never edited.
    src = G2 / "Guest/venus-graphics.c"
    sha(src, HARNESS)
    s = src.read_text()
    s = '#include "Control.h"\n' + s[s.index("#ifndef G2_BENCH"):]
    # Check the bytes actually passed to vkCreateShaderModule, outside the timed loop.
    arrays = ""
    for stage in SHADERS:
        data = Path(stage + ".spv").read_bytes()
        arrays += "static const unsigned char " + stage + "[] = {" + ",".join(map(str, data)) + "};\n"
    s = s.replace("static VkShaderModule shader(", arrays + "static VkShaderModule shader(")
    s = s.replace("if (!valid) return VK_NULL_HANDLE;", """if (!valid) return VK_NULL_HANDLE;
    if (strcmp(path, "vert.spv") == 0) {
        if (bytes != sizeof(vert) || memcmp(code, vert, bytes)) return VK_NULL_HANDLE;
    } else if (bytes != sizeof(frag) || memcmp(code, frag, bytes)) return VK_NULL_HANDLE;""")
    s = s.replace("static uint64_t monotonic_ns", "#ifndef _WIN32\nstatic uint64_t monotonic_ns")
    s = s.replace("static int corners_match", "#endif\nstatic int corners_match")
    s = s.replace("    setvbuf(stdout, NULL, _IONBF, 0);\n", "")
    s = s[:s.index("    const int latency")] + """    setvbuf(stdout, NULL, _IONBF, 0);
    if (strcmp(argv[1], "vert.spv") || strcmp(argv[2], "frag.spv") ||
        strcmp(argv[3], "--offscreen") || !identify()) return 64;
    const int latency = 0, present = 0;
    const uint32_t required_driver = VK_DRIVER_ID_MOLTENVK;
""" + s[s.index("    const VkDeviceSize buffer_size"):]
    s = s.replace("    VkQueueFamilyProperties families", """    int subset = portability(gpu);
    printf("CONTROL driver=%u device=%u subset=%d\\n",
           properties.properties.driverVersion, properties.properties.deviceID, subset);
    if (subset < 0 || properties.properties.driverVersion != 10402 ||
        strcmp(properties.properties.deviceName, G2_EXPECTED_GPU)) goto done;
    VkQueueFamilyProperties families""")
    s = s[:s.index("#ifdef __APPLE__")] + """        .enabledExtensionCount = (uint32_t)subset,
        .ppEnabledExtensionNames = (const char *[]){"VK_KHR_portability_subset"},
""" + s[s.index("    };", s.index("#ifdef __APPLE__")):]
    s = s[:s.index("        // ABBA:")] + s[s.index("        if (frame != 0)"):]
    s = s.replace("    return status;", '    if (!status) puts("CONTROL complete");\n    return status;')
    Path("workload.c").write_text(s)
    return set(re.findall(r"\b(vk[A-Z]\w*)\(", s + (HERE / "Control.h").read_text()))


def probe_source():
    # Keep the two parity slots, but compile out the clock and all timing output.
    s = Path("workload.c").read_text()
    s = s[:s.index("#ifndef _WIN32")] + s[s.index("static int corners_match"):]
    s = s.replace('"--offscreen"', '"--verify"').replace("G2_BENCH ? 600", "G2_BENCH ? 2")
    s = s[:s.index("    struct timing {")] + s[s.index("    for (uint32_t frame = 0;"):]
    s = re.sub(r"^ +const uint64_t \w+ = G2_BENCH .*?;\n", "", s, flags=re.M)
    s = s[:s.index("        if (G2_BENCH) {\n            uint64_t end")] + """
    }
    puts("CONTROL verified frames=2 corners=8");
    status = 0;
""" + s[s.index("\ndone:"):]
    require("monotonic_ns" not in s and "G2_TIMING" not in s and "G2_BENCH ? 2 : 1200" in s,
            "unexpected verification loop")
    Path("verify.c").write_text(s)


def verify():
    policy = f'''(version 1)(allow default)(deny network*)
        (deny file-write* (require-not (subpath "{OUT}")))
        (deny file-read-data (subpath "/Users"))'''
    for arch in ("arm64", "x86_64"):
        exe = "verify-" + arch
        mac(arch, "verify.c", exe, "-DG2_VERIFY=1")
        require("clock_gettime" not in run("nm", "-u", exe), "clock in verification binary")
        result = run("timeout", "20", "sandbox-exec", "-p", policy, "./" + exe,
                     "vert.spv", "frag.spv", "--verify")
        require(result.endswith("CONTROL verified frames=2 corners=8\nCONTROL complete\n"), "readback failed")
        (OUT / (exe + ".log")).write_text(result)
        print(arch, result, sep="\n")


def mac(arch, source, target, *extra):
    run("clang", "-arch", arch, "-std=c11", "-O2", *FLAGS, *extra,
        "-I" + str(HERE), f"-I{BREW_PREFIX}/include", f'-DG2_EXPECTED_GPU="{apple_gpu()}"', source, MVK,
        "-Wl,-rpath,@executable_path/" + str(MVK.parent), "-o", target)


def windows(source, target, *extra, flags=FLAGS, imports="libvulkan-1.a"):
    run("zig", "build-exe", "-j1", "-target", "x86_64-windows-gnu", "-O", "ReleaseFast", "-lc",
        "--subsystem", "console", "-I" + str(HERE), f"-I{BREW_PREFIX}/include",
        "-cflags", "-std=c11", f'-DG2_EXPECTED_GPU="{apple_gpu()}"', *flags, *extra, "--", source, imports, "-femit-bin=" + target)
    return run(LLVM / "llvm-readobj", "--coff-imports", "--file-headers", target)


def build(fetch):
    os.umask(0o077)
    lab_root(G2, create=True)
    require(OUT.resolve() == OUT and HERE.name == "WineControl", "unexpected build location")
    OUT.mkdir(mode=0o700, exist_ok=True)
    os.chdir(OUT)
    for path in ("tmp", "home", "cache"):
        Path(path).mkdir(mode=0o700, exist_ok=True)
    if fetch:
        prepare()
    require(MVK.exists() and (DLL / "winevulkan.dll").exists(), "missing dependencies: use --fetch")
    sha(MVK, "aef00b13bcc808adf15b85bef9ae67393d92be7ed5dfe41cad16fa809e4a4c5f")
    sha(DLL / "vulkan-1.dll", "edb6d66adfeb98a4b068b003d4d8a21a2c12bf9e89213a7815845f6179b3ef16")
    sha(DLL / "winevulkan.dll", "3a1d30a82e98a74fa451b478b853086f048edcf0fac1e06f226d961ad270f1fc")
    require(set(run("lipo", "-archs", MVK).split()) == {"x86_64", "arm64"}, "need both slices")
    for stage, expected in SHADERS.items():
        run("glslc", *FLAGS, "--target-env=vulkan1.1", G2 / f"Guest/venus-graphics.{stage}",
            "-o", stage + ".spv")
        sha(stage + ".spv", expected)
    calls = generate()
    mac("arm64", "workload.c", "direct")
    Path("vulkan-1.def").write_text("LIBRARY vulkan-1.dll\nEXPORTS\n" + "\n".join(sorted(calls)) + "\n")
    run(LLVM / "llvm-dlltool", "-m", "i386:x86-64", "-d", "vulkan-1.def", "-l", "libvulkan-1.a")
    pe = windows("workload.c", "control.exe")
    imports = set(re.findall(r"Symbol: (vk[A-Z]\w*) ", pe))
    require("COFF-x86-64" in pe and "Name: vulkan-1.dll" in pe and imports == calls,
            f"wrong PE or Vulkan imports: {imports ^ calls}")
    probe_source()
    smoke = windows("verify.c", "verify.exe", "-DG2_VERIFY=1")
    require("COFF-x86-64" in smoke and "QueryPerformance" not in smoke and
            set(re.findall(r"Symbol: (vk[A-Z]\w*) ", smoke)) == imports and
            b"G2_TIMING" not in Path("verify.exe").read_bytes(), "invalid Windows smoke")
    exports = run(LLVM / "llvm-readobj", "--coff-exports", DLL / "vulkan-1.dll")
    wine = run(LLVM / "llvm-readobj", "--coff-exports", DLL / "winevulkan.dll")
    forwarded = set(re.findall(r"Name: (vk\w+)\n  ForwardedTo: winevulkan\.\1\n", exports))
    available = set(re.findall(r"Name: (vk\w+)\n", wine))
    require(calls <= forwarded & available, f"Wine exports missing: {calls - (forwarded & available)}")
    native = set(re.findall(r"\b_(vk[A-Z]\w*)\b", run("nm", "-u", "direct")))
    require(native == calls and run("lipo", "-archs", "direct").strip() == "arm64" and
            "@rpath/libMoltenVK.dylib" in run("otool", "-L", "direct") and
            "@executable_path/" + str(MVK.parent) in run("otool", "-l", "direct"),
            f"native provider or calls differ: {native ^ calls}")
    files = ["direct", "control.exe", "workload.c", "verify.c", "verify.exe",
             "vert.spv", "frag.spv", MVK, HERE / "Control.h", HERE / "Build.py"]
    result = {"static_only": True, "harness": HARNESS, "vulkan_calls": len(calls),
              "archives": {url: expected for url, expected, _ in ARCHIVES},
              "tools": {"zig": run("zig", "version").strip(), "clang": run("clang", "--version").splitlines()[0],
                        "llvm": run(LLVM / "llvm-readobj", "--version").splitlines()[0],
                        "glslc": run("glslc", "--version").splitlines()[0]},
              "pe_dlls": re.findall(r"Name: (\S+\.dll)", pe, re.I),
              "sha256": {str(path): sha(path) for path in files}}
    Path("build.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    require(set(sys.argv[1:]) <= {"--fetch", "--verify"}, "usage: Build.py [--fetch] [--verify]")
    build("--fetch" in sys.argv)
    if "--verify" in sys.argv:
        verify()
