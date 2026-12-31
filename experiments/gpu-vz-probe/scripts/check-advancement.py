#!/usr/bin/env python3
"""Fail closed on the exact local G0 advancement receipts; do not launch a VM."""
import json
from pathlib import Path
import re

root = Path(__file__).resolve().parent.parent
evidence = root / "evidence"
checks = []

def check(name, passed):
    checks.append({"name": name, "passed": bool(passed)})

def receipt(path):
    data = json.loads(path.with_suffix(path.suffix + ".receipt.json").read_text())
    check(path.name + "-exit", data["returncode"] == 0 and not data["timed_out"]
          and not data["budget_exceeded"] and data.get("monitor_error") is None)

def events(text):
    return [json.loads(line) for line in text.splitlines() if line.startswith("{")]

for index in [2, 3, 4]:
    log = evidence / f"advance-cpu-irq{index}.log"
    text = log.read_text()
    receipt(log)
    match = re.search(r"G0_CPU_IRQ_HANDLER_ECHO_PASS before=(\d+) after=(\d+) delta=(\d+) bytes=30", text)
    check(f"irq-{index}-cpu-handler", match and int(match[2]) > int(match[1])
          and int(match[3]) == int(match[2]) - int(match[1]))
    summary = [item for item in events(text) if item.get("event") == "console_irq_summary"]
    check(f"irq-{index}-echo", len(summary) == 1 and summary[0]["failures"] == 0
          and summary[0]["tx_bytes"] == summary[0]["rx_bytes"] == 30
          and '"event":"guest_stopped"' in text and "Kernel panic" not in text)

required_guest = ["G0_GUEST_PASS", "G0_GUEST_RAM_MAPPING_OK", "G0_SHARED_BIDIRECTIONAL_UNMAP_REMAP_OK",
                  "G0_MALFORMED_REJECTED cases=4", "G0_TIMEOUT_EXPECTED", "G0_TIMEOUT_RECOVERY_OK",
                  "G0_RESET_RENEGOTIATION_ECHO_OK", "G0_PENDING_RESET_CANCEL_OK"]
for index in [2, 3, 4]:
    log = evidence / f"advance-real-package-runtime{index}.log"
    text = log.read_text()
    boot = (root / f".build/real-runtime{index}/boot.log").read_text()
    receipt(log)
    records = events(text)
    names = [item.get("event") for item in records]
    lifecycle = ["real_configureVZ", "real_didCreate", "real_package_instance_created",
                 "real_package_agent_connected", "real_willStop", "real_package_vm_stopped_and_released"]
    check(f"package-{index}-lifecycle", all(name in names for name in lifecycle)
          and [names.index(name) for name in lifecycle] == sorted(names.index(name) for name in lifecycle)
          and records[-1].get("actual_package_linked") is True
          and records[-1].get("vminitd_agent_lifecycle") is True)
    check(f"package-{index}-guest", all(marker in boot for marker in required_guest)
          and not any(marker in boot for marker in ["G0_GUEST_FAIL", "Kernel panic"]))
    summary = [item for item in records if item.get("event") == "host_summary"]
    check(f"package-{index}-host", len(summary) == 1 and summary[0]["completed"] == 71
          and summary[0]["rejected"] == 4 and summary[0]["failures"] == 0
          and "operation_failed" not in names and "real_package_agent_error" not in names)

build = evidence / "advance-real-package-build10.log"
receipt(build)
check("package-build-complete", "Build complete!" in build.read_text())
integrity = evidence / "advance-source-integrity-final.log"
receipt(integrity)
data = json.loads(integrity.read_text().splitlines()[-1])
check("upstream-archive-files-unmodified", data["mismatches"] == [] and data["archive_files_checked"] == 11150)
summary = {"checks": checks, "passed": all(item["passed"] for item in checks),
           "G0": "CONDITIONAL", "remaining": "lab ID 63 direct CPU IRQ-handler receipt; ID 3 route is proven"}
(evidence / "advancement-summary.json").write_text(json.dumps(summary, indent=2) + "\n")
print(json.dumps(summary))
raise SystemExit(not summary["passed"])
