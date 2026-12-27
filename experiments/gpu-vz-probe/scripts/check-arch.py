#!/usr/bin/env python3
"""Accept only named real guest receipts, including independent offline readback."""
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess

root = Path(__file__).resolve().parent.parent
evidence = root / "evidence/arch"

def require(condition, message):
    if not condition:
        raise SystemExit("ARCH_CHECK_FAIL " + message)

def phase(filename, name):
    path = evidence / filename
    text = path.read_text(errors="replace")
    receipt = json.loads(path.with_suffix(path.suffix + ".receipt.json").read_text())
    require(receipt["returncode"] == 0 and not receipt["timed_out"]
            and not receipt["budget_exceeded"] and receipt["monitor_error"] is None, filename + " watchdog")
    require("ARCH_PHASE_RESULT phase=" + name + " exit=0" in text, filename + " guest phase")
    require('"event":"arch_guest_stopped"' in text, filename + " real poweroff")
    require('"event":"arch_forced_stop"' not in text, filename + " forced stop")
    require(not re.search(r"BUG:|Oops:|Kernel panic|Disabling IRQ|nobody cared", text), filename + " kernel failure")
    require('"failures":0' in text, filename + " host backend")
    return text

failed = (evidence / "packages-download1.log").read_text(errors="replace")
require("filemap_unaccount_folio" in failed and '"event":"arch_forced_stop"' in failed,
        "retain original 7.1.6 failure without calling it clean persistence")
uio = (evidence / "g0-irq1.log").read_text(errors="replace")
require("nobody cared" in uio and "ARCH_PHASE_RESULT phase=g0 exit=1" in uio,
        "retain unsuccessful generic UIO experiment")
fsck = json.loads((evidence / "fsck-after-oops.log.receipt.json").read_text())
require(fsck["returncode"] == 0, "offline post-Oops filesystem check")
installed = phase("packages-repair4.log", "repair")
require("ARCH_PINNED_INSTALL_PLAN_PASS" in installed, "exact frozen full-update graph")
require("ARCH_ALL_98_PINNED_VERSIONS_PASS" in installed, "all upgraded versions and package dependency consistency")
require("ARCH_ALL_98_PINNED_FILES_PRESENT_PASS" in installed, "not just package database version labels")
g0 = phase("g0-virtio3.log", "g0")
require('"completed":81' in g0 and '"features_low":805306373' in g0
        and '"features_high":5' in g0, "kernel transport features and exact host count")
require("G0_LAB63_KERNEL_ECHO_FAIL" not in g0, "no failed driver probe hidden by later markers")
receipts = re.findall(r"G0_LAB63_KERNEL_ECHO_PASS rounds=(\d+) callbacks=(\d+) irq_context_callbacks=(\d+) bytes=(\d+) exact_echo=true", g0)
# printk is captured once directly and can also be repeated by dmesg.
require(set(receipts) == {(str(n), str(n), str(n), "256") for n in (1, 16, 64)}, "IRQ callback and exact echo counts")
require("ARCH_G0_LAB63_MODULE_CYCLES_PASS cycles=3" in g0, "reset/unload cycles")
vk = phase("vulkan1.log", "vulkan")
require("VULKAN_COMPUTE_PASS elements=4096 shader_dispatch=true fence_signaled=true exact_readback=true software_cpu=true" in vk,
        "real Vulkan software dispatch and fence")
require("deviceType=4" in vk and "driverName=llvmpipe" in vk, "CPU renderer classification")
require("VULKAN_FORCED_VENUS_RESULT exit=1" in vk, "negative Venus discovery receipt")
persistent = phase("persistence1.log", "persistence")
require("ARCH_UPDATED_PERSISTENCE_PASS" in persistent, "updated persistent guest check")
for receipt_text in (g0, vk, persistent):
    require("7.2.11-1-aarch64-ARCH" in receipt_text, "updated signed distro kernel in accepted runs")
    require("ARCH_GUEST_ACCOUNT_POLICY root=L alarm=L ssh=masked" in receipt_text,
            "stock guest credentials locked and SSH masked")
commands = sorted(path for path in evidence.glob("command-*.log")
                  if "ARCH_REUSABLE_COMMAND_SMOKE_PASS" in path.read_text(errors="replace"))
require(bool(commands), "reusable command actually executed")
command = phase(commands[-1].name, "command")
require("locked_passwords=true ssh_inactive=true" in command, "reusable guest shell account policy")
readback = (evidence / "guest-results/compute-readback.bin").read_bytes()
expected = b"".join(struct.pack("<I", (i * 1664525 + 1013904223) & 0xffffffff) for i in range(4096))
require(readback == expected, "independent 4096-word output verification")
digest = hashlib.sha256(readback).hexdigest()
require(digest in vk and digest in persistent, "same output persisted across fresh guest boots")
final_check = json.loads((evidence / "fsck-final.log.receipt.json").read_text())
require(final_check["returncode"] == 0, "final offline filesystem check")
opened = subprocess.run(["lsof", "-t", str(root / ".build/arch/root.ext4")], capture_output=True, text=True)
require(opened.returncode == 1 and not opened.stdout.strip(), "no owned disk user remains")
processes = subprocess.run(["ps", "-axo", "pid=,ppid=,command="], capture_output=True, text=True, check=True).stdout
(evidence / "processes-final.log").write_text(processes)
owned_markers = [str(root / name) for name in (".build/arch/arch-host", ".build/gpu-vz-probe boot",
                 ".build/g0-real-package", "scripts/build-arch.sh", "scripts/build-real-package.sh")]
active = [line for line in processes.splitlines() if any(marker in line for marker in owned_markers)
          or (str(root) in line and re.search(r"/(swiftc|swift-frontend|clang|gcc)( |$)", line))]
require(not active, "owned VM/builder still active")
summary = {"g0_lab63_cpu_irq": "GO bounded lab scope", "arch_persistence": "GO after offline fsck and updated kernel",
           "vulkan_software_compute": "GO", "vulkan_hardware": "NO-GO not implemented",
           "reusable_guest_command": "GO bounded 100-second shell script", "g1_standard_gpu_commands": "NOT IMPLEMENTED",
           "readback_sha256": digest, "owned_vms_builders": "NONE"}
(evidence / "acceptance.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps(summary))
