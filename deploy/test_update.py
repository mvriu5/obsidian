"""Offline release tests. The synthetic ELF fixtures are never executed."""
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch

import package_linux
import update


def fixture(marker):
    return b"\x7fELF\x02\x01\x01" + bytes(11) + b"\x3e\x00" + bytes(44) + marker


class UpdateTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.old = fixture(b"old")
        self.new = fixture(b"new")
        self.sha = update.digest(self.old)
        self.expected = update.digest(self.new)
        (self.root / "obsidian").write_bytes(self.old)
        self.state = self.root / ".obsidian-update"
        self.state.mkdir()
        (self.state / (self.sha + ".version")).write_text("v1.0.0")

    def upgrade(self):
        update.replace(self.root, self.sha, self.new, self.expected, "v1.1.0")

    def test_roundtrip_keeps_data(self):
        config = self.root / "obsidian.toml"
        config.write_bytes(b"custom settings")
        self.upgrade()
        self.assertEqual(update.current(self.root)[0], self.new)
        self.assertEqual(update.undo(self.root), "v1.0.0")
        self.assertEqual(update.current(self.root)[0], self.old)
        self.assertEqual(config.read_bytes(), b"custom settings")

    def test_tampering_and_downgrade(self):
        for data, tag in [(self.new + b"extra", "v1.1.0"), (self.new, "v0.9.9")]:
            with self.assertRaises(ValueError):
                update.replace(self.root, self.sha, data, self.expected, tag)
        self.assertEqual(update.current(self.root)[0], self.old)
        self.upgrade()
        (self.state / self.sha).write_bytes(self.new)
        with self.assertRaises(ValueError):
            update.undo(self.root)
        self.assertEqual(update.current(self.root)[0], self.new)

    def test_failure_leaves_original(self):
        with patch("update.os.replace", side_effect=OSError("disk full")):
            with self.assertRaises(OSError):
                self.upgrade()
        self.assertEqual(update.current(self.root)[0], self.old)
        self.assertFalse(list(self.state.glob(".stage-*")))

    def test_metadata(self):
        asset = {"name": update.ASSET, "size": len(self.new), "digest": "sha256:" + self.expected}
        meta = {"tag_name": "v1.1.0", "draft": False, "prerelease": False, "assets": [asset]}
        with patch("update.fetch", return_value=json.dumps(meta)):
            self.assertEqual(update.release(), ("v1.1.0", self.expected, len(self.new)))
        asset["digest"] = None
        with patch("update.fetch", return_value=json.dumps(meta)):
            with self.assertRaises(ValueError):
                update.release()
        for tag in ["v2.0.0-rc", "v1.2", "../v1.1.0"]:
            with self.assertRaises(ValueError):
                update.version(tag)

    @unittest.skipUnless(sys.platform == "linux", "Linux server lock")
    def test_active_session(self):
        with update.stopped(self.root):
            with self.assertRaises(ValueError), update.stopped(self.root):
                pass

    def test_package(self):
        (self.root / update.ASSET).write_bytes(self.old)
        (self.root / "NOTICE.txt").write_text("notice")
        archive = package_linux.pack(self.root, "v1.0.0")
        with tarfile.open(archive, "r:gz") as tar:
            self.assertEqual(tar.extractfile("obsidian").read(), self.old)
            self.assertEqual(tar.getmember("obsidian").mode, 0o755)
            self.assertEqual(tar.extractfile(f".obsidian-update/{self.sha}.version").read(), b"v1.0.0")
            self.assertTrue(all(x.isfile() for x in tar.getmembers()))
            self.assertFalse(any(x.name.startswith("worlds/") for x in tar.getmembers()))
        for line in (self.root / "SHA256SUMS").read_text().splitlines():
            sha, name = line.split()
            self.assertEqual(sha, update.digest((self.root / name).read_bytes()))
        for config in ("linux", "container"):
            doc = tomllib.loads((package_linux.ROOT / "deploy" / f"{config}.toml").read_text())
            self.assertTrue(doc["network"]["online_mode"])
            self.assertFalse(doc["local_admin"])
