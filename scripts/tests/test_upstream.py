import hashlib
import io
import tarfile
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import upstream
import publish


class UpdateTests(unittest.TestCase):
    def test_skip_or_bump_once(self):
        old = ("0.2.9", "0.2.9", "0.0.999")
        self.assertEqual(upstream.choose(old, "0.2.9", "0.0.999"), old)
        self.assertEqual(upstream.choose(old, "0.2.8", "0.0.990"), old)
        self.assertEqual(upstream.choose(old, "0.2.10", "0.0.999"), ("0.2.10", "0.2.10", "0.0.999"))
        self.assertEqual(upstream.choose(old, "0.2.8", "0.0.1000"), ("0.2.10", "0.2.9", "0.0.1000"))
        self.assertEqual(upstream.choose(old, "0.3.0", "0.0.1000"), ("0.2.10", "0.3.0", "0.0.1000"))
        with self.assertRaises(ValueError):
            upstream.choose(old, "1.0.0-rc.1", "0.0.999")

    def test_data_only_update_changes_all_version_pins(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            files = {}
            for field in ("MANIFEST", "CARGO", "LOCK"):
                src = getattr(upstream, field)
                files[field] = root / src.name
                files[field].write_bytes(src.read_bytes())
            lock = root / "reference.json"
            lock.write_bytes(upstream.reference.LOCK.read_bytes())
            with patch.multiple(upstream, **files), patch.object(upstream.reference, "LOCK", lock):
                old = upstream.versions()
                data = old[2].split(".")
                data[-1] = str(int(data[-1]) + 1)
                expected = upstream.choose(old, old[1], ".".join(data))
                candidate = {**json.loads(lock.read_text()), "version": expected[2]}
                with patch.object(upstream.reference, "new_lock", return_value=candidate):
                    upstream.update(old, expected, {})
                self.assertEqual(upstream.versions(), expected)

    def test_bad_npm_integrity_stops_release(self):
        meta = {"name": "lmfpd-data", "version": "0.0.15", "dist": {
            "tarball": upstream.reference.archive_url("0.0.15"), "integrity": "sha512-invalid"
        }}
        with patch.object(upstream.reference, "download", return_value=b"corrupt"):
            with self.assertRaisesRegex(ValueError, "integrity"):
                upstream.reference.new_lock(meta)

    def test_unpublished_tag_is_retried(self):
        for published in [True, False]:
            with self.subTest(published=published):
                releases = [{"tag_name": "v0.2.8", "draft": not published}]
                replies = ["chore: release fingerprint v0.2.8", "v0.2.8", json.dumps(releases)]
                with patch.object(upstream, "command", side_effect=replies):
                    self.assertEqual(upstream.pending_release("0.2.8"), not published)

    def test_reject_modified_package(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "ztyawc.model-fingerprint-0.2.8-x86_64-unknown-linux-gnu.tar.gz"
            path.write_bytes(b"modified")
            digest = hashlib.sha256(b"tested package").hexdigest()
            Path(str(path) + ".sha256").write_text(f"{digest}  {path.name}\n")
            with self.assertRaisesRegex(ValueError, "checksum"):
                publish.check_assets("0.2.8", path.parent)

    def test_standalone_archive_requires_matching_page_and_platform(self):
        author = json.loads(upstream.MANIFEST.read_text())
        payloads = {
            "bin/plugin": b"test",
            "web/index.html": b'<script defer src="./app.js"></script><link href="./app.css">',
            "web/app.js": b"test js",
            "web/app.css": b"test css",
        }
        manifest = {
            **author,
            "package": {
                "files": {name: hashlib.sha256(blob).hexdigest() for name, blob in payloads.items()},
                "target": {"os": "linux", "architecture": "aarch64"},
                "protocolVersion": 9,
            },
        }

        def check(cpu):
            buf = io.BytesIO()
            with tarfile.open(fileobj=buf, mode="w") as tar:
                for name, blob in {**payloads, "plugin.json": json.dumps(manifest).encode()}.items():
                    info = tarfile.TarInfo(name)
                    info.size = len(blob)
                    tar.addfile(info, io.BytesIO(blob))
            buf.seek(0)
            with tarfile.open(fileobj=buf) as tar:
                publish.check_plugin(tar, author, author["version"], cpu)

        check("aarch64")
        with self.assertRaisesRegex(ValueError, "platform"):
            check("x86_64")
        payloads["web/app.js"] = b"changed"
        with self.assertRaisesRegex(ValueError, "app.js"):
            check("aarch64")
        del manifest["package"]["files"]["web/app.js"]
        with self.assertRaisesRegex(ValueError, "Missing"):
            check("aarch64")
