"""Offline release tests. Run from the workspace root."""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import web_release as web

spec = importlib.util.spec_from_file_location("publish_web", Path(__file__).with_name("publish-web.py"))
publisher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publisher)
SHA = "a" * 40
TAG = "1.0.1"


class WebRelease(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.src = Path(temp.name) / "src"
        self.out = Path(temp.name) / "bundle"
        for name in web.REQUIRED:
            path = self.src / name
            path.parent.mkdir(exist_ok=True, parents=True)
            data = b"placeholder"
            if name.endswith(".wasm"):
                data = b"\x00asm"
            elif name.endswith(".ttf"):
                data = b"T" * 100001
            elif name == "index.html":
                data = b'<meta name="manager-version" content="1.0.0" />'
            path.write_bytes(data)

    def package(self):
        with contextlib.redirect_stdout(io.StringIO()):
            web.package(self.src, self.out, SHA, TAG)
        return web.verify(self.out, SHA, TAG)

    def test_web_identity(self):
        archive, receipt = self.package()
        self.assertEqual(archive.name, "ShinkiEMU-Web-Manager-1.0.1.zip")
        self.assertFalse(archive.name.startswith("ShinkiEMU-Manager-"))
        self.assertEqual(json.loads(receipt.read_bytes())["commit"], SHA)
        with zipfile.ZipFile(archive) as z:
            self.assertEqual(json.loads(z.read("manager.json"))["version"], TAG)
            self.assertIn(b'content="1.0.1"', z.read("index.html"))
        self.assertIn(b'content="1.0.0"', (self.src / "index.html").read_bytes())
        self.assertEqual(web.archive_name("1.0.0"), "ShinkiEMU-Manager-1.0.0-web.zip")
        self.assertEqual(web.identity(SHA, "preview-" + SHA)["version"], "1.0.0")
        with self.assertRaises(ValueError):
            web.identity(SHA, "1.0.2")
        with self.assertRaises(ValueError):
            web.verify(self.out, "b" * 40, TAG)
        archive.write_bytes(b"tampered")
        with self.assertRaises(ValueError):
            web.verify(self.out, SHA, TAG)

    def test_wrong_source_version(self):
        (self.src / "index.html").write_text("missing product version")
        with self.assertRaises(ValueError):
            self.package()

    def test_non_latest_stable_release(self):
        paths = self.package()
        assets = [dict(name=p.name, size=p.stat().st_size, digest="sha256:" + web.digest(p.read_bytes())) for p in paths]
        draft = dict(id=1, draft=True, tag_name=TAG, target_commitish=SHA)
        with patch.object(publisher.subprocess, "check_output", side_effect=[SHA, b"[[]]"]), \
             patch.object(publisher.subprocess, "run") as upload, \
             patch.object(publisher, "api", side_effect=[
                 dict(sha=SHA), draft, [], assets, dict(sha=SHA), draft,
                 dict(tag_name=TAG, draft=False, prerelease=False, html_url="ok"),
             ]) as api:
            publisher.publish(SHA, TAG, publisher.OWNER, self.out)
            self.assertEqual(upload.call_count, 2)
            self.assertEqual(api.call_args_list[1].args[1]["target_commitish"], SHA)
            final = api.call_args.args[1]
            self.assertEqual(final["make_latest"], "false")
            self.assertFalse(final["prerelease"])
            self.assertFalse(final["draft"])

    def test_existing_release_and_moved_tag_rejected(self):
        self.package()
        for remote, existing in [("b" * 40, [[]]), (SHA, [[dict(tag_name=TAG, draft=False)]])]:
            with patch.object(publisher.subprocess, "check_output", side_effect=[SHA, json.dumps(existing)]), \
                 patch.object(publisher, "api", return_value={"sha": remote}) as api, \
                 self.assertRaises(ValueError):
                publisher.publish(SHA, TAG, publisher.OWNER, self.out)
            self.assertEqual(api.call_count, 1)


if __name__ == "__main__":
    unittest.main()
