"""ASCII sources for the two x64 offline sessions. The guest has no API switch."""

from pathlib import Path
import re


GUEST = Path(__file__).resolve().with_name("guest")
NAMES = ("payload.py", "primary.sh", "umu.sh", "env.sh", "observe.sh", "cold.sh")


def scripts(dx12: bool) -> dict[str, str]:
    """Return fresh basename-keyed sources, before any separate catalog or core overlay."""
    if type(dx12) is not bool:
        raise TypeError("expected a boolean DX12 selection")
    result = {name: (GUEST / name).read_bytes().decode("ascii") for name in NAMES}
    if dx12:
        _vkd3d(result)
    return result


def _vkd3d(result):
    def change(name, old, new):
        text = result[name]
        if text.count(old) != 1:
            raise ValueError(f"unexpected {name} source: {old[:36]}")
        result[name] = text.replace(old, new)

    # Only DXGI still comes from the sealed Proton tree. Apply the same
    # selection to the collision check, installation and runtime inventory.
    table, = re.finditer(
        r'^DXVK = \{\n    "d3d11\.dll": "[0-9a-f]{64}",\n'
        r'    "dxgi\.dll": "([0-9a-f]{64})",\n\}$', result["payload.py"], re.M)
    drivers = {
        "dxgi.dll": table[1],
        "d3d12.dll": "a370f30e031ac325ad525d6f034a824ba1d9547674b046fa95c10643d987a0ce",
        "d3d12core.dll": "e5a1847e81613127306d6513a81a2dce68cd7b2899231be07263735c6c6782bb",
    }
    change("payload.py", 'BACKEND = "d3d11-dxvk26"', "BACKEND = 'd3d12-vkd3d32-venus'")
    change("payload.py", table[0], f"RUNTIME_DLLS = {drivers!r}")
    change("payload.py", "for dll in DXVK)", "for dll in RUNTIME_DLLS)")
    change("payload.py", "in DXVK.items()", "in RUNTIME_DLLS.items()")
    src = 'src = os.path.join(kit, "dxvk26", dll)'
    change("payload.py", src, src + ' if dll == "dxgi.dll" else "/host/Ready/" + dll')
    modules = ["game.exe", *drivers]
    change("primary.sh", "{game.exe,d3d11.dll,dxgi.dll}", "{" + ",".join(modules) + "}")
    change("primary.sh", "*d3d12.dll*|*d3d12core.dll*)", "*d3d11.dll*)")
    change("umu.sh", "modules=(game.exe d3d11.dll dxgi.dll)", "modules=(" + " ".join(modules) + ")")

    # The guest checks the launcher's exact Wine overrides before exec.
    for name in ("env.sh", "payload.py"):
        change(name, "winedbg.exe,winex11.drv", "winedbg.exe,d3d11,winex11.drv")
        change(name, ";dxgi,d3d11=n", ";dxgi,d3d12,d3d12core=n")
    change("env.sh", "    WINEDEBUG=", "    VKD3D_SHADER_CACHE_PATH=0 VKD3D_DEBUG=warn\n    WINEDEBUG=")
    check = '            and env.get("VK_DRIVER_FILES")'
    change("payload.py", check,
           '            and env.get("VKD3D_SHADER_CACHE_PATH") == "0" and env.get("VKD3D_DEBUG") == "warn"\n' + check)
