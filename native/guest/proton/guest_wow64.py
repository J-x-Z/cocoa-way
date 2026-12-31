"""Generate separate offline PE32 DX11 guests for Heaven or a selected EXE."""

from hashlib import sha256
import json
from pathlib import Path
import re

import guest_sources


HERE = Path(__file__).resolve().parent
INVENTORY = "220d9e52a263836ca328f4a5cd3b270b9671bb37af7ab73ba6557fb10d810062"
_CATALOG = "64b20249606281aa83fc4a971e6f6267b7c02ca5e646b8fcaefa28ed4a2600b6"
# Only pin the four WoW64 (size, digest) pairs, not independent host releases.
_COMPONENTS = "953eeaf514bf88707c26b2ad7096cd1e28c7aacbd0ee2022604eaea98bc886d5"


def _digest(value):
    raw = json.dumps(value, sort_keys=True, separators=(",", ":")).encode("ascii")
    return sha256(raw).hexdigest()


def _replace(text, old, new, count=1):
    if text.count(old) != count:
        raise ValueError("unexpected guest source: " + old[:48])
    return text.replace(old, new)


def _span(text, first, stop, new):
    start = text.index(first)
    end = text.index(stop, start + len(first))
    return _replace(text, text[start:end], new)


def _catalog():
    raw = (HERE / "catalog/heaven-4.0.json").read_bytes()
    if sha256(raw).hexdigest() != _CATALOG:
        raise ValueError("changed Heaven catalog")
    book = json.loads(raw)
    entry = Path(book["entry"])
    if (entry.parent.as_posix() != book["cwd"] or book["entry"] not in book["files"]
            or _digest(book["files"]) != INVENTORY):
        raise ValueError("unexpected Heaven inventory")
    return book


def scripts(*, catalog=True) -> dict[str, str]:
    """Bind one inventory policy at build time, never from a guest argument."""
    if type(catalog) is not bool:
        raise TypeError("expected a boolean catalog selection")
    book = _catalog() if catalog else None
    entry = Path(book["entry"]) if catalog else None
    components = json.loads((HERE / "components.json").read_bytes())["wow64"]
    if _digest(components) != _COMPONENTS:
        raise ValueError("unexpected WoW64 components")
    pins = {name: item[1] for name, item in components.items()}

    src = guest_sources.scripts(False)
    src["payload.py"] = _payload(src["payload.py"], book, pins)
    src["primary.sh"] = _primary(src["primary.sh"], entry)
    src["umu.sh"] = _launcher(src["umu.sh"], entry, pins)
    if catalog:
        src["cold.sh"] = _replace(src["cold.sh"], "game.exe", entry.name.lower(), 2)
    if any(not 0 < len(text.encode("ascii")) <= 32768 for text in src.values()):
        raise ValueError("invalid guest source size")
    return src


def _catalog_payload(text, book):
    text = _replace(text, 'entry == "game.exe" and cwd == "."',
                    f'entry == {book["entry"]!r} and cwd == {book["cwd"]!r}')
    # This seat accepts executable assets only as part of the exact inventory.
    # Keep the common closed-tree and per-file digest checks after unpacking.
    text = _span(text, "        if path.lower() in SDL:", "    require(total <=", f'''    canonical = json.dumps(files, sort_keys=True, separators=(",", ":")).encode("ascii")
    digest = subprocess.check_output([SUM], input=canonical, env={{"LC_ALL": "C"}})
    require(digest == b"{INVENTORY}  -\\n", "unapproved installation")
''')
    return _span(text, "                if first and name", "                target.write(data)", "")


