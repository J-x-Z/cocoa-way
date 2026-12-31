"""Translate only the public WDK repr(C) entries used by this Win64 client."""
import re

STRUCTS = """D3DDDI_ALLOCATIONINFO D3DDDI_ALLOCATIONLIST D3DDDI_PATCHLOCATIONLIST
D3DKMT_DEVICE_IDS D3DKMT_QUERY_DEVICE_IDS D3DKMT_ADAPTERINFO D3DKMT_ENUMADAPTERS2
D3DKMT_CREATEDEVICE D3DKMT_DESTROYDEVICE D3DKMT_OPENADAPTERFROMHDC D3DKMT_CLOSEADAPTER
D3DKMT_QUERYADAPTERINFO D3DKMT_CREATECONTEXTVIRTUAL D3DKMT_CREATECONTEXT D3DKMT_DESTROYCONTEXT
D3DKMT_CREATEALLOCATION D3DKMT_DESTROYALLOCATION D3DKMT_LOCK D3DKMT_UNLOCK D3DKMT_ESCAPE
D3DKMT_SUBMITCOMMAND D3DKMT_RENDER D3DKMT_SIGNALSYNCHRONIZATIONOBJECT2
D3DDDI_SYNCHRONIZATIONOBJECTINFO2_0_4 D3DDDI_SYNCHRONIZATIONOBJECTINFO2
D3DKMT_CREATESYNCHRONIZATIONOBJECT2 D3DKMT_DESTROYSYNCHRONIZATIONOBJECT
D3DKMT_SIGNALSYNCHRONIZATIONOBJECTFROMGPU D3DKMT_WAITFORSYNCHRONIZATIONOBJECTFROMCPU""".split()
SCALAR = """D3DDDI_ALLOCATIONINFO_0 D3DDDI_ALLOCATIONLIST_0 D3DDDI_PATCHLOCATIONLIST_0
D3DDDI_SYNCHRONIZATIONOBJECT_TYPE D3DDDI_SYNCHRONIZATIONOBJECT_FLAGS D3DDDI_CREATECONTEXTFLAGS
D3DDDI_ESCAPEFLAGS D3DKMT_CREATEDEVICEFLAGS D3DKMT_ESCAPETYPE D3DKMT_CLIENTHINT
D3DDDI_WAITFORSYNCHRONIZATIONOBJECTFROMCPU_FLAGS D3DKMT_RENDERFLAGS
D3DKMT_SUBMITCOMMANDFLAGS KMTQUERYADAPTERINFOTYPE""".split()
SPECIAL = {
    "D3DKMT_CREATEDEVICE_0": "union { UINT hAdapter; void *pAdapter; };",
    "D3DKMT_RENDER_0": "union { UINT hDevice; UINT hContext; };",
    "D3DKMT_CREATEALLOCATION_0": "const void *pPrivateDriverData;",
    "D3DKMT_CREATEALLOCATION_1": "D3DDDI_ALLOCATIONINFO *pAllocationInfo;",
    "D3DKMT_CREATEALLOCATIONFLAGS": "struct { UINT CreateResource:1, CreateShared:1, other:30; } Flags;",
    "D3DDDICB_LOCKFLAGS": "struct { UINT unused:4, LockEntire:1, rest:27; } Flags;",
    "D3DDDICB_SIGNALFLAGS": "struct { UINT unused:1, EnqueueCpuEvent:1, rest:30; } Flags;",
    "D3DKMT_SIGNALSYNCHRONIZATIONOBJECT2_0": "union { HANDLE CpuEventHandle; UINT64 Reserved[8]; };",
    "D3DKMT_SIGNALSYNCHRONIZATIONOBJECTFROMGPU_0":
        "union { const UINT64 *MonitoredFenceValueArray; UINT64 Reserved[8]; };",
    "D3DDDI_SYNCHRONIZATIONOBJECTINFO2_0":
        "union { D3DDDI_SYNCHRONIZATIONOBJECTINFO2_0_4 MonitoredFence; UINT64 Reserved[8]; };",
}


def member(name, typ):
    if typ in SPECIAL:
        return SPECIAL[typ]
    array = re.fullmatch(r"\[(\w+); (\d+)\]", typ)
    if array:
        return member(name + "[" + array[2] + "]", array[1])
    if typ.startswith("*"):
        return ("const " if typ.startswith("*const ") else "") + member("*" + name, typ.split(" ", 1)[1])
    typ = typ.split("::")[-1]
    if typ in SCALAR or typ == "u32":
        typ = "UINT"
    elif typ not in STRUCTS + ["LUID", "HDC", "HANDLE", "BOOL"]:
        typ = {"u64": "UINT64", "c_void": "void"}[typ]
    return typ + " " + name + ";"


def emit(src, out):
    wdk = (src / "wdk.rs").read_text()
    renderer = (src / "src/virtio/neptune/npt_renderer_virtgpu_win32.c").read_text()
    output = ["/* Derived from microsoft/windows-rs, MIT; see windows-license. */",
              "#pragma once", "#include <windows.h>", "#include <stddef.h>", "typedef UINT D3DKMT_HANDLE;"]
    for name in ("D3DKMT_CLIENTHINT_VULKAN", "D3DDDI_MONITORED_FENCE", "KMTQAITYPE_PHYSICALADAPTERDEVICEIDS",
                 "KMTQAITYPE_UMDRIVERPRIVATE"):
        value = re.search("pub const " + name + r": \w+ = \w+\((\d+)\);", wdk)[1]
        output.append(f"#define {name} {value}")
    for name in STRUCTS:
        body = re.search("pub struct " + name + r" \{([^}]*)\}", wdk)[1]
        fields = re.findall(r"    pub (\w+): (.*),", body)
        if not fields or len(fields) != body.count("pub "):
            raise ValueError(name)
        output.append("typedef struct { " + " ".join(member(*f) for f in fields) + " } " + name + ";")
        if "PFN" + name + " " in renderer:
            output.append(f"typedef NTSTATUS (APIENTRY *PFN{name})({name} *);")
    for name, size in {"CREATECONTEXTVIRTUAL": 40, "CREATECONTEXT": 96, "CREATEDEVICE": 64,
                       "CREATEALLOCATION": 72, "CREATESYNCHRONIZATIONOBJECT2": 96,
                       "SIGNALSYNCHRONIZATIONOBJECTFROMGPU": 80, "SUBMITCOMMAND": 384,
                       "ESCAPE": 32, "QUERYADAPTERINFO": 24, "ADAPTERINFO": 20,
                       "OPENADAPTERFROMHDC": 24}.items():
        output.append(f'_Static_assert(sizeof(D3DKMT_{name}) == {size}, "{name}");')
    for name, field, offset in [("SUBMITCOMMAND", "pPrivateDriverData", 288),
                                ("SUBMITCOMMAND", "HistoryBufferArray", 376),
                                ("CREATEALLOCATION", "pAllocationInfo", 48),
                                ("CREATESYNCHRONIZATIONOBJECT2", "Info.MonitoredFence.FenceValueCPUVirtualAddress", 24)]:
        output.append(f'_Static_assert(offsetof(D3DKMT_{name}, {field}) == {offset}, "{field}");')
    (out / "d3dkmthk.h").write_text("\n".join(output) + "\n")
    (out / "d3dukmdt.h").write_text('#include "d3dkmthk.h"\n')
