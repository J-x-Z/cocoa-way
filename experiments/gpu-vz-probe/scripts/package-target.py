#!/usr/bin/env python3
"""Add only a disposable executable target; never edit stable or upstream sources."""
from pathlib import Path
root = Path(__file__).resolve().parent.parent
manifest = root / ".build/package-work/containerization/Package.swift"
text = manifest.read_text().split("\n// G0_DISPOSABLE_TARGET")[0]
text = text.replace('.macOS("15.0")', '.macOS("27.0")')
text += '''
// G0_DISPOSABLE_TARGET
package.products.append(.executable(name: "g0-containerization-probe", targets: ["G0Probe"]))
package.targets.append(.executableTarget(name: "G0Probe",
    dependencies: ["Containerization", "ContainerizationExtras"],
    swiftSettings: [.swiftLanguageMode(.v5), .unsafeFlags(["-warnings-as-errors"])]))
'''
if manifest.read_text() != text:
    manifest.write_text(text)
lock = manifest.with_name("Package.resolved")
if lock.exists():
    lock.rename(lock.with_suffix(".resolved.upstream"))