def _payload(text, book, pins):
    dxvk = {name: pins[name] for name in ("d3d11.dll", "dxgi.dll")}
    text = _replace(text, '"d3d11-dxvk26"', '"d3d11-wow64-dxvk26"')
    text = _replace(text, "MAX_MAPPED = 64", "MAX_MAPPED = 0")
    # No x64 SDL exceptions in either the asset-name or the file-magic check.
    sdl = "SDL = {}\n" if book is None else ""
    text = _span(text, "DXVK = {", "def require(", f"DXVK = {dxvk!r}\n{sdl}\n\n")
    if book is not None:
        text = _catalog_payload(text, book)
        text = _replace(text, '    cwd = app\n', '    cwd = os.path.join(app, doc["cwd"])\n')
    else:
        # Match the host's i386 check: executable, neither a DLL nor a system image.
        text = _replace(text, "& 0x2002 == 2", "& 0x3002 == 2")
    compiler = {
        "files/lib/wine/i386-windows/d3dcompiler_47.dll": "3081a349ed2a64a26c700abc18d7da7776b1a9acb626bba18e4b81dd4914d00a",
        "files/lib/wine/i386-windows/wined3d.dll": "c143a525dd9bd7030253234dba63a3f3cf0ad930304964fff90a68cc4172d4da",
        "files/lib/wine/i386-windows/winewayland.drv": pins["winewayland.drv"],
    }
    text = _span(text, "    compiler = ", "    for name in compiler:", f"    compiler = {compiler!r}\n")
    text = _replace(text, 'os.path.join(kit, "dxvk26", dll)', 'os.path.join("/host/Ready", dll)')
    for old, new in (("def x64(path)", "def x86(path)"), ("x64(entry)", "x86(entry)"),
                     (r'PE\0\0d\x86', r'PE\0\0\x4c\x01'), (r'\x0b\x02', r'\x0b\x01'),
                     ("optional >= 112", "optional >= 96"), ("x64 PE32+", "i386 PE32")):
        text = _replace(text, old, new)
    return text


def _primary(text, entry):
    if entry is not None:
        text = _replace(text, '"$kit/app/"{game.exe,', f'"$kit/app/{entry.parent.as_posix()}/"{{{entry.name},')
    else:
        # Leave both allowed SDL paths empty: any such mapping fails the live check.
        text = _span(text, "for file in [Ss][Dd][Ll][23].", "runner= reader=", "")
    text = _replace(text, '"$win/"{winewayland.drv,libarm64ecfex.dll}',
                    '"$kit/files/lib/wine/i386-windows/winewayland.drv" "$win/libwow64fex.dll"')
    text = _replace(text, 'winewayland,libarm64ecfex}.so', 'winewayland,libwow64fex}.so')
    text = _replace(text, '-v win="$win"', '-v win="$kit/files/lib/wine/i386-windows"')
    for dll in ("wined3d.dll", "d3dcompiler_47.dll"):
        text = _replace(text, f'"$win/{dll}"', f'"$kit/files/lib/wine/i386-windows/{dll}"')
    return text


