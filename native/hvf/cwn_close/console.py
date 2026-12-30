"""Foreground-only owner decisions, fixed guest actions and bounded VMM supervision."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager, ExitStack
from hashlib import sha256
import io
import json
import os
import re
import select
import shutil
import socket
import struct
import subprocess as sp
import termios
from threading import Event
import time
import zlib

import winarm_lab as w
from winarm_lab import require as need


FLOOR = 300 << 30
START = FLOOR + (116 * (1 << 30) + 99) // 100
MAX_FRAMES = 48
MAX_RAW = 64 << 20


def require_start(free):
    need(free >= START, "need 301.16 GiB free on the project volume")


def foreground():
    need(os.isatty(0) and os.isatty(1) and os.tcgetpgrp(0) == os.getpgrp()
         and os.ttyname(0) == os.ttyname(1) and termios.tcgetattr(0)[3] & termios.ICANON
         and not any(os.environ.get(k) for k in ("SSH_CLIENT", "SSH_CONNECTION", "SSH_TTY")),
         "local foreground canonical owner terminal required")


def environment(run, board, key, wake, ports):
    disk = run / "coast.raw"
    env = w.environment(board, run, "system", None, None, disk, record=True)
    need(env.pop("BRIDGEVM_INPUT_CONTROL") == str(run / "input.ctl")
         and ports == (188, 189) and len({key, wake, *ports}) == 4
         and env["BRIDGEVM_NVME_DISK"] == str(board / "system.raw")
         and env["BRIDGEVM_NVME_DISK2"] == str(disk)
         and env["BRIDGEVM_NVME_DISK2_WRITABLE"] == env["BRIDGEVM_EXIT_ON_RESET"] == "1"
         and env["BRIDGEVM_TPM_STATE_DIR"] == str(board / "tpm")
         and not any("winarm-lab03" in v or "winarm-coast-tools-qa" in v for v in env.values()),
         "wrong private guest")
    env.update(BRIDGEVM_VIRTIO_CONSOLE="1", BRIDGEVM_VIRTIO_GPU="1", BRIDGEVM_VIRTIO_GPU_3D="1",
               BRIDGEVM_VIRTIO_GPU_PCI_DEVICE_ID="0x1050", BRIDGEVM_VIRTIO_GPU_HOSTMEM_MIB="512",
               CW_NPT_RENDER_FD=str(ports[0]), CW_CWN_CLOSE_FD=str(ports[1]),
               CW_NVME_NO_DSM="1", CW_INPUT_FD=str(key), CW_FRAME_NOTIFY_FD=str(wake))
    return env


class Busy(Exception):
    pass


def read_exact(fd, length, offset):
    buf = os.pread(fd, length, offset)
    if len(buf) != length:
        raise Busy("incomplete frame")
    return buf


@contextmanager
def publication(run):
    w.node(run, 0o700, directory=True)
    path = run/"display.fb"
    try:
        named = w.node(path, 0o600)
    except FileNotFoundError:
        raise Busy("no frame yet") from None
    fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | w.NOFOLLOW)
    try:
        opened = os.fstat(fd)
        need(os.path.samestat(named, opened) and opened.st_size <= MAX_RAW+64, "wrong display file")
        stamp = read_exact(fd, 8, 24)
        seq, = struct.unpack("<Q", stamp)
        if not seq or seq & 1:
            raise Busy("unpublished or busy")
        head = read_exact(fd, 32, 0)
        magic, version, width, height, stride, fmt, actual = struct.unpack("<6IQ", head)
        if actual != seq:
            raise Busy("sequence changed")
        need((magic,version,fmt) == (0x42564642,1,0x34325258), "not BVFB v1 XR24")
        need(0 < width <= 2560 and 0 < height <= 1600 and 4*width <= stride <= 65536
                and height*stride <= MAX_RAW, "invalid guest geometry")
        if 64+stride*height > opened.st_size:
            raise Busy("frame not yet complete")
        yield fd,seq,width,height,stride
        if read_exact(fd,32,0) != head or os.fstat(fd).st_size != opened.st_size:
            raise Busy("publication raced")
        need(os.path.samestat(opened, w.node(path, 0o600)), "display replaced")
    finally:
        os.close(fd)


def sequence(run):
    with publication(run) as (_,seq,*_):
        return seq


def chunk(tag, body):
    return struct.pack(">I",len(body))+tag+body+struct.pack(">I", zlib.crc32(tag+body))


def image(run):
    with publication(run) as (fd,seq,width,height,stride):
        pixels = read_exact(fd,stride*height,64)
    # Never export X bytes or row padding. No third-party codec or display API.
    raw = bytearray((width*3+1)*height)
    for y in range(height):
        row = pixels[y*stride:y*stride+4*width]
        pos = y*(width*3+1)+1
        for c in range(3):
            raw[pos+c:pos+3*width:3] = row[2-c::4]
    png = (b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",width,height,8,2,0,0,0))+
           chunk(b"IDAT",zlib.compress(raw,1))+chunk(b"IEND",b""))
    return seq,png


class Captures:
    """Last two private guest BVFB publications, never a host screenshot."""
    def __init__(self, run):
        self.run, self.frames = run, run / "frames"
        self.frames.mkdir(mode=0o700)
        self.directory = w.node(self.frames, 0o700, directory=True)
        self.history = []
        self.last = None

    def check(self, item):
        path, original = item
        need(w.stamp(w.node(path, 0o600)) == original, "review image replaced")
        return str(path)

    def take(self):
        need(os.path.samestat(self.directory, w.node(self.frames, 0o700, directory=True)), "frames replaced")
        count = self.last[2] if self.last else 0
        if count >= MAX_FRAMES:
            raise Busy("capture limit")
        seq, data = image(self.run)
        need(0 < len(data) <= 4 << 20, "unexpected desktop size")
        digest = sha256(data).hexdigest()
        if self.last and (seq, digest) == self.last[:2]:
            return self.check(self.history[-1])
        need(not self.last or seq > self.last[0], "replayed publication")
        path = self.frames / f"{count + 1:02d}-{seq}.png"
        with path.open("xb") as dst:
            dst.write(data)
        self.history.append((path, w.stamp(w.node(path, 0o600))))
        self.last = seq, digest, count + 1
        if len(self.history) > 2:
            old = self.history.pop(0)
            self.check(old)
            old[0].unlink()
        return str(path)


KEYS = {"run": b"KEY win+r\n", "d": b"KEY text:d:\\qa.cmd\n",
        "enter": b"KEY enter\n", "off": b"KEY text:shutdown /s /t 0\n"}
STEPS = (
    ("desktop", "run", "Wait for the desktop and inspect it before run."),
    ("launch", "d", "Inspect Run. d types only. No manual correction."),
    ("launch-text", "enter", r"Only enter after seeing exactly D:\QA.CMD in Run."),
    ("wait-end", "run", "Wait for QA exit and desktop restoration. Only run at the restored desktop."),
    ("shutdown", "off", "Inspect Run. off types only."),
    ("shutdown-text", "enter", "Only enter after seeing exactly shutdown /s /t 0 in Run."),
    ("shutdown-requested", None, "Waiting for guest-off. No further guest keys."),
)


def verify_trace(actions):
    need(type(actions) is list and len(actions) == len(STEPS) - 1, "incomplete TTY actions")
    last, number = 0, 0
    for a, (_, action, _) in zip(actions, STEPS):
        need(set(a) == {"action", "frame", "seq", "sha256", "before_seq"} and a["action"] == action
             and all(type(a[k]) is int for k in ("frame", "seq", "before_seq"))
             and number < a["frame"] <= MAX_FRAMES and last < a["seq"] <= a["before_seq"] < 2**64
             and not (a["seq"] | a["before_seq"]) & 1 and re.fullmatch("[a-f0-9]{64}", a["sha256"]),
             "invalid action or stale review")
        last, number = a["before_seq"], a["frame"]


class Terminal:
    def __init__(self, run, link, seat, out):
        self.link, self.seat, self.out = link, seat, out
        self.captures, self.trace = Captures(run), out["actions"]
        self.until = self.floor = 0
        self.deciding = False
        self.link.settimeout(.25)
        self.report(dict(event="qa-ready"))

    @property
    def phase(self):
        return STEPS[len(self.trace)][0]

    def choices(self):
        if self.deciding:
            return ["show", "deny"] if self.seat.expires_in() else []
        if self.seat.active:
            return []
        action = STEPS[len(self.trace)][1]
        return ["frame", action] if action and time.monotonic() < self.until else ["frame"]

    def report(self, item):
        foreground()
        termios.tcflush(0, termios.TCIFLUSH)
        print(json.dumps(dict(item, qa_only=True, phase=self.phase, allowed=self.choices(),
                              hint=STEPS[len(self.trace)][2])), flush=True)

    def finish(self, allow):
        self.deciding = False
        self.until = 0
        self.out["approved"] = self.seat.decide(allow and self.phase == "wait-end")
        return dict(event="window-approved" if self.out["approved"] else "window-denied")

    def command(self, raw):
        if self.deciding:
            return self.finish(raw == b"show\n" and bool(self.seat.expires_in()))
        allowed = self.choices()
        self.until = 0
        if raw == b"frame\n" and "frame" in allowed:
            path = self.captures.take()
            seq, digest, _ = self.captures.last
            if seq > self.floor:
                self.until = time.monotonic() + 60
            return dict(event="vm-frame", seq=seq, path=path, fresh=seq > self.floor, png_sha256=digest)
        name = STEPS[len(self.trace)][1]
        if name not in allowed or raw != (name + "\n").encode():
            return dict(event="denied")
        seq, digest, number = self.captures.last
        self.captures.check(self.captures.history[-1])
        fence = sequence(self.captures.run)
        if not self.floor < seq <= fence:
            raise Busy("stale publication")
        foreground()
        self.link.sendall(KEYS[name])  # Never retry a partial send.
        self.trace.append(dict(action=name, frame=number, seq=seq, sha256=digest, before_seq=fence))
        self.floor = fence
        return dict(event="qa-sent", action=name, before_seq=fence)

    def poll(self):
        foreground()
        if not select.select([0], [], [], 0)[0]:
            return
        raw = os.read(0, 64)
        if not raw:
            raise KeyboardInterrupt("QA terminal closed")
        if not raw.endswith(b"\n") or raw.count(b"\n") != 1 or select.select([0], [], [], 0)[0]:
            self.until = 0
            self.report(dict(event="rejected-typeahead"))
            return
        try:
            result = self.command(raw)
        except Busy as exc:
            self.until = 0
            result = dict(event="frame-busy", detail=str(exc))
        self.report(result)


class LogPipe(io.RawIOBase):
    """Bound the engine-log drain even when a renderer outlives the VM."""
    def __init__(self, fd):
        self.fd = fd
        self.deadline = None

    def readable(self):
        return True

    def readinto(self, buf):
        while self.deadline is None or time.monotonic() < self.deadline:
            if select.select([self.fd], [], [], .25)[0]:
                data = os.read(self.fd, len(buf))
                buf[:len(data)] = data
                return len(data)
        raise RuntimeError("engine descendants retained stdout")


def pair(stack):
    a,b = socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM)
    for s in (a,b):
        stack.enter_context(s)
        need(s.fileno() > 2 and not s.get_inheritable() and not s.getsockname()
             and not s.getpeername(), "expected an unnamed pair")
    return a,b


def stop(vm):
    if vm.poll() is None:
        vm.terminate()
        try:
            vm.wait(timeout=25)
        except sp.TimeoutExpired:
            vm.kill()
            vm.wait(timeout=5)


def watch(run, seat, vm, writer, ready, link, notifications, out):
    start = next_check = time.monotonic()
    tty = None
    poll = select.poll()
    notify = notifications.fileno()
    channel = seat.fileno()
    poll.register(notify, select.POLLIN)
    poll.register(channel, select.POLLIN)
    while vm.poll() is None:
        now = time.monotonic()
        need(now - start < 420 and (tty or now - start < 60), "operator or input deadline")
        if now >= next_check:
            reserve(out)
            next_check = now + 1
        if writer.done():
            writer.result()
            vm.wait(timeout=3)
            return
        if not tty and ready.is_set():
            tty = Terminal(run, link, seat, out)
            poll.register(0, select.POLLIN)
        if tty:
            foreground()
            if tty.deciding and not seat.expires_in():
                tty.report(tty.finish(False))
        # The absolute ticket deadline owns the choice, not the housekeeping tick.
        timeout = 200
        if tty and tty.deciding:
            timeout = min(timeout, (seat.expires_in() + 999_999) // 1_000_000)
        events = dict(poll.poll(timeout))
        if notify in events:
            data = notifications.recv(65536)
            if not data:
                poll.unregister(notify)
            out["notify_bytes"] += len(data)
        if channel in events:
            poll.unregister(channel)
            if not tty or tty.phase != "wait-end":
                raise RuntimeError("unexpected renderer activity before launch")
            tty.until = 0
            try:
                if seat.active:
                    result = seat.collect()
                    tty.report(dict(event="window-drained", report=result))
                else:
                    out["candidate"] = seat.candidate()
                    tty.deciding = True
                    tty.report(dict(event="choose-window", app="CWSCENE.EXE", **out["candidate"],
                                    expires_ms=seat.expires_in() // 1000000,
                                    prompt="show to open this native window, deny to decline"))
            except (RuntimeError, OSError) as error:
                # Keep the separate guest console alive for display recovery
                # and guest-off. Failure cannot count as a valid report.
                seat.active = False
                out["window_error"] = str(error)
                tty.report(dict(event="window-failed", reason=str(error)))
        elif 0 in events:
            before = seat.active
            tty.poll()
            if seat.active and not before:
                poll.register(channel, select.POLLIN)


def reserve(out):
    free = shutil.disk_usage(w.TARGET).free
    out["low"] = min(free, out["low"])
    need(free > FLOOR and out["free"] - free < 768 << 20, "external storage reserve")
    return free


def boot(run, board, fd, helper, seat, out):
    foreground()
    out.update(actions=[], notify_bytes=0, pipes_closed=False, renderer_pid=seat.pid)
    with ExitStack() as stack:
        link, key = pair(stack)
        events, wake = pair(stack)
        log = stack.enter_context((run / "engine.log").open("xb", buffering=0))
        ready = Event()
        with seat.endpoints() as ports:
            handles = (fd, key.fileno(), wake.fileno(), *ports)
            need(len(set(handles)) == 5 and min(handles) > 2, "overlapping descriptors")
            env = environment(run, board, *handles[1:3], ports)
            out["at_launch"] = reserve(out)
            require_start(out["at_launch"])
            foreground()
            vm = sp.Popen([helper], cwd=run, env=env, pass_fds=handles, stdin=sp.DEVNULL,
                          stdout=sp.PIPE, stderr=sp.STDOUT, start_new_session=True, umask=0o077, bufsize=0)
            out["vm_pid"] = vm.pid
        try:
            key.close()
            wake.close()
            reader = LogPipe(vm.stdout.fileno())
            with io.BufferedReader(reader) as lines, ThreadPoolExecutor(max_workers=1) as io_pool:
                writer = io_pool.submit(w.copy_engine_log, lines, log, ready)
                try:
                    watch(run, seat, vm, writer, ready, link, events, out)
                finally:
                    try:
                        stop(vm)
                    finally:
                        reader.deadline = time.monotonic() + 3
                    writer.result(timeout=4)
                    out["pipes_closed"] = True
        finally:
            try:
                stop(vm)
            finally:
                out["exit"] = vm.poll()
                vm.stdout.close()
                os.fsync(log.fileno())
                need(os.path.samestat(os.fstat(log.fileno()), w.node(run / "engine.log", 0o600)),
                         "replaced engine log")
