"""ASCII sources for the two x64 offline sessions. The guest has no API switch."""

from pathlib import Path
import re


GUEST = Path(__file__).resolve().with_name("guest")
NAMES = ("payload.py", "primary.sh", "umu.sh", "env.sh", "observe.sh", "cold.sh")


def scripts(dx12: bool, *, composition=None) -> dict[str, str]:
    """Return fresh basename-keyed sources, before any separate catalog or core overlay."""
    if type(dx12) is not bool:
        raise TypeError("expected a boolean DX12 selection")
    if composition is not None and (not dx12 or set(composition) != {"dxgi64.dll", "dcomp.dll"}):
        raise ValueError("composition needs both DX12 components")
    result = {name: (GUEST / name).read_bytes().decode("ascii") for name in NAMES}
    if dx12:
        _vkd3d(result, composition)
    return result


def _vkd3d(result, composition):
    def change(name, old, new):
        text = result[name]
        if text.count(old) != 1:
            raise ValueError(f"unexpected {name} source: {old[:36]}")
        result[name] = text.replace(old, new)

    # The stock DXGI comes from the sealed Proton tree. Composition builds
    # replace it with a matched x64 pair; neither comes from the game's files.
    table, = re.finditer(
        r'^DXVK = \{\n    "d3d11\.dll": "[0-9a-f]{64}",\n'
        r'    "dxgi\.dll": "([0-9a-f]{64})",\n\}$', result["payload.py"], re.M)
    drivers = {
        "dxgi.dll": table[1],
        "d3d12.dll": "a370f30e031ac325ad525d6f034a824ba1d9547674b046fa95c10643d987a0ce",
        "d3d12core.dll": "e5a1847e81613127306d6513a81a2dce68cd7b2899231be07263735c6c6782bb",
    }
    required = ["game.exe", *drivers]
    overrides = ";dxgi,d3d12,d3d12core=n"
    if composition is not None:
        # DComp is loaded on demand only. Pin and inventory the file without
        # requiring ordinary HWND applications to have it mapped.
        drivers["dxgi.dll"] = composition["dxgi64.dll"][1]
        drivers["dcomp.dll"] = composition["dcomp.dll"][1]
        overrides = ";dxgi,d3d12,d3d12core,dcomp=n"
        change("umu.sh", r"DXVK: 2\.6\.0", r"DXVK: v2\.6-cwcomp1")
        change("umu.sh", r"|Virtio-GPU Venus", r"|CW: Composition window bound|Virtio-GPU Venus")
        change("umu.sh", r"|d3d12\.dll)", r"|d3d12\.dll|dcomp\.dll)")
    change("payload.py", 'BACKEND = "d3d11-dxvk26"', "BACKEND = 'd3d12-vkd3d32-venus'")
    change("payload.py", table[0], f"RUNTIME_DLLS = {drivers!r}")
    change("payload.py", "for dll in DXVK)", "for dll in RUNTIME_DLLS)")
    change("payload.py", "in DXVK.items()", "in RUNTIME_DLLS.items()")
    src = 'src = os.path.join(kit, "dxvk26", dll)'
    if composition is not None:
        change("payload.py", src, 'src = "/host/Ready/" + ("dxgi64.dll" if dll == "dxgi.dll" else dll)')
    else:
        change("payload.py", src, src + ' if dll == "dxgi.dll" else "/host/Ready/" + dll')
    modules = ["game.exe", *drivers]
    change("primary.sh", "{game.exe,d3d11.dll,dxgi.dll}", "{" + ",".join(required) + "}")
    change("primary.sh", "*d3d12.dll*|*d3d12core.dll*)", "*d3d11.dll*)")
    change("umu.sh", "modules=(game.exe d3d11.dll dxgi.dll)", "modules=(" + " ".join(modules) + ")")

    # The guest checks the launcher's exact Wine overrides before exec.
    for name in ("env.sh", "payload.py"):
        change(name, "winedbg.exe,winex11.drv", "winedbg.exe,d3d11,winex11.drv")
        change(name, ";dxgi,d3d11=n", overrides)
    change("env.sh", "    WINEDEBUG=", "    VKD3D_SHADER_CACHE_PATH=0 VKD3D_DEBUG=warn\n    WINEDEBUG=")
    check = '            and env.get("VK_DRIVER_FILES")'
    change("payload.py", check,
           '            and env.get("VKD3D_SHADER_CACHE_PATH") == "0" and env.get("VKD3D_DEBUG") == "warn"\n' + check)
