"""Ordered alternatives used by the VM launcher and its independent receipt check."""
import hashlib
import stat


PAIRS = {
    "rows": ("baseline", "trim"),
    "reuse": ("trim", "reuse"),
    "waypipe": ("waypipe", "reuse"),
    "rect": ("reuse", "rect"),
    "waypipe-rect": ("waypipe", "rect"),
    "regions": ("rect", "regions"),
    "waypipe-regions": ("waypipe", "regions"),
    "fused": ("regions", "fused"),
    "waypipe-fused": ("waypipe", "fused"),
    "fused-profile": ("regions-profile", "fused-profile"),
    "vsock": ("console-fused", "vsock-fused"),
    "vsock-repaint": ("console-fused", "vsock-fused"),
    "waypipe-repaint": ("waypipe", "fused"),
}

# Arch Linux ARM 7.1.6-1-aarch64-ARCH, kernel/net/vmw_vsock. Include
# identical modules in each boot, without mounting a host directory.
VSOCK = {
    "vsock.ko": "1078aabe234b172e396ad736972be0863bbf91bf7ec387369139db4eb5de87b9",
    "vmw_vsock_virtio_transport_common.ko": "03c8cae03ed06e652c0a29b23c18ccee6760992640e16c56f6d5aa4ce9849da1",
    "vmw_vsock_virtio_transport.ko": "7c97a1152dd0310dd2c73ffa5148b2c23e125365aebeb866e04b915dfbed6649",
}


def socket_files(directory):
    files = []
    for name, digest in VSOCK.items():
        path = directory / name
        if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= 8 << 20:
            raise ValueError("missing pinned Arch module: " + name)
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError("wrong Arch module: " + name)
        files.append((name, stat.S_IFREG | 0o444, data))
    return files


def socket_receipts(rows, mode):
    for prefix in ("CW_PTY_ACCEPTED", "CW_PTY_CONNECTED"):
        expected = [prefix + " 3"] if mode == "vsock-fused" else []
        if [row for row in rows if row.startswith(prefix)] != expected:
            raise ValueError("unexpected socket lane count for " + mode)


def repaint(comparison):
    return comparison in ("vsock-repaint", "waypipe-repaint")


STAGES = {"read", "compare", "queue", "pack", "transfer"}


def guest_stages(lines, comparison=None):
    """One summary per stage for eligible large frames, independent of PTY markers."""
    stages = {}
    for line in lines:
        if not line.startswith("CW_SHM_STAGE"):
            continue
        if comparison != "fused-profile":
            raise ValueError("unexpected guest SHM profile")
        tag, name, *values = line.split(" ")
        if (tag != "CW_SHM_STAGE" or name not in STAGES or name in stages or len(values) != 6
                or not all(v.isascii() and v.isdecimal() for v in values)):
            raise ValueError("invalid or duplicate guest SHM stage")
        count, total, p50, p95, p99, maximum = map(int, values)
        if not count or not p50 <= p95 <= p99 <= maximum <= total:
            raise ValueError("inconsistent guest SHM timings")
        stages[name] = dict(count=count, total_ns=total, p50_ns=p50, p95_ns=p95, p99_ns=p99, max_ns=maximum)
    if comparison == "fused-profile" and stages.keys() != STAGES:
        raise ValueError("missing guest SHM stages")
    return stages
