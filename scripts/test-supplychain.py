#!/usr/bin/env python3
"""Offline regression tests for supply-chain failure paths; no builds/downloads."""

import copy
from datetime import date
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


checks = load("check-supplychain")
bundle = load("supplychain-bundle")
surface = load("build-surface-kit")
POLICY = tomllib.loads((ROOT / "supplychain/policy.toml").read_text())
TODAY = date(2026, 10, 15)


def audit_report():
    findings = []
    for exception in POLICY["exceptions"]:
        functions = {f"cgmath::Matrix{size}::swap_columns": ["=0.18.0"] for size in (2, 3, 4)}
        findings.append({
            "advisory": {"id": exception["id"], "informational": exception["kind"]},
            "package": {"name": "cgmath", "version": "0.18.0", "source": checks.REGISTRY},
            "versions": {"patched": []}, "affected": {"functions": functions},
        })
    return {
        "settings": {"ignore": [], "target_os": [], "target_arch": [], "severity": None,
                     "informational_warnings": ["unmaintained", "unsound", "notice"]},
        "database": {"advisory-count": 1329},
        "vulnerabilities": {"count": 0, "list": []},
        "warnings": {"unmaintained": [findings[0]], "unsound": [findings[1]]},
    }


class AuditTests(unittest.TestCase):
    def setUp(self):
        self.report = audit_report()
        self.graphs = {target: {("cgmath", "0.18.0")} for target in POLICY["targets"]}

    def test_api_credential_stays_in_stdin_and_cannot_follow_redirects(self):
        with mock.patch.dict(checks.os.environ, {"GITHUB_TOKEN": "test-token"}), \
                mock.patch.object(checks.subprocess, "check_output", return_value=b"{}") as fetch:
            checks.fetch_bytes("https://api.github.com/repos/actions/checkout/commits/test")
            args, kwargs = fetch.call_args
            self.assertNotIn("--location", args[0])
            self.assertNotIn("test-token", " ".join(args[0]))
            self.assertIn("@-", args[0])
            self.assertEqual(kwargs["input"], b"Authorization: Bearer test-token\n")
            for url in ["https://github.com/source.tar.gz", "https://api.github.com.example.com/test"]:
                checks.fetch_bytes(url)
                args, kwargs = fetch.call_args
                self.assertIn("--location", args[0])
                self.assertNotIn("input", kwargs)
                self.assertNotIn("--header", args[0])

    def test_api_credential_rejects_header_injection(self):
        with mock.patch.dict(checks.os.environ, {"GITHUB_TOKEN": "bad\nheader"}), \
                mock.patch.object(checks.subprocess, "check_output") as fetch:
            with self.assertRaisesRegex(ValueError, "Invalid GitHub API credential"):
                checks.fetch_bytes("https://api.github.com/test")
            fetch.assert_not_called()

    def evaluate(self):
        return checks.evaluate_audit(self.report, POLICY, self.graphs, TODAY)

    def test_only_exact_reviewed_notices_pass_and_remain_visible(self):
        self.assertEqual(len(self.evaluate()), 2)
        self.assertIn("RUSTSEC-2026-0197", self.evaluate()[1])

    def test_new_vulnerability_fails_even_when_lock_only(self):
        finding = copy.deepcopy(self.report["warnings"]["unsound"][0])
        finding["advisory"]["id"] = "RUSTSEC-2099-0001"
        finding["package"]["name"] = "non-macos-dependency"
        self.report["vulnerabilities"] = {"count": 1, "list": [finding]}
        with self.assertRaisesRegex(ValueError, "lock-only"):
            self.evaluate()

    def test_unknown_notice_is_not_silenced(self):
        self.report["warnings"]["notice"] = [{"package": {"name": "new", "version": "1"}}]
        with self.assertRaisesRegex(ValueError, "Unreviewed"):
            self.evaluate()

    def test_yanked_package_reports_the_reason_without_an_advisory_id(self):
        self.report["warnings"]["yanked"] = [
            {"kind": "yanked", "advisory": None, "package": {"name": "withdrawn", "version": "1"}}
        ]
        with self.assertRaisesRegex(ValueError, "Unreviewed finding yanked.*withdrawn"):
            self.evaluate()

    def test_expired_exception_fails(self):
        with self.assertRaisesRegex(ValueError, "Expired"):
            checks.evaluate_audit(self.report, POLICY, self.graphs, date(2027, 1, 16))

    def test_new_package_version_invalidates_exception(self):
        self.report["warnings"]["unsound"][0]["package"]["version"] = "0.19.0"
        with self.assertRaisesRegex(ValueError, "version mismatch"):
            self.evaluate()

    def test_new_fix_requires_removal_of_exception(self):
        self.report["warnings"]["unsound"][0]["versions"]["patched"] = [">=0.18.1"]
        with self.assertRaisesRegex(ValueError, "fix is now available"):
            self.evaluate()

    def test_changed_affected_apis_fail(self):
        self.report["warnings"]["unsound"][0]["affected"]["functions"]["cgmath::new_api"] = []
        with self.assertRaisesRegex(ValueError, "affected APIs changed"):
            self.evaluate()

    def test_global_ignores_and_platform_filters_fail(self):
        for key in ("ignore", "target_os", "target_arch"):
            with self.subTest(key=key):
                self.report["settings"][key] = ["anything"]
                with self.assertRaises(ValueError):
                    self.evaluate()
                self.report["settings"][key] = []

    def test_unused_exception_fails(self):
        self.report["warnings"]["unsound"] = []
        with self.assertRaisesRegex(ValueError, "Stale"):
            self.evaluate()

    def test_severity_and_informational_filters_fail(self):
        self.report["settings"]["severity"] = "high"
        with self.assertRaisesRegex(ValueError, "severity filtering"):
            self.evaluate()
        self.report["settings"]["severity"] = None
        self.report["settings"]["informational_warnings"] = []
        with self.assertRaisesRegex(ValueError, "informational"):
            self.evaluate()


