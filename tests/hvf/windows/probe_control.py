"""Queue ONE manual request in a private, read-only WinPE lab, not proof of execution.

Before Popen, the supervisor creates probe.json (0600) beside the empty input.ctl:
{"kind":"winpe-readonly-v1","supervisor_pid":<os.getpid()>,"input_ino":<st_ino>}
Use prompt at Setup, then inspect a new frame before each --prompt-visible request.
"""

import argparse
from contextlib import contextmanager
import ctypes
import fcntl
import json
import os
from pathlib import Path
import re
import stat
import sys
import time


sys.path.insert(0, str(Path(__file__).resolve().parent))
from lab_paths import TARGET, VOLUME, external_volume
PROMPT = b"KEY shift+f10\n"
VER = b"KEY text:ver,enter\n"
SHUTDOWN = b"KEY text:wpeutil shutdown,enter\n"
ACTIONS = {"prompt": PROMPT, "ver": VER, "shutdown": SHUTDOWN, "powerbutton": b"POWERBUTTON\n"}
# The pinned reader keeps short runs intact. Never complete a partial line or replay Enter.
PRIOR = {
    "prompt": (b"",),
    "ver": (PROMPT,),
    "shutdown": (PROMPT, PROMPT + VER),
    "powerbutton": (b"", PROMPT, PROMPT + VER, PROMPT + SHUTDOWN, PROMPT + VER + SHUTDOWN),
}
# Only an explicitly attached, verified QA disk permits these fixed requests.
# Read back the volume label on the virtual console before selecting its letter.
# Each key run has a small action limit in the pinned HVF input parser.
# Start at D: (the usual second NVMe). A run can only select the last queried drive.
TOOLS = {}
volume_history = (PROMPT, PROMPT + VER)
for drive in "dcef":
    volume, launch = f"volume-{drive}", f"tools-{drive}"
    TOOLS[volume] = f"KEY text:vol {drive}:,enter\n".encode()
    TOOLS[launch] = f"KEY text:{drive}:\\qa.cmd,enter\n".encode()
    PRIOR[volume] = volume_history
    volume_history = tuple(p + TOOLS[volume] for p in volume_history)
    PRIOR[launch] = volume_history
    PRIOR["shutdown"] += volume_history + tuple(p + TOOLS[launch] for p in volume_history)
ACTIONS.update(TOOLS)
PRIOR["powerbutton"] = (b"",) + PRIOR["shutdown"] + tuple(p + SHUTDOWN for p in PRIOR["shutdown"])


def active_vm(supervisor, lab):
    # Only inspect this supervisor's direct children; no shell, signals or process starts.
    lib = ctypes.CDLL("/usr/lib/libproc.dylib")
    children = (ctypes.c_int * 16)()
    path = ctypes.create_string_buffer(4096)
    expected = os.fsencode(lab / "Contents/Resources/bridge-hvf")
    if lib.proc_listchildpids(supervisor, children, ctypes.sizeof(children)) > 0:
        for pid in children:
            if pid > 0 and lib.proc_pidpath(pid, path, len(path)) > 0 and path.value == expected:
                return pid
    raise ValueError("no live bridge-hvf child for this lab")


@contextmanager
def private_file(path, device, flags):
    leaf = path.lstat()
    if (not stat.S_ISREG(leaf.st_mode) or leaf.st_nlink != 1 or leaf.st_uid != os.geteuid()
            or leaf.st_dev != device or stat.S_IMODE(leaf.st_mode) != 0o600):
        raise ValueError(f"expected a private single-link file: {path.name}")
    fd = os.open(path, flags | os.O_NOFOLLOW_ANY | os.O_NONBLOCK)
    try:
        if not os.path.samestat(leaf, os.fstat(fd)):
            raise ValueError(f"replaced {path.name}")
        yield fd
    finally:
        os.close(fd)


def request(lab, action, prompt_visible=False):
    if action not in ACTIONS or prompt_visible != (action not in ("prompt", "powerbutton")):
        raise ValueError("only commands in the WinPE console require --prompt-visible")
    external_volume()
    lab = Path(lab).absolute()
    if (lab.parent != TARGET or not re.fullmatch(r"winpe-[a-z0-9_]{8}", lab.name)
            or VOLUME not in TARGET.parents or not VOLUME.is_mount()):
        raise ValueError("expected an external target/winpe-XXXXXXXX lab")
    root, info = TARGET.lstat(), lab.lstat()
    if (not stat.S_ISDIR(root.st_mode) or root.st_mode & 0o022 or not stat.S_ISDIR(info.st_mode)
            or stat.S_IMODE(info.st_mode) != 0o700 or not root.st_uid == info.st_uid == os.geteuid()
            or not root.st_dev == info.st_dev == VOLUME.stat().st_dev != Path("/").stat().st_dev):
        raise ValueError("expected a private owned lab on the external volume")

    control = lab / "input.ctl"
    with private_file(control, info.st_dev, os.O_RDWR | os.O_APPEND) as fd:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        with private_file(lab / "probe.json", info.st_dev, os.O_RDONLY) as marker:
            if os.fstat(marker).st_size > 4096:
                raise ValueError("oversized run marker")
            run = json.loads(os.read(marker, 4096))
        current = os.fstat(fd)
        if (not isinstance(run, dict) or run.get("kind") != "winpe-readonly-v1"
                or type(run.get("supervisor_pid")) is not int or not 1 < run["supervisor_pid"] < 2**31
                or type(run.get("input_ino")) is not int or run["input_ino"] != current.st_ino
                or os.path.lexists(lab / "receipt.json")):
            raise ValueError("invalid or completed run")
        if action in TOOLS and not re.fullmatch("[0-9a-f]{64}", str(run.get("tools_disk", ""))):
            raise ValueError("this run has no QA media")
        prior = os.pread(fd, 256, 0)
        if prior not in PRIOR[action]:
            raise ValueError("unexpected prior input or duplicate request")
        pid = active_vm(run["supervisor_pid"], lab)
        # The supervisor's timeout power button can append outside this flock.
        leaf = control.lstat()
        if (not os.path.samestat(current, leaf) or leaf.st_nlink != 1
                or leaf.st_size != len(prior) or leaf.st_ctime_ns != current.st_ctime_ns):
            raise ValueError("input.ctl changed")
        line = ACTIONS[action]
        if os.write(fd, line) != len(line):
            raise OSError("short input append; inspect lab")
        return dict(lab=lab.name, pid=pid, queued=action, offset=current.st_size,
                    bytes=len(line), time_ns=time.time_ns())


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("lab", type=Path)
    parser.add_argument("action", choices=ACTIONS)
    parser.add_argument("--prompt-visible", action="store_true",
                        help="I see an empty, focused WinPE command prompt with US key mapping")
    args = parser.parse_args(argv)
    try:
        print(json.dumps(request(args.lab, args.action, args.prompt_visible)))
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
