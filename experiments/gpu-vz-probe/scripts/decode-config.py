#!/usr/bin/env python3
"""Extract the real running guest's /proc/config.gz console receipt."""
import gzip
from pathlib import Path
root = Path(__file__).resolve().parent.parent
lines = (root / "evidence/advance-guest-assets.log").read_text().splitlines()
payload = b"".join(bytes.fromhex(line.split(" ", 1)[1]) for line in lines if line.startswith("G0_CONFIG_HEX "))
if not payload:
    raise SystemExit("No actual guest config was exposed")
config = gzip.decompress(payload)
(root / "evidence/advance-kernel.config").write_bytes(config)
for line in config.decode().splitlines():
    if any(word in line for word in ["CONFIG_UIO", "CONFIG_VFIO", "CONFIG_MODULE", "CONFIG_IKCONFIG", "CONFIG_KHEADERS", "CONFIG_IOMMU"]):
        print(line)
