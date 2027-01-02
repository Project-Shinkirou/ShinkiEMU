"""Offline checks for automatic Manager nightly identity."""
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("nightly_identity", Path(__file__).with_name("nightly-identity.py"))
nightly = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nightly)
SHA = "a" * 40


class NightlyIdentity(unittest.TestCase):
    def test_version_uses_utc_commit_stamp(self):
        with patch.object(nightly, "native_version", return_value="1.0.2"), \
             patch.object(nightly.subprocess, "check_output", return_value="2027-01-02T13:31:05+00:00\n"):
            self.assertEqual(nightly.nightly_version(SHA), "1.0.2-nightly.20270102133105")
            self.assertEqual(nightly.android_version_code("1.0.2-nightly.20270102133105"), 31671065)
            self.assertTrue(nightly.is_nightly("1.0.2-nightly.20270102133105"))
            self.assertFalse(nightly.is_nightly("1.0.2-nightly.20270102"))
            self.assertFalse(nightly.is_nightly("1.0.2"))

    def test_rejects_unstable_base_and_short_sha(self):
        with self.assertRaises(ValueError):
            nightly.nightly_version("abc", "1.0.2")
        with self.assertRaises(ValueError):
            nightly.nightly_version(SHA, "1.0.2-nightly.1")


if __name__ == "__main__":
    unittest.main()
