"""Cold-start adapter to the Mac Neptune broker. No command or path from the VM.

The launcher has already verified the local kit and the exact PE pair on its
private media. One foreground owner drives this object outside the AppKit loop.
"""
from contextlib import contextmanager
import ctypes as ct
import fcntl
import os
import signal
import struct
import time

from audit import CLIENT_SHA, NAME, SCENE


# Host ABI only. The C broker owns decisions, validates the entire envelope,
# identity, lifetime, close, renderer source, GPU and CA accounting.
_TARGET = struct.Struct("<32s32s32s4I")
_TICKET = struct.Struct("<IIQQQ112s4IQQ")
_REPORT = struct.Struct("<IIQ64s7Q")
_RENDER, _STOP = 188, 189


def _api(path):
    lib = ct.CDLL(os.fspath(path), mode=os.RTLD_LOCAL | os.RTLD_NOW)
    ptr, out, flag = ct.c_void_p, ct.POINTER(ct.c_int), ct.c_bool
    for name, result, args in (
        ("start", ptr, [ptr, ptr, out, out, out]),
        ("watch", ct.c_int, [ptr]),
        ("candidate", flag, [ptr, ptr]),
        ("decide", flag, [ptr, ptr, flag]),
        ("collect", flag, [ptr, ptr]),
        ("dispose", None, [ct.POINTER(ptr)]),
    ):
        fn = getattr(lib, "cwno_" + name)
        fn.argtypes, fn.restype = args, result
    return lib


def _group_active(pid):
    try:
        os.killpg(pid, 0)
        return True
    except ProcessLookupError:
        return False


def _reap(pid):
    # The worker belongs to virgl, not to Python. Never signal a recycled PID
    # after waitpid, nor a group unless its still-owned leader is in it.
    for sig, seconds in ((None, 4), (signal.SIGTERM, 2), (signal.SIGKILL, 2)):
        if sig:
            try:
                if os.getpgid(pid) == pid:
                    os.killpg(pid, sig)
            except ProcessLookupError:
                pass
        until = time.monotonic() + seconds
        while time.monotonic() < until:
            done, status = os.waitpid(pid, os.WNOHANG)
            if done:
                while _group_active(pid) and time.monotonic() < until:
                    time.sleep(.025)
                return os.waitstatus_to_exitcode(status), sig is None and not _group_active(pid)
            time.sleep(.025)
    raise TimeoutError("Neptune group did not exit")


@contextmanager
def sponsor(*, library, server, dxmt, d3d12, temporary):
    """Paths and the two exact 32-byte digests are from the sealed host plan."""
    lib = _api(library)
    paths = (ct.c_char_p * 4)(*(os.fsencode(p) for p in (server, dxmt, d3d12, temporary)))
    target = _TARGET.pack(NAME.encode("ascii"), bytes.fromhex(SCENE), bytes.fromhex(CLIENT_SHA),
                          960, 540, 0, 0)
    pid, gpu, stop = ct.c_int(-1), ct.c_int(-1), ct.c_int(-1)
    owner = ct.c_void_p(lib.cwno_start(paths, target, ct.byref(pid), ct.byref(gpu), ct.byref(stop)))
    if not owner.value:
        raise RuntimeError("Neptune did not start")
    seat = _Seat(lib, owner, pid.value, target, [gpu.value, stop.value])
    try:
        yield seat
    finally:
        seat._disconnect()
        lib.cwno_dispose(ct.byref(owner))
        seat.status, seat.stopped = _reap(seat.pid)


class _Seat:
    def __init__(self, lib, owner, pid, target, streams):
        self._lib, self._owner, self.pid = lib, owner, pid
        self._target, self._streams = target, streams
        self._ticket = self._until = self.report = self.status = None
        self.active = self.stopped = False

    def _disconnect(self):
        while self._streams:
            os.close(self._streams.pop())

    @contextmanager
    def endpoints(self):
        """Enter directly around one Popen(pass_fds=...). No parent copies after."""
        if len(self._streams) != 2:
            raise RuntimeError("endpoints already transferred")
        try:
            for original, slot in zip(tuple(self._streams), (_RENDER, _STOP)):
                fd = fcntl.fcntl(original, fcntl.F_DUPFD_CLOEXEC, slot)
                self._streams.append(fd)
                if fd != slot:
                    raise RuntimeError("reserved VMM descriptor already in use")
            yield (_RENDER, _STOP)
        finally:
            self._disconnect()

    def fileno(self):
        return self._lib.cwno_watch(self._owner)

    def candidate(self):
        """Return host-verifiable fields only. Never send the nonce to the UI."""
        msg = ct.create_string_buffer(_TICKET.size)
        if not self._lib.cwno_candidate(self._owner, msg):
            raise RuntimeError("no valid Neptune worker")
        magic, parent, session, generation, expires, target, kind, server, worker, context, nonce, created = (
            _TICKET.unpack(msg.raw))
        if (magic != 0x314F5743 or kind != 2 or parent != os.getpid() or target != self._target
                or not (session and generation and nonce and context) or server != self.pid
                or worker <= 1 or worker == server or os.getpgid(worker) != server):
            raise RuntimeError("unexpected Neptune worker")
        self._ticket, self._nonce = msg, nonce
        self._until = min(expires, created + 12_000_000_000)
        return dict(group=server, worker=worker, context=context)

    def expires_in(self):
        if self._ticket is None:
            return 0
        return max(0, self._until - time.clock_gettime_ns(time.CLOCK_MONOTONIC))

    def decide(self, allow):
        if self._ticket is None:
            raise RuntimeError("no pending decision")
        ticket, self._ticket = self._ticket, None
        self.active = self._lib.cwno_decide(self._owner, ticket, allow is True)
        return self.active

    def collect(self):
        msg = ct.create_string_buffer(_REPORT.size)
        if not self.active or not self._lib.cwno_collect(self._owner, msg):
            raise RuntimeError("Neptune window did not drain")
        self.active = False
        kind, clean, nonce, _, copied, a, b, submitted, gpu, ca, shown = _REPORT.unpack(msg.raw)
        if (kind, clean, nonce) != (4, 1, self._nonce):
            raise RuntimeError("unexpected Neptune close ticket")
        self.report = dict(copied=copied, borrowed=[a, b], submitted=submitted,
                           gpu_completed=gpu, ca_returned=ca, ca_positive=shown)
        return self.report