def _launcher(text, entry, pins):
    marker = '    source /host/Ready/cold.sh\n    trial_prepare'
    text = _replace(text, marker, f'''    (cd /host/Ready && sha256sum --quiet --strict -c - <<'CW_WOW'
{pins["wow64.tar.gz"]}  wow64.tar.gz
{pins["winewayland.drv"]}  winewayland.drv
CW_WOW
    ) || fail '32-bit component digest'
    tar --no-same-owner --no-same-permissions --keep-old-files -C kit -xzf /host/Ready/wow64.tar.gz
    [[ ! -e kit/files/lib/wine/i386-windows/winewayland.drv && ! -L kit/files/lib/wine/i386-windows/winewayland.drv ]] || fail 'conflicting PE32 driver'
    install -m 0444 /host/Ready/winewayland.drv kit/files/lib/wine/i386-windows/winewayland.drv
''' + marker)
    marker = '    for dll in "$win"/*; do'
    text = _replace(text, marker, r'''    local x86="$kit/files/lib/wine/i386-windows" wow="$pfx/drive_c/windows/syswow64"
    [[ -f $x86/ntdll.dll && -d $wow && ! -L $wow ]] || fail 'WoW64 layout'
    for dll in "$x86"/* "$dir"/*.nls; do
        [[ -f $dll && ! -L $dll ]] || fail 'unexpected Wine module'
        [[ -e $wow/${dll##*/} ]] || ln -s "$dll" "$wow/"
    done
''' + marker)
    if entry is not None:
        modules = " ".join((entry.parent / n).as_posix() for n in (entry.name, "d3d11.dll", "dxgi.dll"))
        text = _replace(text, "modules=(game.exe d3d11.dll dxgi.dll)", f"modules=({modules})")
        suffix = (entry.parent.as_posix() + "/").replace("/", "\\" * 4)
        text = _replace(text, r"\\\\app\\\\(?:game\.exe", r"\\\\app\\\\" + suffix + "(?:" + re.escape(entry.name))
    else:
        text = _replace(text, 'if [[ -f $file ]]; then modules+=("$file"); fi',
                        "[[ ! -e $file && ! -L $file ]] || fail 'unexpected SDL module'")
    text = _replace(text, "- \"$file\" <<'CW_APP_PROOF'", "- \"$file\" \"$br\" <<'CW_APP_PROOF'")
    text = _replace(text, r"DXVK: 2\.6\.0", r"DXVK: v2\.6-cwq1")
    # Failure diagnostics go to stderr only, never into the positive WLOG.
    marker = 'wine = rb"[0-9a-fA-F]'
    text = _replace(text, marker, r'''if len(sys.argv) == 3 and sys.argv[2] != "0":
    errors, modules = {}, {}
    exceptions, driver = [], {}
    for line in raw.splitlines():
        if len(line) > 1024:
            continue
        module = re.search(rb'\\([a-zA-Z0-9_.+-]{1,48}\.(?:dll|exe|drv))" at [0-9a-f]{1,16}: (?:native|builtin)', line, re.I)
        if module and len(modules) < 96:
            modules[module[1].lower()] = True
        tag = re.match(rb'(?:[a-f0-9]{4,8}:){1,2}err:([a-zA-Z0-9_:]{1,72})', line)
        seh = re.search(rb':(?:trace|warn):seh:\w+ [^\r\n]{0,48}(?:code[=: ]+|exception )(?:0x)?([0-9a-fA-F]{8})\b', line)
        if seh and len(exceptions) < 1024:
            exceptions.append(seh[1])
        info = re.fullmatch(rb'(?:err|warn|info): +(?:(DXVK: v2\.6-cwq1)|(?:[Ii]mage size|Extent) *: *([0-9]{1,5}) *x *([0-9]{1,5})|([a-zA-Z0-9_:]{2,40}):? [^\r\n]{0,100}\b(VK_ERROR_[A-Z_]{1,54})) *', line)
        if info and len(driver) < 12:
            driver[b" ".join(part for part in info.groups() if part)] = True
        if tag and len(errors) < 12:
            dll = re.search(rb'(?i)([a-z0-9_.+-]{1,48}\.(?:dll|drv|so))\b', line)
            status = re.search(rb'(?i)\b(?:0x)?([c8][a-f0-9]{7})\b', line)
            errors[(tag[1], dll[1].lower() if dll else b"-", status[1] if status else b"-")] = True
    if exceptions:
        print("CW_MODULE_SEH", b" ".join(exceptions[-8:]).decode("ascii"), file=sys.stderr)
    for row in driver:
        print("CW_MODULE_RENDER", row.decode("ascii"), file=sys.stderr)
    for reason in errors:
        print("CW_MODULE_ERROR", *(part.decode("ascii") for part in reason), file=sys.stderr)
    for part in [b"libwow64fex.dll", b"wow64.dll", b"winewayland.drv", b"unigine_x86.dll",
                 b"d3d9.dll", b"opengl32.dll", b"d3d11.dll", b"dxgi.dll", b"winevulkan.dll"]:
        if part in modules:
            print("CW_MODULE_SEEN", part.decode("ascii"), file=sys.stderr)
''' + marker)
    return _replace(text, "game.exe", entry.name, 4) if entry is not None else text