class SourceAndProvenanceTests(unittest.TestCase):
    def test_graphics_core_does_not_pull_in_platform_libraries(self):
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
        core = next(p for p in lock["package"] if p["name"] == "cocoa-way-core")
        checks.check_lock(lock)
        core["dependencies"] = ["smithay"]
        with self.assertRaisesRegex(ValueError, "platform-free core"):
            checks.check_lock(lock)

    def test_local_backend_lock_is_explicit_and_version_changes_need_review(self):
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
        checks.check_lock(lock)
        backend = next(package for package in lock["package"] if package["name"] == "wayland-backend")
        self.assertNotIn("source", backend)
        self.assertEqual(backend["version"], "0.3.11")
        backend["version"] = "0.3.12"
        with self.assertRaisesRegex(ValueError, "Re-review"):
            checks.check_lock(lock)

    def test_workflow_references_are_exact_verified_shas(self):
        for path in (ROOT / ".github/workflows").glob("*.yml"):
            checks.check_actions(path.read_text(), POLICY)
        for reference in ("actions/checkout@v4", "actions/checkout@" + "a" * 40,
                          "unknown/action@" + "a" * 40):
            with self.assertRaises(ValueError):
                checks.check_actions(f"- uses: {reference}\n", POLICY)

    def test_inline_or_quoted_action_keys_cannot_bypass_guard(self):
        action = POLICY["actions"][0]
        prefix = f"- uses: {action['repository']}@{action['sha']}\n"
        for line in ('- { uses: unknown/action@v1 }', '- "uses": unknown/action@v1'):
            with self.assertRaises(ValueError):
                checks.check_actions(prefix + line, POLICY)

    def test_api_guard_rejects_calls_and_ufcs_and_mentions(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "new.rs"
            for text in ("matrix.swap_columns(0, 0);", "Matrix::swap_columns(&mut m, 0, 0);",
                         "use Thing::swap_columns as alias;", "// swap_columns"):
                path.write_text(text)
                with self.assertRaises(ValueError):
                    checks.check_api_sources([path], ["swap_columns"])
            path.write_text("matrix.swap_rows(0, 1);")
            checks.check_api_sources([path], ["swap_columns"])

    def test_inventory_keeps_tracked_readme_and_ignores_only_untracked_docs(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            subprocess.run(["git", "init", "-q", directory], check=True)
            (root / ".gitignore").write_text("docs/\n*.md\n")
            (root / "README.md").write_text("tracked")
            (root / "docs").mkdir()
            (root / "docs/local.md").write_text("ignored")
            subprocess.run(["git", "-C", directory, "add", "-f", "README.md"], check=True)
            (root / "new.rs").write_text("// untracked source")
            files = checks.repository_files(root)
            self.assertIn(root / "README.md", files)
            self.assertIn(root / "new.rs", files)
            self.assertNotIn(root / "docs/local.md", files)

    def test_formula_drift_and_fabricated_checksum_fail(self):
        text = (ROOT / "Formula/cocoa-way.rb").read_text()
        checks.check_formula(text, POLICY, POLICY["workspace_version"])
        with self.assertRaises(ValueError):
            checks.check_formula(text, POLICY, "2.2.0")
        with self.assertRaises(ValueError):
            checks.check_formula(text.replace(POLICY["formula"]["sha256"], "0" * 64), POLICY, POLICY["workspace_version"])

    def test_formula_can_lag_a_reviewed_candidate_but_never_lead_it(self):
        text = (ROOT / "Formula/cocoa-way.rb").read_text()
        policy = copy.deepcopy(POLICY)
        policy["workspace_version"] = policy["formula"]["version"]
        checks.check_formula(text, policy, policy["workspace_version"])
        policy["workspace_version"] = "2.0.9"
        with self.assertRaisesRegex(ValueError, "newer"):
            checks.check_formula(text, policy, "2.0.9")
        policy["workspace_version"] = "2.1.1-rc.1"
        with self.assertRaisesRegex(ValueError, "Invalid stable"):
            checks.check_formula(text, policy, "2.1.1-rc.1")

    def test_graph_excludes_disconnected_non_macos_nodes_and_checks_consumers(self):
        root = str(ROOT / "Cargo.toml")
        metadata = {
            "workspace_members": ["app"],
            "packages": [
                {"id": "app", "name": "cocoa-way", "version": "2.1.0", "source": None, "manifest_path": root},
                {"id": "smithay", "name": "smithay", "version": "0.7.0", "source": None,
                 "manifest_path": str(ROOT / "vendor/smithay/Cargo.toml")},
                {"id": "cgmath", "name": "cgmath", "version": "0.18.0", "source": checks.REGISTRY},
                {"id": "other", "name": "other-platform", "version": "1", "source": checks.REGISTRY},
            ],
            "resolve": {"nodes": [
                {"id": "app", "dependencies": ["smithay"]},
                {"id": "smithay", "dependencies": ["cgmath"]},
                {"id": "cgmath", "dependencies": []},
                {"id": "other", "dependencies": []},
            ]},
        }
        graph = checks.check_graph(metadata, POLICY, [])
        self.assertNotIn(("other-platform", "1"), graph)
        backend = {"id": "backend", "name": "wayland-backend", "version": "0.3.11", "source": None,
                   "manifest_path": str(ROOT / "vendor/wayland-backend/Cargo.toml")}
        metadata["packages"].append(backend)
        metadata["resolve"]["nodes"].append({"id": "backend", "dependencies": []})
        metadata["resolve"]["nodes"][0]["dependencies"].append("backend")
        self.assertIn(("wayland-backend", "0.3.11"), checks.check_graph(metadata, POLICY, []))
        backend["version"] = "0.3.12"
        with self.assertRaisesRegex(ValueError, "Re-review"):
            checks.check_graph(metadata, POLICY, [])
        backend["version"] = "0.3.11"
        backend["manifest_path"] = str(ROOT / "unreviewed/wayland-backend/Cargo.toml")
        with self.assertRaisesRegex(ValueError, "Unapproved local"):
            checks.check_graph(metadata, POLICY, [])
        backend["manifest_path"] = str(ROOT / "vendor/wayland-backend/Cargo.toml")
        metadata["resolve"]["nodes"][0]["dependencies"].append("cgmath")
        with self.assertRaisesRegex(ValueError, "consumers changed"):
            checks.check_graph(metadata, POLICY, [])


class BridgeInstallerTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.home = self.root / "user home"
        self.home.mkdir()
        self.disk = self.root / "tools disk"
        self.disk.mkdir()
        self.source = self.disk / bundle.BRIDGE
        self.source.write_bytes(b'#!/bin/sh\ntouch "$HOME/started"\n')
        self.script = self.disk / "install.sh"
        self.script.write_bytes((ROOT / "scripts/linux-bridge-install.sh").read_bytes())
        self.target = self.home / ".local/bin" / bundle.BRIDGE

    def install(self, *args, success=False, system="Linux", uid="1000", before="", relative=False):
        # Simulate only the guest identity on Mac CI, never use the actual home.
        env = dict(HOME=str(self.home), TMPDIR=tempfile.gettempdir(), PATH="/usr/bin:/bin",
                   SYSTEM=system, TEST_UID=uid)
        shim = 'uname() { echo "$SYSTEM"; }; id() { echo "$TEST_UID"; }; '
        result = subprocess.run(["/bin/sh", "-c", shim + before + '. "$0"',
                                 "./install.sh" if relative else self.script, *args],
                                env=env, cwd=self.disk if relative else self.root,
                                stdin=subprocess.DEVNULL, text=True, capture_output=True, timeout=5)
        self.assertEqual(result.returncode == 0, success, result)
        self.assertFalse((self.home / "started").exists())
        return result.stdout

    def menu_bin(self):
        # Redirect only the fixed directory in the disposable copy, not the tools' PATH.
        apps = self.home / "usr/bin"
        apps.mkdir(parents=True)
        source = self.script.read_text()
        lookup = "path=/usr/bin/$name"
        self.assertEqual(source.count(lookup), 1)
        self.script.write_text(source.replace(lookup, 'path="$HOME/usr/bin/$name"'))
        return apps

    @staticmethod
    def executable(path, data=b"\x7fELF"):
        path.write_bytes(data)
        path.chmod(0o700)
        return path

    def test_menu_names_and_paths_are_saved_as_absolute_arguments_only(self):
        help_text = self.install("--help", success=True)
        self.assertIn("/usr/bin", help_text)
        self.assertIn("--menu foot mousepad", help_text)
        apps = self.menu_bin()
        foot = self.executable(apps / "foot")
        editor = self.executable(apps / "mousepad")
        other = self.executable(self.disk / "Viewer-2.0+")
        for name in ("foot", "od", "tr", "cmp"):
            self.executable(self.home / name, self.source.read_bytes())
        self.install("--menu", "foot", "mousepad", other, success=True, relative=True,
                     before='PATH="$HOME:/usr/bin:/bin"; ')
        item = self.home / ".local/share/applications/org.cocoaway.AppWindows.desktop"
        commands = [s for s in item.read_text().splitlines() if s.startswith("Exec=")]
        self.assertEqual(commands, [f'Exec="{self.target}" offer "{foot}" "{editor}" "{other}"'])
        original = item.stat()
        self.install("--menu", foot, editor, other, success=True)
        self.install("--menu", "mousepad")
        self.assertEqual(item.stat().st_ino, original.st_ino)
        self.assertEqual(item.stat().st_mtime_ns, original.st_mtime_ns)

    def test_menu_short_names_cannot_escape_or_bypass_checks(self):
        apps = self.menu_bin()
        foot = self.executable(apps / "foot")
        (apps / "linked").symlink_to(foot)
        self.executable(apps / "script", self.source.read_bytes())
        self.executable(apps / "menu.desktop", b"[Desktop Entry]\nExec=foot\n")
        self.executable(apps / "nonexec").chmod(0o600)
        for name in ("x" * 49, "foot -e", "--clipboard", "foot%f"):
            self.executable(apps / name)
        self.executable(self.home / "localonly")
        duplicate = self.executable(self.disk / "FooT")
        names = ["x" * 48] + [f"app{i}" for i in range(8)]
        for name in names:
            self.executable(apps / name)
        invalid = ("", "./foot", "usr/bin/foot", "../bin/foot", "linked", "script", "menu.desktop",
                   "nonexec", "x" * 49, "localonly", "foot -e", "--clipboard", "f*", "foot%f",
                   '$(touch "$HOME/started")')
        for args in [(), ("foot", duplicate), names] + [(name,) for name in invalid]:
            with self.subTest(args=args):
                self.install("--menu", *args, before='PATH="$HOME:/usr/bin:/bin"; ')
        self.install("--menu", "foot", before='XDG_DATA_HOME="$HOME/other"; ')
        self.assertFalse((self.home / ".local").exists())
        self.install("--menu", *names[:8], success=True)

    @unittest.skipUnless(Path("/usr/bin/bsdtar").is_file(), "requires macOS bsdtar")
    def test_read_only_media_and_manual_idempotent_install(self):
        guest = self.root / bundle.BRIDGE
        guest.write_bytes(self.source.read_bytes())
        for installer in (False, True):
            image = surface.bridge_media(guest, installer=installer)
            self.assertEqual(image.stat().st_mode & 0o777, 0o400)
            tar = "/usr/bin/bsdtar"
            names = subprocess.check_output([tar, "-tf", image], text=True).splitlines()
            self.assertEqual([n for n in names if n not in (".", "./")],
                             [bundle.BRIDGE, "install.sh"] if installer else [bundle.BRIDGE])
            self.source.write_bytes(subprocess.check_output([tar, "-xOf", image, bundle.BRIDGE]))
            if installer:
                self.script.write_bytes(subprocess.check_output([tar, "-xOf", image, "install.sh"]))
            image.unlink()
        for path in (self.source, self.script):
            path.chmod(0o444)
        self.disk.chmod(0o555)
        self.addCleanup(self.disk.chmod, 0o755)
        steps = self.install(success=True, relative=True)
        for command in ("check", "app"):
            self.assertIn(f'"$HOME/.local/bin/cocoa-way-bridge" {command} /absolute/program', steps)
        self.assertEqual(self.target.read_bytes(), guest.read_bytes())
        self.assertEqual(self.target.stat().st_mode & 0o777, 0o700)
        first = self.target.stat()
        self.install(success=True)
        self.assertEqual(self.target.stat().st_ino, first.st_ino)
        self.assertEqual(self.target.stat().st_ctime_ns, first.st_ctime_ns)
        self.assertEqual(list(self.target.parent.iterdir()), [self.target])

    def test_guest_only_no_links_or_replacement(self):
        self.install(system="Darwin")
        self.install(uid="0")
        self.source.unlink()
        self.install()
        self.source.symlink_to(self.script)
        self.install()
        self.assertEqual(list(self.home.iterdir()), [])
        self.source.unlink()
        self.source.write_bytes(b"bridge")
        outside = self.root / "outside"
        outside.mkdir()
        for path in (self.home / ".local", self.target.parent, self.target):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.symlink_to(outside)
            self.install()
            self.assertEqual(path.readlink(), outside)
            self.assertEqual(list(outside.iterdir()), [])
            path.unlink()
        self.target.symlink_to(outside / "missing")
        self.install()
        self.assertTrue(self.target.is_symlink())
        self.target.unlink()
        self.target.write_bytes(b"existing")
        self.target.chmod(0o700)
        self.install()
        self.assertEqual(self.target.read_bytes(), b"existing")
        self.target.write_bytes(self.source.read_bytes())
        self.target.chmod(0o600)
        self.install()
        self.assertEqual(self.target.stat().st_mode & 0o777, 0o600)

    def test_failed_copy_and_concurrent_destination_leave_no_staging_file(self):
        self.install(before='cat() { echo partial; }; ')
        self.assertEqual(list(self.target.parent.iterdir()), [])
        self.install(before='link() { echo winner > "$2"; command link "$1" "$2"; }; ')
        self.assertEqual(self.target.read_bytes(), b"winner\n")
        self.assertEqual(list(self.target.parent.iterdir()), [self.target])


class BundleTests(unittest.TestCase):
    def test_every_packaged_helper_is_rewritten_and_signed(self):
        script = (ROOT / "scripts/bundle-macos-app.sh").read_text()
        helpers = re.search(r"^for helper in (.+); do$", script, re.MULTILINE)
        self.assertIsNotNone(helpers)
        self.assertEqual(set(helpers.group(1).split()), set(bundle.EXECUTABLES[1:]))

    def test_only_pinned_interactive_kit_and_matching_read_only_media(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            hashes = {}
            for name in (*bundle.SURFACE_FILES, bundle.BRIDGE):
                data = name.encode()
                if name == bundle.MEDIA:
                    data = bytes(16 * 2048) + b"\x01CD001\x01" + bytes(33) + b"COCOA_WAY".ljust(32)
                (root / name).write_bytes(data)
                (root / name).chmod(0o400 if name == bundle.MEDIA else 0o700)
                hashes[name] = hashlib.sha256(data).hexdigest()
            manifest = dict(version=1, protocol="CWT1", host="macos-arm64", guest="linux-aarch64",
                            worker_option="--surface-viewer", guest_mode="run-virtio", gtk_fixture=False,
                            app=dict(requires_approval=True, clipboard=False), sha256=hashes,
                            manual_start=dict(option="--manual-start", offer="viewer_offer",
                                              start="viewer-start", skip="viewer-skip"),
                            bridge_media=dict(option="--bridge-media", label="COCOA_WAY",
                                              read_only=True, contents=[bundle.BRIDGE]))

            def pin(**updates):
                data = json.dumps({**manifest, **updates}).encode()
                (root / "kit.json").write_bytes(data)
                return hashlib.sha256(data).hexdigest()

            with mock.patch.object(bundle.subprocess, "check_output") as tar:
                tar.return_value = bundle.BRIDGE.encode()
                pins = bundle.load_surface_kit(root, pin())
                self.assertEqual(set(pins), {bundle.VM_HELPER, bundle.VIEWER, bundle.MEDIA})
                nested = {}
                for name in bundle.VIEWER_FILES:
                    path = root / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(name.encode())
                    path.chmod(0o700 if name == bundle.VIEWER_MAIN else 0o400)
                    nested[name] = hashlib.sha256(name.encode()).hexdigest()
                signed = bundle.load_surface_kit(root, pin(viewer_app=nested))
                self.assertNotIn(bundle.VIEWER, signed)
                self.assertEqual(set(signed), {bundle.VM_HELPER, bundle.MEDIA, *bundle.VIEWER_FILES})
                with self.assertRaisesRegex(ValueError, "nested viewer"):
                    bundle.load_surface_kit(root, pin(viewer_app={**nested, "../other": "0" * 64}))
                with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                    bundle.load_surface_kit(root, pin(viewer_app={**nested, bundle.VIEWER_MAIN: "0" * 64}))
                with self.assertRaisesRegex(ValueError, "manifest SHA-256"):
                    bundle.load_surface_kit(root, "0" * 64)
                for invalid in [dict(gtk_fixture=True), dict(app_slot="CWT1_SLOT1"),
                                dict(app=dict(requires_approval=False, clipboard=False)),
                                dict(app=dict(requires_approval=True, clipboard=True)),
                                dict(manual_start={}), dict(sha256={}), dict(host="linux-aarch64"),
                                dict(sha256={**hashes, bundle.MEDIA: "0" * 64})]:
                    with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                        bundle.load_surface_kit(root, pin(**invalid))
                tar.side_effect = [bundle.BRIDGE.encode(), b"other bridge"]
                with self.assertRaisesRegex(ValueError, "matching Linux bridge"):
                    bundle.load_surface_kit(root, pin())
                media = dict(manifest["bridge_media"], contents=[bundle.BRIDGE, "install.sh"])
                for invalid in [dict(read_only=False), dict(autorun=True), dict(contents=["install.sh"]),
                                dict(contents=[*media["contents"], "extra"])]:
                    with self.subTest(invalid=invalid), self.assertRaisesRegex(ValueError, "contract"):
                        bundle.load_surface_kit(root, pin(bridge_media={**media, **invalid}))
                names = b"cocoa-way-bridge\ninstall.sh\n"
                for listing in (b"cocoa-way-bridge\n", names + b"extra\n", names + b"install.sh\n"):
                    tar.side_effect = [listing]
                    with self.subTest(listing=listing), self.assertRaisesRegex(ValueError, "file list"):
                        bundle.load_surface_kit(root, pin(bridge_media=media))
                tar.side_effect = [names]
                with self.assertRaisesRegex(ValueError, "file list"):
                    bundle.load_surface_kit(root, pin())
                tar.side_effect = [names, b"other bridge"]
                with self.assertRaisesRegex(ValueError, "matching Linux bridge"):
                    bundle.load_surface_kit(root, pin(bridge_media=media))
                tar.side_effect = [names, bundle.BRIDGE.encode(), b"other installer"]
                with self.assertRaisesRegex(ValueError, "matching Linux bridge installer"):
                    bundle.load_surface_kit(root, pin(bridge_media=media))
                tar.side_effect = [names, bundle.BRIDGE.encode(), (ROOT / "scripts/linux-bridge-install.sh").read_bytes()]
                self.assertEqual(bundle.load_surface_kit(root, pin(bridge_media=media)), pins)
            macos = root / "Contents/MacOS"
            macos.mkdir(parents=True)
            (macos.parent / "Resources").mkdir()
            for name in bundle.SURFACE_FILES:
                (root / name).rename(macos / name)
            with self.assertRaises(FileNotFoundError):
                bundle.verify_surface_files(macos, pins)
            media = macos.parent / "Resources" / bundle.MEDIA
            (macos / bundle.MEDIA).rename(media)
            bundle.verify_surface_files(macos, pins)
            with self.assertRaisesRegex(ValueError, "Conflicting viewer"):
                bundle.verify_surface_files(macos, signed)
            flat = macos / bundle.VIEWER
            flat.rename(root / bundle.VIEWER)
            with self.assertRaises(FileNotFoundError):
                bundle.verify_surface_files(macos, signed)
            helpers = macos.parent / "Helpers"
            helpers.mkdir()
            (root / bundle.VIEWER_APP).rename(helpers / bundle.VIEWER_APP)
            bundle.verify_surface_files(macos, signed)
            seal = helpers / bundle.VIEWER_DATA[-1]
            seal.chmod(0o600)
            seal.write_bytes(b"changed seal")
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                bundle.verify_surface_files(macos, signed)
            (root / bundle.VIEWER).rename(flat)
            media.chmod(0o600)
            with self.assertRaisesRegex(ValueError, "read-only"):
                bundle.verify_surface_files(macos, pins)
            media.chmod(0o400)
            (macos / bundle.VIEWER).write_bytes(b"re-signed")
            with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
                bundle.verify_surface_files(macos, pins)
            (macos / bundle.VIEWER).unlink()
            with self.assertRaises(FileNotFoundError):
                bundle.verify_surface_files(macos, pins)
            (macos / bundle.VIEWER).symlink_to(macos / bundle.VM_HELPER)
            with self.assertRaisesRegex(ValueError, "regular kit file"):
                bundle.verify_surface_files(macos, pins)

    def test_surface_worker_must_recognize_both_siblings(self):
        valid = dict(state="ready", arch="arm64", surface_viewer=True, bridge_media=True,
                     min_cpus=1, max_cpus=4, min_memory_mib=512, max_memory_mib=4096)
        with mock.patch.object(bundle.subprocess, "check_output") as probe:
            probe.return_value = json.dumps(valid)
            bundle.check_surface_probe(bundle.VM_HELPER)
            self.assertEqual(probe.call_args.args[0], [bundle.VM_HELPER, "--probe"])
            for invalid in [dict(state="failed"), dict(arch="x86_64"), dict(surface_viewer=1),
                            dict(bridge_media=False), dict(max_cpus=0), dict(max_memory_mib=1)]:
                probe.return_value = json.dumps({**valid, **invalid})
                with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                    bundle.check_surface_probe(bundle.VM_HELPER)

    def test_preview_cannot_label_a_release_or_an_unpaired_build(self):
        for extra in ([], ["--version", "3.0.0"]):
            with (mock.patch.object(sys, "argv", ["supplychain-bundle.py", "Test.app", "--developer-preview", *extra]),
                  mock.patch.object(bundle.platform, "system", return_value="Darwin"),
                  self.assertRaisesRegex(ValueError, "paired, untagged builds")):
                bundle.main()

    def test_failed_surface_check_does_not_publish_or_fall_back(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            app = root / "Application With Spaces.app"
            argv = ["bundle", str(app), "--surface-kit", str(root), "--surface-kit-sha256", "a" * 64]
            with (mock.patch.object(sys, "argv", argv),
                  mock.patch.object(bundle.platform, "system", return_value="Darwin"),
                  mock.patch.object(bundle.platform, "machine", return_value="arm64"),
                  mock.patch.object(bundle.platform, "mac_ver", return_value=("14.0", "", "")),
                  mock.patch.object(bundle, "load_surface_kit", return_value={}),
                  mock.patch.object(bundle, "create_bundle", side_effect=lambda path, *_, **kw: path.mkdir()) as create,
                  mock.patch.object(bundle, "check_bundle", side_effect=ValueError("unmatched")) as check):
                with self.assertRaisesRegex(ValueError, "unmatched"):
                    bundle.main()
                self.assertEqual(list(root.iterdir()), [])
                create.assert_called_once()
                check.side_effect = None
                bundle.main()
                self.assertTrue(app.is_dir())
                with self.assertRaisesRegex(ValueError, "already exists"):
                    bundle.main()

    def test_bare_loader_and_executable_rpaths_are_valid(self):
        binary = Path("/Example.app/Contents/Frameworks/libxkbcommon.dylib")
        executable = Path("/Example.app/Contents/MacOS/cocoa-way")
        self.assertEqual(bundle.expand_path("@loader_path", binary, executable), binary.parent)
        self.assertEqual(bundle.expand_path("@executable_path", binary, executable), executable.parent)

    def test_load_command_parsing(self):
        commands = """Load command 1
          cmd LC_RPATH
      cmdsize 48
         path @executable_path/../Frameworks (offset 12)
Load command 2
          cmd LC_BUILD_VERSION
      cmdsize 32
     platform 1
        minos 14.0
          sdk 15.0
"""
        self.assertEqual(bundle.rpaths(commands), ["@executable_path/../Frameworks"])
        self.assertEqual(bundle.minimum_versions(commands), ["14.0"])
        self.assertEqual(bundle.version_tuple("14.1"), (14, 1, 0))

    def test_transitive_external_missing_pixman_and_escaping_symlinks_fail(self):
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / "Example.app"
            frameworks = app / "Contents/Frameworks"
            frameworks.mkdir(parents=True)
            executable = app / "Contents/MacOS/cocoa-way"
            binary = frameworks / "libfirst.dylib"
            library = frameworks / "libsecond.dylib"
            library.write_bytes(b"fixture")
            args = (binary, executable, [frameworks], app)
            self.assertEqual(bundle.resolve_dependency("@rpath/libsecond.dylib", *args), library.resolve())
            self.assertIsNone(bundle.resolve_dependency("/usr/lib/libSystem.B.dylib", *args))
            for name in ("/opt/homebrew/lib/libsecond.dylib", "@rpath/missing.dylib",
                         "@rpath/libpixman-1.dylib", "@rpath/../../../outside",
                         "/usr/lib/../../opt/homebrew/lib/bad.dylib"):
                with self.subTest(name=name), self.assertRaises(ValueError):
                    bundle.resolve_dependency(name, *args)
            outside = Path(directory) / "outside"
            outside.write_bytes(b"outside")
            library.unlink()
            library.symlink_to(outside)
            with self.assertRaises(ValueError):
                bundle.resolve_dependency("@rpath/libsecond.dylib", *args)


if __name__ == "__main__":
    unittest.main(verbosity=2)
