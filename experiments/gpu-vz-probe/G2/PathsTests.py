#!/usr/bin/env python3
"""Exercise launch path isolation without attaching or starting a VM."""
import copy
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
from Paths import checked, clone_record, identity, lab_paths, operation_lock, worktree_root

ROOT = Path(__file__).resolve().parent


class PathTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="paths-tests-", dir=ROOT)
        self.base = Path(self.temporary.name)
        self.root = self.base / "owned/experiments/probe/G2"
        (self.root / ".build").mkdir(parents=True, mode=0o700)
        (self.root / "evidence").mkdir(mode=0o700)
        self.source = self.base / "history/root.ext4"
        self.source.parent.mkdir(mode=0o700)
        self.source.write_bytes(b"source image fixture")
        self.disk = self.root / ".build/root.ext4"
        self.disk.write_bytes(self.source.read_bytes())
        self.record = {"root": str(self.root), "source": str(self.source),
                       "source_identity": identity(self.source), "writable_clone": str(self.disk),
                       "clone_identity": identity(self.disk), "clone_call": {"returncode": 0}}
        closeout = self.base / "history/closeout.json"
        closeout.write_bytes(b"historical fixture")
        self.record.update(source_closeout=str(closeout),
                           source_closeout_sha256=hashlib.sha256(closeout.read_bytes()).hexdigest(),
                           protected_images={str(self.source): identity(self.source)})
        self.receipt = self.root / "evidence/clone.json"
        self.save()

    def tearDown(self):
        self.temporary.cleanup()

    def save(self):
        self.receipt.write_text(json.dumps(self.record))

    @unittest.skipUnless((ROOT / ".build").is_dir() and (ROOT / "evidence").is_dir(),
                         "requires a prepared external GPU worktree")
    def test_real_worktree(self):
        self.assertEqual(worktree_root(str(ROOT)), ROOT)

    def test_wrong_roots(self):
        for path in (".", ROOT.parent, self.root, ROOT.parent / "G1"):
            with self.subTest(path=path), self.assertRaises((ValueError, FileNotFoundError)):
                worktree_root(str(path))

    def test_symlink_hardlink_and_writable_modes(self):
        link = self.base / "alias"
        link.symlink_to(self.disk)
        with self.assertRaises(ValueError): checked(link)
        link.unlink()
        os.link(self.disk, link)
        with self.assertRaises(ValueError): checked(self.disk)
        link.unlink()
        self.disk.chmod(0o666)
        with self.assertRaises(ValueError): checked(self.disk)

    def test_pristine_and_post_boot_identity(self):
        self.assertEqual(clone_record(self.root, pristine=True), self.record)
        self.disk.write_bytes(b"guest mutation data!")
        self.assertEqual(self.disk.stat().st_size, self.record["clone_identity"]["size"])
        clone_record(self.root)
        with self.assertRaises(ValueError): clone_record(self.root, pristine=True)

    def test_receipt_rejects_wrong_root_path_source_and_failed_clone(self):
        original = copy.deepcopy(self.record)
        for key, value in [("root", str(ROOT)), ("writable_clone", str(self.source)),
                           ("source", str(self.disk)), ("clone_call", {"returncode": -1})]:
            self.record = dict(original, **{key: value})
            self.save()
            with self.subTest(key=key), self.assertRaises(ValueError): clone_record(self.root)

    def test_source_change_and_clone_replacement(self):
        self.source.write_bytes(b"changed source")
        with self.assertRaises(ValueError): clone_record(self.root)
        self.record["source_identity"] = identity(self.source)
        self.record["protected_images"][str(self.source)] = identity(self.source)
        self.save()
        self.disk.rename(self.disk.with_suffix(".retained"))
        self.disk.write_bytes(b"source image fixture")
        with self.assertRaises(ValueError): clone_record(self.root)

    def test_operation_lock_excludes_second_owner(self):
        with operation_lock(self.root):
            with self.assertRaises(BlockingIOError):
                with operation_lock(self.root): pass
        with operation_lock(self.root): pass

    def test_metal_clone_namespace_preserves_cpu_paths(self):
        build, evidence = lab_paths(self.root, metal=True)
        build.mkdir(); evidence.mkdir()
        disk = build / "root.ext4"
        disk.write_bytes(b"new metal clone fixture")
        record = dict(self.record, writable_clone=str(disk), clone_identity=identity(disk))
        (evidence / "clone.json").write_text(json.dumps(record))
        self.assertEqual(clone_record(self.root, pristine=True, metal=True), record)
        self.assertEqual(clone_record(self.root, pristine=True), self.record)
        self.assertNotEqual(identity(self.disk)["inode"], identity(disk)["inode"])

    def test_named_metal_clone_namespace_is_exact_and_isolated(self):
        namespace = "metal-vz-regression"
        build, evidence = lab_paths(self.root, metal=True, namespace=namespace)
        self.assertEqual(build, self.root / ".build" / namespace)
        self.assertEqual(evidence, self.root / "evidence" / namespace)
        build.mkdir(); evidence.mkdir()
        disk = build / "root.ext4"
        disk.write_bytes(b"fresh named clone fixture")
        record = dict(self.record, writable_clone=str(disk), clone_identity=identity(disk))
        (evidence / "clone.json").write_text(json.dumps(record))
        self.assertEqual(clone_record(self.root, pristine=True, metal=True, namespace=namespace), record)
        self.assertEqual(clone_record(self.root, pristine=True), self.record)
        with self.assertRaises(FileNotFoundError): clone_record(self.root, metal=True)
        self.disk.write_bytes(b"unchanged path, changed fixture")
        self.assertEqual(clone_record(self.root, pristine=True, metal=True, namespace=namespace), record)

    def test_named_namespace_rejects_traversal_and_cpu_mode(self):
        for name in ["", "metal-vz", "../metal-vz-new", "/metal-vz-new", "metal-vz-a/b",
                     "metal-vz-a\n", "metal-vz-Upper", "metal-vz-" + "a" * 41]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                lab_paths(self.root, metal=True, namespace=name)
        with self.assertRaises(ValueError): lab_paths(self.root, namespace="metal-vz-new")


if __name__ == "__main__":
    os.umask(0o077)
    unittest.main()
