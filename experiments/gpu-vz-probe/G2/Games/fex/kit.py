"""Only stage the verified x86-64 workload and the selected loader."""
import hashlib
from Paths import checked

BASE = "fex-prep/fex-play.tar.gz", "7b8cd2695edc31126a40eaa71c7b9c3fd0b6885c0f78d86364cffec3d85b757d"
ROUTES = {
    "thunk": ("fex-vk-prep/fex-vk-caps.tar.gz", "4b2124d022b8f9b9869c277be2e9a1b4f1cd9a2e9c12ed8b8308aca9ee37dbc6"),
    "mesa": ("mesa-refresh/fex-vk-mesa-26.2.8.tar.gz", "37e090d6d407bba95b6a4f34667c9d442548a4c384129c02226cef35cd0fc410"),
}


COAST = (
    ("fex-pe-prep/fex-pe.tar.gz", "e8343394719cd3875a8eb7d5aed5de71842ae44b204b261aca77484a6a136b37"),
    ("fex-pe-prep/fex-pe-dxvk.tar.gz", "a30918f0c5b913f88c5a89ff440b7c0297d6a7b0bad06757c4d31e43752f1b75"),
    ("wineboot-delta/fex-pe-wineboot.tar.gz", "1aa5a48d9adc6e261d2496130b76d1834a0f609ca58b57ded2e1f83a8762b8df"),
    ("fex-pe-prep/coast.exe", "e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b"),
)

SOLID = (
    ("coast-solid-dxvk/x64/coast-solid.exe", "aebd84accc5b4cace556c81858a8bc135cad6e2bf1274087b359c42f51f59b12"),
    ("coast-solid-dxvk/x64/d3d11.dll", "32d25f649dc4bc2208264a321d2778b3622652bf291880e38227ae8945b23e39"),
    ("coast-solid-dxvk/x64/dxgi.dll", "eb85098f0d237ab6f800865b3b3d7d3711cc46af61a70be04f84e8d37f189f58"),
)

SCENES = {
    "coast": (),
    "wine": (("wined3d-prep/fex-pe-wined3d.tar.gz",
              "6f77322a8474d89d279e519c45dfdb787c30e3d58121bc8df8f33712a353c671"),),
    "veneer": (
        ("veneer-dxvk-check/x64/dxgi.dll", "8a7fbec9b7c350035707493b9852eb9d3bf8d8eb44b31140d0b7187592a1134b"),
        ("veneer-dxvk-check/x64/d3d11.dll", "e3276b2a77b08796de3686ebc66a7d85c64ba7fcb1433a3c97405ca9612775e3"),
    ),
    "solid": SOLID,
}
PROFILES = (*ROUTES, *SCENES)


def files(root, route):
    if route not in PROFILES:
        raise ValueError("unknown FEX load path")
    paths = ["Games/fex/kit.py", "Games/fex/venus.sh"]
    if route in SCENES:
        paths.extend(["Games/fex/pe/run.sh", "Games/fex/pe/scene.sh"])
    # SOLID needs the Wine/thunk and wineboot packages, not the standard PE.
    common = COAST[:-1] if route == "solid" else COAST
    payload = common + SCENES[route] if route in SCENES else (ROUTES[route],)
    for name, digest in (BASE, *payload):
        archive = checked(root / ".build/play" / name)
        if not 1024 <= archive.stat().st_size <= (48 if route in SCENES else 32) << 20:
            raise ValueError("unexpected package size: " + name)
        with archive.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError("unexpected package hash: " + name)
        paths.append(str(archive.relative_to(root)))
    return paths
