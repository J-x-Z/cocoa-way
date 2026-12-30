"""Tiny external fixtures only. No HVF, host UI, guest input or real installation media."""
import base64
from contextlib import nullcontext, redirect_stdout
import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import winarm_lab as w
from winarm_lab import supervise
from toolmedia import coast, record


class PersistentLab(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        w.external_volume()  # No fallback to the system temporary directory.

    def setUp(self):
        self.addCleanup(os.umask, os.umask(0o077))
        scratch = tempfile.TemporaryDirectory(dir=w.TARGET, prefix="fixture-persistent-")
        self.addCleanup(scratch.cleanup)
        root = Path(scratch.name)
        self.lab = root / "winarm-test"
        self.bundle = root / "Contents"
        self.media = root / "ms-win11-setup.raw"
        files = {w.HELPER: self.bundle / w.HELPER, w.TPMS: self.bundle / w.TPMS,
                 "template": root / "blank", "code.fd": root / "code", "installer": self.media,
                 "policy": root / "policy.json"}
        for key, path in files.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(key.encode())
        files["template"].write_bytes(b"\xff" * 4096)
        variables = [dict(name=name, attributes=39, vendorGuid="00000000-0000-0000-0000-000000000001",
                          sha256=hashlib.sha256(name.encode()).hexdigest(),
                          payloadBase64=base64.b64encode(name.encode()).decode())
                     for name in ("dbx", "db", "KEK", "PK")]
        files["policy"].write_text(json.dumps(dict(firmware=dict(sha256=w.digest(files["code.fd"])),
                                                   variables=variables)))
        settings = patch.multiple(w, TARGET=root, DISK_BYTES=128 << 10, VARS_BYTES=4096,
                                  MEDIA_BYTES=len(b"installer"), CODE=files["code.fd"],
                                  POLICY=files["policy"], template=lambda: files["template"],
                                  PINS={key: w.digest(path) for key, path in files.items()})
        settings.start()
        self.addCleanup(settings.stop)
        for stub in (patch.object(w, "external_volume", return_value={"mount": str(root)}),
                     patch.object(w, "check_runtime"),
                     patch.object(w.subprocess, "Popen", side_effect=AssertionError("no process starts")),
                     patch.object(w, "supervise", side_effect=self.fake_run)):
            stub.start()
            self.addCleanup(stub.stop)
        self.events = []
        self.stop_reason = "host stop requested (SIGTERM)"
        self.returncode = 0

    def fake_run(self, helper, run, env, seconds, lock, view=None):
        self.assertEqual(helper, self.lab / "Contents" / w.HELPER)
        with self.assertRaises(BlockingIOError):
            w.status(self.lab)
        self.assertEqual(env["BRIDGEVM_TPM_STATE_DIR"], str(self.lab / "tpm"))
        self.assertEqual(env["BRIDGEVM_AARCH64_UEFI_VARS_WRITABLE"], "1")
        self.assertEqual(env["BRIDGEVM_EXIT_ON_RESET"], "1")
        if seconds is None:
            self.assertEqual(env["BRIDGEVM_INPUT_CONTROL"], str(run / "input.ctl"))
        else:
            self.assertNotIn("BRIDGEVM_INPUT_CONTROL", env)
        self.assertTrue(all(k not in env for k in ("BRIDGEVM_VIRTIO_NET", "BRIDGEVM_DATA_DISKS",
                                                    "DYLD_INSERT_LIBRARIES")))
        disk = self.lab / "system.raw"
        variables = self.lab / "vars.fd"
        self.assertEqual(env["BRIDGEVM_AARCH64_UEFI_VARS"], str(variables))
        if env["BRIDGEVM_NVME_DISK"] == str(self.media):
            self.assertEqual(env["BRIDGEVM_NVME_DISK"], str(self.media))
            self.assertEqual(env["BRIDGEVM_NVME_DISK_WRITABLE"], "0")
            self.assertEqual(env["BRIDGEVM_NVME_DISK2"], str(disk))
            self.assertEqual(env["BRIDGEVM_NVME_DISK2_WRITABLE"], "1")
            subject = "NVMe target namespace (NSID 2)"
            attached = [f"NVMe raw disk attached: {self.media} (9 bytes, write_back=false)",
                        f"{subject} attached: {disk} (write_back=true)"]
            with disk.open("r+b") as output:
                if getattr(self, "stamp_only", False):
                    output.seek(440)
                    output.write(b"mark")
                else:
                    output.write(b"data")
            staged = self.lab / "new-vars"
            staged.write_bytes(variables.read_bytes()[:-1] + b"x")
            staged.replace(variables)
            (self.lab / "tpm/tpm2-00.permall").write_bytes(b"tpm")
        else:
            self.assertEqual(env["BRIDGEVM_NVME_DISK"], str(disk))
            self.assertEqual(env["BRIDGEVM_NVME_DISK_WRITABLE"], "1")
            self.assertNotIn(str(self.media), env.values())
            self.assertTrue(disk.read_bytes().startswith(b"data"))
            self.assertEqual(variables.read_bytes()[-1:], b"x")
            subject = "NVMe disk"
            attached = [f"NVMe raw disk attached: {disk} ({w.DISK_BYTES} bytes, write_back=true)"]
            if env.get("BRIDGEVM_NVME_DISK2_WRITABLE") == "1":
                self.assertEqual(env["BRIDGEVM_NVME_DISK2"], str(run / coast.IMAGE))
                attached.append(f"NVMe target namespace (NSID 2) attached: {run / coast.IMAGE} (write_back=true)")
            elif getattr(self, "tools", None):
                self.assertEqual(env["BRIDGEVM_NVME_DISK2"], str(self.tools))
                self.assertEqual(env["BRIDGEVM_NVME_DISK2_WRITABLE"], "0")
                value = "true" if getattr(self, "bad_writeback", False) else "false"
                attached.append(f"NVMe target namespace (NSID 2) attached: {self.tools} (write_back={value})")
            else:
                self.assertNotIn("BRIDGEVM_NVME_DISK2", env)
        self.events.append(run.name)
        report = attached + [
            "TPM2 TIS backend: libtpms, power-cycled before boot",
            "=== EDK2 boot probe (with Apple hv_gic) ===", f"stop: {self.stop_reason}",
            f"host media: UEFI vars written back: {variables} (4096 bytes)",
            f"host media: {subject} written back: {disk} ({w.DISK_BYTES} bytes)",
            "TPM2 TIS command summary: commands=3 success=2 errors=1 backend_failures=0 startup=1"]
        if (run / coast.IMAGE).exists():
            report.insert(-1, f"host media: NVMe target namespace (NSID 2) written back: {run / coast.IMAGE} (16777216 bytes)")
        (run / "engine.log").write_text("\n".join(report))
        (run / "serial.log").write_bytes(self.serial)
        (run / "display.fb").write_bytes(struct.pack("<6IQ36x", 0x42564642, 1, 1, 1, 4, 0x34325258, 2))
        return self.returncode

    serial = b"UEFI firmware\nBdsDxe: starting Boot0002 NVMe(0x1)"

    def boot(self, phase="installer"):
        with redirect_stdout(io.StringIO()):
            return w.boot(self.lab, phase, self.media if phase == "installer" else None, 30)

    def test_create_rolls_back_partial_writes_and_interruption(self):
        for target, exc in ((w.shutil, OSError), (json, KeyboardInterrupt)):
            operation = "copyfileobj" if target is w.shutil else "dump"
            with patch.object(target, operation, side_effect=exc), self.assertRaises(exc):
                w.create(self.lab, self.bundle)
            self.assertFalse(self.lab.exists())
            self.assertEqual(w.template().read_bytes(), b"\xff" * 4096)
            self.assertEqual(w.CODE.read_bytes(), b"code.fd")
        self.assertEqual(w.create(self.lab, self.bundle)["kind"], w.KIND)

    def test_create_preserves_ambiguous_tree(self):
        for mode in ("extra", "swapped", "busy"):
            lab = w.TARGET / ("winarm-" + mode)
            disk = lab / "system.raw"
            def interrupt(_):
                if mode == "extra":
                    (lab / "runs/user").write_bytes(b"keep")
                elif mode == "swapped":
                    disk.rename(w.TARGET / "moved")
                    disk.write_bytes(b"keep")
                else:
                    held = disk.open("rb")
                    self.addCleanup(held.close)
                    fcntl.flock(held, fcntl.LOCK_SH | fcntl.LOCK_NB)
                raise OSError("fixture")
            with patch.object(w, "snapshot", side_effect=interrupt), self.assertRaisesRegex(OSError, "fixture"):
                w.create(lab, self.bundle)
            self.assertTrue(disk.exists() and (lab / "code.fd").exists())
        self.assertEqual((w.TARGET / "winarm-extra/runs/user").read_bytes(), b"keep")
        self.assertEqual((w.TARGET / "winarm-swapped/system.raw").read_bytes(), b"keep")

    def test_local_mode_pairing(self):
        w.create(self.lab, self.bundle)
        with self.assertRaises(ValueError):
            w.boot(self.lab, "installer", self.media, None)
        run = self.lab / "runs/000001"
        env = w.environment(self.lab, run, "installer", self.media, None)
        self.assertEqual(env["BRIDGEVM_INPUT_CONTROL"], str(run / "input.ctl"))
        self.assertNotIn("BRIDGEVM_BOOT_PROBE_WATCHDOG_MS", env)
        self.assertEqual(env["BRIDGEVM_BOOT_PROBE_WATCHDOG_DISABLED"], "1")
        self.assertEqual(env["BRIDGEVM_NVME_DISK_WRITABLE"], "0")
        env = w.environment(self.lab, run, "system", None, 33)
        self.assertNotIn("BRIDGEVM_INPUT_CONTROL", env)
        self.assertNotIn("BRIDGEVM_BOOT_PROBE_WATCHDOG_DISABLED", env)
        self.assertEqual(env["BRIDGEVM_BOOT_PROBE_WATCHDOG_MS"], "63000")

    def test_logs_keep_lifecycle_without_input(self):
        source = io.BytesIO(b"start\nBVINPUT open\nlive input accepted: command=key\n"
                            b"live input rejected: " + b"x" * 50000 +
                            b"secret\nstop: guest reset\nlive input accepted: unterminated")
        out = io.BytesIO()
        w.copy_engine_log(source, out)
        self.assertEqual(out.getvalue(), b"start\nstop: guest reset\n")
        with patch.object(w, "LOG_LIMIT", 2), self.assertRaisesRegex(ValueError, "exceeded"):
            w.copy_engine_log(io.BytesIO(b"log\n"), io.BytesIO())

    def test_input_readiness_is_exact_and_never_archived(self):
        event, log = w.Event(), io.BytesIO()
        w.copy_engine_log(io.BytesIO(b"live input BVINPUT open\nBVINPUT open bad\nok\n"), log, event)
        self.assertFalse(event.is_set())
        w.copy_engine_log(io.BytesIO(b"BVINPUT open\r\nBVINPUT KEY test\n"), log, event)
        self.assertTrue(event.is_set())
        self.assertEqual(log.getvalue(), b"ok\n")

    def test_qa_only_options(self):
        for options in (dict(fd_input=True), dict(metal=1), dict(metal=3, qa=True),
                        dict(input_bundle=self.bundle), dict(qa=True, input_bundle=self.bundle)):
            with self.subTest(options), self.assertRaises(ValueError):
                w.boot(self.lab, "system", None, 30, **options)

    def test_direct_input_does_not_open_control_file(self):
        env = {"BRIDGEVM_INPUT_CONTROL": "never-open"}
        with patch.object(w, "_run_engine") as runner:
            supervise("fixture", self.lab, env, None, 9, direct=lambda *tx: None, notify=True)
        args = runner.call_args.args
        self.assertNotIn("BRIDGEVM_INPUT_CONTROL", args[2])
        self.assertIn("CW_INPUT_FD", args[2])
        self.assertEqual(env, {"BRIDGEVM_INPUT_CONTROL": "never-open"})
        self.assertEqual(args[4], (9, int(args[2]["CW_INPUT_FD"]), int(args[2]["CW_FRAME_NOTIFY_FD"])))
        self.assertNotEqual(args[4][1], args[4][2])
        for fd in args[4][1:]:
            with self.assertRaises(OSError):
                os.fstat(fd)

    def test_tools_system_only(self):
        w.create(self.lab, self.bundle)
        with self.assertRaisesRegex(ValueError, "system boot only"):
            w.boot(self.lab, "installer", self.media, 30, coast=True)
        self.boot()
        self.tools = w.TARGET / "winarm-coast-tools-qa/coast.raw"
        self.tools.parent.mkdir(mode=0o700)
        with self.tools.open("xb") as output:
            output.truncate(16 << 20)
        self.tools.chmod(0o400)
        pins = patch.dict(w.COAST_PINS, coast16="0" * 64)
        pins.start()
        self.addCleanup(pins.stop)
        with self.assertRaisesRegex(ValueError, "unrecognized coast16"):
            w.boot(self.lab, "system", None, 30, coast=True)
        self.assertEqual(w.status(self.lab)["runs"], 1)
        w.COAST_PINS["coast16"] = w.digest(self.tools)
        with redirect_stdout(io.StringIO()):
            receipt = w.boot(self.lab, "system", None, 30, coast=True)
            self.assertTrue(receipt["coast_unchanged"] and receipt["disks_match"])
            self.assertEqual(receipt["coast"]["sha256"], w.COAST_PINS["coast16"])
            self.bad_writeback = True
            with self.assertRaisesRegex(ValueError, "unverified stop"):
                w.boot(self.lab, "system", None, 30, coast=True)
        self.assertEqual(w.status(self.lab)["allowed_boot"], [])

    def test_local_input_deleted_on_failure(self):
        run = w.TARGET / "test-input"
        run.mkdir()
        path = run / "input.ctl"
        with self.assertRaises(AssertionError):
            with w.local_input(run, run / "WindowsConsole"):
                self.fail("no view expected")
        self.assertFalse(path.exists())
        path.write_bytes(b"not my file")
        with self.assertRaises(FileExistsError):
            with w.local_input(run, run / "WindowsConsole"):
                self.fail("must not reuse")
        self.assertEqual(path.read_bytes(), b"not my file")

    def test_manager_must_start_from_this_esp(self):
        path = r"HD(1,GPT,11111111-2222-3333-4444-555555555555,0x800,0x82000)/\EFI\Microsoft\Boot\bootmgfw.efi"
        esp = dict(complete=True, boot_path=path)
        uart = ('BdsDxe: starting Boot0004 "Windows Boot Manager" from ' + path + '\r\n').encode()
        self.assertTrue(w.manager_started(uart, esp))
        self.assertFalse(w.manager_started(uart, dict(esp, complete=False)))
        for before, after in ((b"starting", b"loading"), (b"11111111-", b"11111112-"),
                              (b"0x82000", b"0x82001"), (b"efi\r", b"efi.old\r")):
            self.assertFalse(w.manager_started(uart.replace(before, after), esp))

    def test_record_staging_failure_never_removes_foreign_content(self):
        run = self.lab / "runs/000001"
        run.parent.mkdir(parents=True)
        def prepare(work, source, *, opener, **kwargs):
            copied = w.copy_new(source, work / coast.IMAGE, opener=opener)
            return {"owner": {"device": copied.st_dev, "inode": copied.st_ino}, "bytes": copied.st_size}

        with patch.object(record, "prepare", side_effect=prepare), patch.object(os, "link", side_effect=OSError("full")):
            with self.assertRaisesRegex(OSError, "full"):
                record.attach(run, self.media)
        self.assertFalse(run.exists())
        self.assertFalse(list(w.TARGET.glob("coast-record-*")))

        def mixed(work, source, **kwargs):
            info = prepare(work, source, **kwargs)
            (work / "foreign").write_bytes(b"keep")
            return info

        with patch.object(record, "prepare", side_effect=mixed), self.assertRaisesRegex(ValueError, "unexpected"):
            record.attach(run, self.media)
        self.assertFalse(run.exists())
        self.assertEqual(next(w.TARGET.glob("coast-record-*/foreign")).read_bytes(), b"keep")
        self.assertEqual(self.media.read_bytes(), b"installer")

    def recorded_run(self):
        # Exercise the real attach/boot receipt and results path with sparse
        # files and in-memory mcopy responses. No external executable is used.
        self.source = w.TARGET / "winarm-coast-tools-qa/coast.raw"
        self.source.parent.mkdir()
        with self.source.open("xb") as out:
            out.truncate(16 << 20)
        self.source.chmod(0o400)
        tool = w.TARGET / "mtools"
        tool.write_bytes(b"fixture")
        console = w.TARGET / "fake/WindowsConsole"
        console.parent.mkdir()
        console.touch()
        payload = b"fixture-pe"
        self.files = {"BIN/ARM64.EXE": payload, "BIN/X64.EXE": payload}
        lines = ["arch=ARM64"] + [tag + "=0" for tag, *_ in record.CASES] + ["done"]
        self.files["QA.LOG"] = "\n".join(lines).encode()

        def mcopy(work, op, *args, data=None):
            self.assertEqual(op, "mcopy")
            if data is not None:
                self.files["QA.CMD"] = data
            else:
                return self.files.get(args[0][3:], b"fixture")

        for stub in (patch.dict(w.COAST_PINS, coast16=w.digest(self.source)),
                     patch.object(w, "OPTIMIZED_HELPER", w.PINS[w.HELPER]),
                     patch.object(w, "boot_files", return_value={"complete": True}),
                     patch.object(w, "local_input", return_value=nullcontext()),
                     patch.object(record, "MTOOLS_SHA", w.digest(tool)),
                     patch.multiple(coast, MTOOLS=tool, mtools=mcopy,
                                    PES={k: (k, 0, coast.sha(payload)) for k in ("ARM", "X64")})):
            stub.start()
            self.addCleanup(stub.stop)
        w.create(self.lab, self.bundle)
        self.stop_reason = "PSCI 0x84000008 (system off)"
        deploy = SimpleNamespace(verified=lambda: (self.media, w.installer_identity(self.media)))
        with redirect_stdout(io.StringIO()), patch.dict("sys.modules", deploy_media=deploy):
            w.boot(self.lab, "installer", None, 2700, deploy=True)
            with patch.object(w.shutil, "copyfileobj", lambda src, out, size: out.truncate(16 << 20)):
                w.boot(self.lab, "system", None, None, console=console, qa=True, record=True)
        return self.lab / "runs/000002/coast.raw"

    def test_record_export_reclaims_only_owned_copy_and_rechecks_cached_logs(self):
        disk = self.recorded_run()
        receipt = disk.parent / "receipt.json"
        original = receipt.read_bytes()
        board = w.snapshot(self.lab)
        source = w.coast_identity(self.source)
        with w.locked(self.lab), self.assertRaises(BlockingIOError):
            record.results(self.lab, 2)
        with disk.open("rb") as held, self.assertRaises(BlockingIOError):
            fcntl.flock(held, fcntl.LOCK_SH | fcntl.LOCK_NB)
            record.results(self.lab, 2)
        self.assertTrue(disk.exists())
        result = record.results(self.lab, 2)
        self.assertTrue(result["reclaimed"])
        self.assertFalse(disk.exists())
        self.assertEqual(w.snapshot(self.lab), board)
        self.assertEqual(w.coast_identity(self.source), source)
        self.assertEqual(receipt.read_bytes(), original)
        self.assertEqual(record.results(self.lab, 2), result)
        (Path(result["directory"]) / "QA.LOG").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "log changed"):
            record.results(self.lab, 2)

    def test_record_export_rejects_identical_replacement(self):
        disk = self.recorded_run()
        disk.rename(w.TARGET / "moved")
        with disk.open("xb") as out:
            out.truncate(16 << 20)
        with self.assertRaisesRegex(ValueError, "copy changed"):
            record.results(self.lab, 2)
        self.assertTrue(disk.exists())

    def test_record_export_rechecks_after_publication(self):
        disk = self.recorded_run()
        write = w.write_json
        def swap(path, data):
            write(path, data)
            if path.name == "coast-export.json":
                disk.rename(w.TARGET / "moved")
                disk.write_bytes(b"keep")
        with patch.object(w, "write_json", side_effect=swap), self.assertRaisesRegex(ValueError, "copy changed"):
            record.results(self.lab, 2)
        self.assertEqual(disk.read_bytes(), b"keep")

    def test_legacy_record_stays_extractable_but_is_never_deleted(self):
        disk = self.recorded_run()
        receipt = disk.parent / "receipt.json"
        saved = w.read_json(receipt)
        for key in ("owner", "after_stamp"):
            del saved["recording"][key]
        receipt.write_text(json.dumps(saved))
        result = record.results(self.lab, 2)
        self.assertFalse(result["reclaimed"])
        self.assertTrue(disk.exists() and (Path(result["directory"]) / "results.json").is_file())

    def test_record_export_keeps_empty_stdout(self):
        disk = self.recorded_run()
        self.files["AHW.LOG"] = b""
        self.assertFalse(record.results(self.lab, 2)["reclaimed"])
        self.assertTrue(disk.exists())

    def test_record_export_requires_complete_success_and_no_foreign_files(self):
        disk = self.recorded_run()
        original = self.files["QA.LOG"]
        self.files["QA.LOG"] = b"incomplete"
        with self.assertRaisesRegex(ValueError, "incomplete batch"):
            record.results(self.lab, 2)
        self.files["QA.LOG"] = original.replace(b"AHW=0", b"AHW=7")
        self.assertFalse(record.results(self.lab, 2)["reclaimed"])
        self.files["QA.LOG"] = original
        self.assertFalse(record.results(self.lab, 2)["reclaimed"])
        self.assertTrue(disk.exists())

    def test_record_export_write_failure_keeps_copy(self):
        disk = self.recorded_run()
        with patch.object(w, "write_json", side_effect=OSError("full")), self.assertRaises(OSError):
            record.results(self.lab, 2)
        self.assertTrue(disk.exists())

    def test_recording_is_never_the_source_or_headless(self):
        disk = w.TARGET / "winarm-coast-tools-qa/coast.raw"
        run = self.lab / "runs/000001"
        with self.assertRaisesRegex(ValueError, "record requires"):
            w.boot(self.lab, "system", None, 30, record=True)
        for path, seconds in ((disk, None), (run / "coast.raw", 30), (None, None)):
            with self.assertRaisesRegex(ValueError, "disposable writable"):
                w.environment(self.lab, run, "system", None, seconds, path, record=True)
        selected = w.environment(self.lab, run, "system", None, None, run / "coast.raw", record=True)
        self.assertEqual(selected["BRIDGEVM_NVME_DISK2_WRITABLE"], "1")
        self.assertEqual(selected["BRIDGEVM_NVME_DISK2"], str(run / "coast.raw"))

    def test_recording_must_write_back_both_disks(self):
        w.create(self.lab, self.bundle)
        self.boot()
        self.boot("system")
        run = self.lab / "runs/000002"
        image = run / "coast.raw"
        image.touch(mode=0o600)
        log = run / "engine.log"
        lines = log.read_text().splitlines()
        lines.insert(1, f"NVMe target namespace (NSID 2) attached: {image} (write_back=true)")
        log.write_text("\n".join(lines))
        def evidence():
            return w.evidence(self.lab, run, "system", 0, image, record={"bytes": 0})
        self.assertFalse(evidence()["host_writeback"])
        lines.insert(-1, f"host media: NVMe target namespace (NSID 2) written back: {image} (0 bytes)")
        log.write_text("\n".join(lines))
        for field in ("host_writeback", "disks_match", "tpm_commands"):
            self.assertTrue(evidence()[field], field)

    def test_preview_rejects_changed_scanout(self):
        w.create(self.lab, self.bundle)
        with self.assertRaises(ValueError):
            w.preview(self.lab)
        self.boot()
        with (self.lab / "runs/000001/display.fb").open("ab") as out:
            out.write(b"!")
        with self.assertRaisesRegex(ValueError, "unexpected display"):
            w.preview(self.lab)

    def test_lifecycle(self):
        manifest = w.create(self.lab, self.bundle)
        self.assertLess(manifest["initial"]["allocated"], w.DISK_BYTES)
        self.assertEqual(w.status(self.lab)["next_boot"], "installer")
        with self.assertRaises(ValueError):
            self.boot("system")
        with self.assertRaises(ValueError):
            w.create(self.lab, self.bundle)
        with patch.dict(os.environ, {"BRIDGEVM_INPUT_CONTROL": "bad", "BRIDGEVM_VIRTIO_NET": "1"}):
            first = self.boot()
        self.assertEqual(first["stop"], "host-stop")
        self.assertIsNone(first["setup_visible"])
        self.assertTrue(first["installer_stat_unchanged"])
        self.assertEqual(self.media.read_bytes(), b"installer")
        with self.assertRaises(ValueError):
            self.boot()
        self.media.unlink()  # Only the tiny fixture; phase two must not even stat it.
        self.stop_reason = "PSCI 0x84000009 exiting for process recreation (exit 42)"
        self.returncode = 42
        second = self.boot("system")
        self.assertEqual(second["before"], first["after"])
        self.assertEqual(second["stop"], "guest-reset")
        self.assertEqual(self.events, ["000001", "000002"])
        self.assertTrue(w.status(self.lab)["matches_previous"])

    def test_resume_before_partitioning(self):
        w.create(self.lab, self.bundle)
        self.stamp_only = True
        self.boot()
        self.assertEqual(w.status(self.lab)["allowed_boot"], ["installer", "system"])
        self.assertIsNone(w.status(self.lab)["windows_booted"])
        self.stamp_only = False
        self.boot()
        self.assertEqual(w.status(self.lab)["allowed_boot"], ["system"])
        with self.assertRaises(ValueError):
            self.boot()

    def test_backup_partition_table_blocks_automatic_retry(self):
        w.create(self.lab, self.bundle)
        disk = self.lab / "system.raw"
        with disk.open("r+b") as handle:
            handle.seek(-512, os.SEEK_END)
            handle.write(b"EFI PART")
        self.assertFalse(w.no_partition_metadata(disk))

    def test_wrong_media_and_paths(self):
        for path in (self.lab.parent / "winpe-foo", self.lab / "winarm-foo", Path("winarm-foo")):
            with self.assertRaises(ValueError):
                w.create(path, self.bundle)
        w.create(self.lab, self.bundle)
        self.media.write_bytes(b"corrupted")
        with self.assertRaises(ValueError):
            self.boot()
        self.assertEqual(self.events, [])
        self.assertEqual(w.status(self.lab)["runs"], 0)

    def test_unsafe_links_and_changed_state(self):
        w.create(self.lab, self.bundle)
        self.boot()
        link = self.lab / "tpm/tpm2-00.savestate"
        link.symlink_to(self.media)
        with self.assertRaises(ValueError):
            self.boot("system")
        link.unlink()
        os.link(self.lab / "system.raw", link)
        with self.assertRaises(ValueError):
            self.boot("system")
        link.unlink()
        (self.lab / "tpm/tpm2-00.permall").write_bytes(b"replaced")
        self.assertIsNone(w.status(self.lab)["next_boot"])
        with self.assertRaises(ValueError):
            self.boot("system")
        self.assertEqual(self.events, ["000001"])

    def test_stale_or_unframed_stop(self):
        w.create(self.lab, self.bundle)
        self.stop_reason = "watchdog\n| stop: PSCI 0x84000008 (system off)"
        with self.assertRaises(ValueError):
            self.boot()
        self.assertIsNone(w.status(self.lab)["next_boot"])
        (self.lab / "runs/000001/receipt.json").unlink()
        with self.assertRaises(ValueError):
            self.boot("system")
        self.assertEqual(self.events, ["000001"])

    def test_empty_system_disk_is_not_a_boot_receipt(self):
        w.create(self.lab, self.bundle)
        self.boot()
        self.serial = b"UEFI firmware\nBdsDxe: loading Boot0001 NVMe(0x1)\nBdsDxe: starting Boot0002 Shell"
        with self.assertRaisesRegex(ValueError, "UEFI only"):
            self.boot("system")
        state = w.status(self.lab)
        self.assertTrue(state["last_persisted"])
        self.assertEqual(state["next_boot"], "system")

    def test_deploy_rejects_existing_or_stock_disks(self):
        w.create(self.lab, self.bundle)
        with self.assertRaisesRegex(ValueError, "new empty board"):
            w.boot(self.lab, "installer", None, 2700, deploy=True)
        with self.assertRaisesRegex(ValueError, "offline deployment"):
            w.boot(self.lab, "installer", self.media, 2700, deploy=True)
        self.assertEqual(w.status(self.lab)["runs"], 0)

    def test_external_guard(self):
        with patch.object(w, "external_volume", side_effect=ValueError("wrong mount")):
            with self.assertRaisesRegex(ValueError, "wrong mount"):
                w.create(self.lab, self.bundle)
            with self.assertRaisesRegex(ValueError, "wrong mount"):
                self.boot()
        self.assertFalse(self.lab.exists())

    def test_policy_only_on_fresh_vars(self):
        records = w.policy_records(w.POLICY.read_bytes())
        self.assertEqual(struct.unpack_from("<HBBI", records), (0x55aa, 0x3f, 0, 39))
        self.assertEqual(records[60:68], "dbx\0".encode("utf-16le"))
        w.create(self.lab, self.bundle)
        with self.assertRaises(ValueError):
            w.seed_vars(self.lab / "vars.fd", records)
        with self.assertRaises(ValueError):
            w.policy_records(w.POLICY.read_bytes() + b" ")


if __name__ == "__main__":
    unittest.main()
