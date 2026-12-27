"""python3 -IB -m unittest discover -s experiments/windows-graphics/host"""

from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import inspect_host as host


RAM = 'name "ramfb", bus System, desc "ram framebuffer standalone device"'
GPU = "virtio-gpu-pci"
GL = "virtio-ramfb-gl"
SHARED = "  blob=<bool>            - on/off (default: off)\n  hostmem=<size> -  (default: 0)\n"
DX = "  neptune=<bool> - on/off (default: off)\n"
VK = "  venus=<bool> - on/off (default: off)\n"


def inventory(*rows):
    return "Display devices:\n" + "\n".join(rows) + "\n\nSound devices:\n"


def options(name, props):
    return name + " options:\n" + props


def check(name, props):
    return host.evaluate(inventory(RAM, f'name "{name}", bus PCI'), {name: options(name, props)})


class Capabilities(unittest.TestCase):
    def test_display_and_shared_memory_are_not_3d(self):
        self.assertEqual(host.evaluate(inventory(RAM), {})["status"], "display_only")
        result = check(GPU, SHARED + "  virtio-backend=<child<virtio-gpu-device>>\n")
        self.assertEqual(result["status"], "display_only")
        self.assertEqual(result["devices"][GPU], {"advertised": ["blob", "hostmem"], "routes": []})

    def test_independent_protocols(self):
        for name in (GL, "virtio-gpu-gl-pci", "virtio-vga-gl"):
            for props, status, routes in (
                (DX, "neptune_advertised", ["neptune"]),
                (VK, "venus_advertised", ["venus"]),
                (DX + VK, "neptune_advertised", ["neptune", "venus"]),
            ):
                with self.subTest(name=name, props=props):
                    result = check(name, SHARED + props)
                    self.assertEqual(result["status"], status)
                    self.assertEqual(result["devices"][name]["routes"], routes)

    def test_gl_drm_and_substrings_are_not_neptune(self):
        for props in (SHARED, SHARED + "  drm_native_context=<bool> - neptune venus\n",
                      DX + VK + "  blob=<bool>\n  max_hostmem=<size>\n",
                      DX + VK + "  hostmem=<size>\n  x-blob=<bool>\n"):
            self.assertEqual(check(GL, props)["status"], "virgl_unverified")
        self.assertEqual(check(GPU, "  virgl=<bool>\n")["status"], "virgl_unverified")
        bus = inventory('name "virtio-gpu-gl-device", bus virtio-bus')
        self.assertEqual(host.evaluate(bus, {})["status"], "virgl_unverified")

    def test_no_cross_device_join(self):
        other = "virtio-gpu-gl-pci"
        listing = inventory(f'name "{GL}", bus PCI', f'name "{other}", bus PCI')
        details = {GL: options(GL, SHARED + VK), other: options(other, DX)}
        self.assertEqual(host.evaluate(listing, details)["status"], "venus_advertised")
        del details[other]
        self.assertEqual(host.evaluate(listing, details)["status"], "unknown")

    def test_fail_closed(self):
        row = f'name "{GL}", bus PCI'
        for listing in ("", inventory("garbled"), inventory(row, row), inventory(row + "e"),
                        inventory('name "other", bus PCI, alias "virtio-ramfb-gl"')):
            self.assertEqual(host.evaluate(listing, {GL: options(GL, SHARED + DX)})["status"],
                             "unknown")
        for text in ("", None, options(GL, SHARED + DX).rstrip(),
                     options(GPU, SHARED + DX), options(GL, SHARED + DX + DX),
                     options(GL, SHARED + "  neptune=<str>\n"), options(GL, SHARED + "  nept")):
            self.assertEqual(host.evaluate(inventory(row), {GL: text})["status"], "unknown")
        self.assertEqual(check(GPU, SHARED + DX)["status"], "unknown")


class LocalQuery(unittest.TestCase):
    prefixes = [host.lab_paths.TARGET / name for name in ("brew-a", "brew-b")]

    def probe(self, binary, responses, second=None):
        with patch.object(host, "prefixes", return_value=self.prefixes), \
                patch.object(Path, "is_symlink", side_effect=[True, second is not None]), \
                patch.object(Path, "resolve", side_effect=[Path(binary), second]), \
                patch.object(Path, "is_file", return_value=True), \
                patch.object(subprocess, "run", side_effect=responses) as run:
            result, code = host.inspect_installed()
        return result, code, run.call_args_list

    def test_only_known_help_arguments(self):
        binary = str(self.prefixes[0] / "Cellar/qemu/11.1.2/bin/qemu-system-aarch64")
        listing = inventory(RAM, f'name "{GL}", bus PCI', 'name "untrusted", bus PCI')
        responses = [subprocess.CompletedProcess([], 0, text.encode(), b"")
                     for text in (listing, options(GL, SHARED + DX))]
        result, code, calls = self.probe(binary, responses)
        self.assertEqual(code, 0)
        self.assertEqual(result["hardware_3d"], "not_tested")
        self.assertEqual(result["native_renderer"], "not_checked")
        self.assertEqual([c.args[0] for c in calls],
                         [[binary, "-device", "help"], [binary, "-device", GL + ",help"]])
        self.assertNotIn("DYLD_INSERT_LIBRARIES", calls[0].kwargs["env"])
        other = self.prefixes[1] / "Cellar/qemu/11.1.2/bin/qemu-system-aarch64"
        result, code, _ = self.probe(binary, responses + [OSError()], other)
        self.assertEqual((code, result["status"]), (2, "unknown"))
        self.assertEqual(result["builds"][0]["status"], "neptune_advertised")
        for failure in (subprocess.TimeoutExpired([], 5), subprocess.CalledProcessError(1, []),
                        subprocess.CompletedProcess([], 0, b"", b"warning")):
            result, code, _ = self.probe(binary, [responses[0], failure])
            self.assertEqual((code, result["builds"][0]["status"]), (2, "unknown"))

    def test_reject_uninstalled(self):
        _, code, calls = self.probe(host.lab_paths.TARGET / "qemu-system-aarch64", [])
        self.assertEqual((code, calls), (2, []))
        with patch.object(host, "prefixes", return_value=()):
            result, code = host.inspect_installed()
        self.assertEqual((code, result["status"]), (2, "unknown"))


if __name__ == "__main__":
    unittest.main()
