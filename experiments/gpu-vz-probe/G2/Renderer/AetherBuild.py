"""Build-only import of a pinned SDK. The signed lab has no runtime SDK loader."""
import base64
from hashlib import sha256
import json
from pathlib import Path
from Paths import checked

SDK = "f705e5b20bacbfb9f0949f934fc925144fedf2615417afcb3a06239d55ca487e"
ADAPTER = "7ff36e65588723b5854fbb376fadc5df44ecc09787d72f29700aef5cdac9f40c"


def read(path, expected):
    data = checked(path).read_bytes()
    if sha256(data).hexdigest() != expected:
        raise ValueError("unpinned Aether input: " + str(path))
    return data


def prepare(work, out):
    root = checked(work, directory=True)
    adapter = root / "native/graphics/AetherFrame.swift"
    read(adapter, ADAPTER)
    sdk = root / "target/aether-graphics" / SDK
    manifest = sdk / "sdk.json"
    info = json.loads(read(manifest, SDK))
    if (info["abi"], info["system"], info["arch"]) != (1, "Darwin", "arm64"):
        raise ValueError("expected Graphics ABI 1, macOS ARM64")
    include = sdk / "include"
    names = {name for name in info["files"] if name.startswith("include/")}
    if names != {"include/" + p.name for p in include.iterdir()}:
        raise ValueError("unregistered SDK headers")
    lib, kernel = "lib/libaether_graphics.a", "kernels/gfx_present.metal"
    inputs = [adapter, manifest]
    for name in sorted(names | {lib, kernel}):
        read(sdk / name, info["files"][name])
        inputs.append(sdk / name)
    encoded = base64.b64encode(read(sdk / kernel, info["files"][kernel])).decode("ascii")
    embedded = out / "AetherMSL.swift"
    with embedded.open("x") as f:
        f.write('import Foundation\nenum G2Shader {\n')
        f.write(f'    static let pin = "{SDK}"\n')
        f.write(f'    static let msl = Data(base64Encoded: "{encoded}")!\n}}\n')
    return inputs + [embedded], ["-DCW_AETHER_GRAPHICS", "-DCW_AETHER_POINTWISE", "-I", str(include),
                                 str(adapter), str(embedded), str(sdk / lib),
                                 "-framework", "IOSurface"]
