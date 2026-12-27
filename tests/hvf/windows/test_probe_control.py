"""Fake lab only: python3 -B tests/hvf/windows/test_probe_control.py -v"""

from contextlib import redirect_stderr, redirect_stdout
import fcntl
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import probe_control as probe


class ProbeTests(unittest.TestCase):
    def setUp(self):
        self.assertTrue(probe.VOLUME.is_mount())
        self.assertEqual(probe.TARGET.resolve(strict=True), probe.TARGET)
        self.assertEqual(probe.TARGET.stat().st_dev, probe.VOLUME.stat().st_dev)
        temp = tempfile.TemporaryDirectory(dir=probe.TARGET, prefix="test-probe-")
        self.addCleanup(temp.cleanup)
        target = Path(temp.name)
        self.lab = target / "winpe-test0001"
        self.lab.mkdir(mode=0o700)
        self.ctl = self.lab / "input.ctl"
        self.ctl.touch(mode=0o600)
        self.marker = self.lab / "probe.json"
        self.marker.touch(mode=0o600)
        self.run = dict(kind="winpe-readonly-v1", supervisor_pid=101, input_ino=self.ctl.stat().st_ino)
        self.marker.write_text(json.dumps(self.run))
        self.child_path = self.lab / "Contents/Resources/bridge-hvf"
        for obj, name, value in ((probe, "TARGET", target), (probe.ctypes, "CDLL", lambda _: self)):
            fake = patch.object(obj, name, value)
            fake.start()
            self.addCleanup(fake.stop)

    def proc_listchildpids(self, parent, children, size):
        if parent != 101:
            return 0
        children[0] = 202
        return 1

    def proc_pidpath(self, pid, buffer, size):
        self.assertEqual(pid, 202)
        buffer.value = os.fsencode(self.child_path)
        return len(buffer.value)

    def refused(self, action="prompt", visible=False, lab=None):
        before = self.ctl.read_bytes()
        with self.assertRaises((ValueError, OSError)):
            probe.request(lab or self.lab, action, visible)
        self.assertEqual(self.ctl.read_bytes(), before)

    def test_manual_cli_and_queue_receipts(self):
        expected = b""
        for action, line in (("prompt", b"KEY shift+f10\n"), ("ver", b"KEY text:ver,enter\n"),
                             ("shutdown", b"KEY text:wpeutil shutdown,enter\n"),
                             ("powerbutton", b"POWERBUTTON\n")):
            args = [str(self.lab), action]
            if action in ("ver", "shutdown"):
                args.append("--prompt-visible")
            with redirect_stdout(io.StringIO()) as output:
                probe.main(args)
            queued = json.loads(output.getvalue())
            self.assertEqual((queued["pid"], queued["queued"], queued["offset"], queued["bytes"]),
                             (202, action, len(expected), len(line)))
            expected += line
            self.assertEqual(self.ctl.read_bytes(), expected)
            self.refused(action, "--prompt-visible" in args)

    def test_qa_needs_its_own_media_and_volume_check(self):
        probe.request(self.lab, "prompt")
        self.refused("volume-d", True)
        self.run["tools_disk"] = "b" * 64
        self.marker.write_text(json.dumps(self.run))
        self.refused("tools-d", True)
        self.refused("volume-d")
        probe.request(self.lab, "volume-d", True)
        self.refused("volume-d", True)
        self.assertEqual(self.ctl.read_bytes(), probe.PROMPT + b"KEY text:vol d:,enter\n")
        self.refused("tools-c", True)
        self.refused("tools-d")
        probe.request(self.lab, "tools-d", True)
        self.assertTrue(self.ctl.read_bytes().endswith(b"KEY text:d:\\qa.cmd,enter\n"))
        self.refused("tools-c", True)
        probe.request(self.lab, "shutdown", True)
        self.refused("tools-d", True)

    def test_volume_change_invalidates_previous_letter(self):
        self.run["tools_disk"] = "1" * 64
        self.marker.write_text(json.dumps(self.run))
        probe.request(self.lab, "prompt")
        probe.request(self.lab, "volume-d", True)
        probe.request(self.lab, "volume-c", True)
        self.refused("tools-d", True)
        probe.request(self.lab, "tools-c", True)
        probe.request(self.lab, "shutdown", True)

    def test_no_free_text_or_blind_enter(self):
        for args in (["KEY enter"], ["prompt\nRESET"], ["diskpart", "/s"], ["shutdown"],
                     ["ver", "--prompt"], ["ver", "--prompt-visible"], ["prompt", "ver"]):
            with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as error:
                probe.main([str(self.lab), *args])
            self.assertEqual(error.exception.code, 2)
        self.assertEqual(self.ctl.read_bytes(), b"")
        probe.request(self.lab, "prompt")
        self.refused("ver")
        self.refused("shutdown")
        probe.request(self.lab, "shutdown", True)
        self.refused("ver", True)

    def test_unknown_history_and_reader_lock(self):
        for data in (b"KEY ", b"KEY enter\n", b"x" * 512):
            self.ctl.write_bytes(data)
            self.refused("powerbutton")
        self.ctl.write_bytes(b"")
        with self.ctl.open("rb") as reader:
            fcntl.flock(reader, fcntl.LOCK_EX)
            self.refused("powerbutton")
        probe.request(self.lab, "powerbutton")
        self.assertEqual(self.ctl.read_bytes(), b"POWERBUTTON\n")

    def test_requires_active_exact_child_and_bound_marker(self):
        for change in ({"kind": "other"}, {"input_ino": 0}, {"supervisor_pid": True},
                       {"supervisor_pid": 999}, {"supervisor_pid": 2**32 + 101}):
            self.marker.write_text(json.dumps(self.run | change))
            self.refused()
        self.marker.write_text(json.dumps(self.run))
        with patch.object(self, "child_path", self.lab / "bridge-hvf"):
            self.refused()
        (self.lab / "receipt.json").touch()
        self.refused()

    def test_supervisor_timeout_during_process_check(self):
        def timeout(parent, lab):
            with self.ctl.open("ab") as ctl:
                ctl.write(b"POWERBUTTON\n")
            return 202

        with patch.object(probe, "active_vm", timeout), self.assertRaisesRegex(ValueError, "changed"):
            probe.request(self.lab, "prompt")
        self.assertEqual(self.ctl.read_bytes(), b"POWERBUTTON\n")

    def test_paths_and_file_identity(self):
        alias = self.lab.with_name("winpe-test0002")
        alias.symlink_to(self.lab)
        self.refused(lab=alias)
        self.refused(lab=self.lab / ".." / self.lab.name)
        self.lab.chmod(0o755)
        self.refused()
        self.lab.chmod(0o700)
        for path in (self.ctl, self.marker):
            original = path.with_suffix(".original")
            path.rename(original)
            with self.assertRaises(FileNotFoundError):
                probe.request(self.lab, "prompt")
            path.symlink_to(original)
            self.refused()
            path.unlink()
            os.link(original, path)
            self.refused()
            original.unlink()
            path.chmod(0o644)
            self.refused()
            path.chmod(0o600)


if __name__ == "__main__":
    unittest.main()
