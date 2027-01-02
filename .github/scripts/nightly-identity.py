#!/usr/bin/env python3
"""Derive one Manager nightly version from a main commit."""
from datetime import datetime, timezone
from pathlib import Path
import re
import subprocess
import sys
import tomllib

NIGHTLY = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+-nightly\.[0-9]{14}$")


def native_version():
    return tomllib.loads(Path("Source/Manager/shinki-emu-manager/Cargo.toml").read_text("utf8"))["package"]["version"]


def commit_stamp(commit):
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("nightly identity requires a full commit SHA")
    raw = subprocess.check_output(["git", "show", "-s", "--format=%cI", commit], text=True).strip()
    stamped = datetime.fromisoformat(raw).astimezone(timezone.utc)
    return stamped.strftime("%Y%m%d%H%M%S")


def nightly_version(commit, version=None):
    version = native_version() if version is None else version
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Manager nightly requires a stable Cargo version")
    tag = f"{version}-nightly.{commit_stamp(commit)}"
    if not NIGHTLY.fullmatch(tag):
        raise ValueError(f"invalid nightly version: {tag}")
    return tag


def android_version_code(tag):
    if not NIGHTLY.fullmatch(tag):
        raise ValueError(f"invalid nightly version: {tag}")
    stamped = datetime.strptime(tag.rsplit(".", 1)[1], "%Y%m%d%H%M%S").replace(tzinfo=timezone.utc)
    # Seconds since 2026-01-01 stay monotonic and inside Android's positive int range.
    code = int((stamped - datetime(2026, 1, 1, tzinfo=timezone.utc)).total_seconds())
    if not 91 <= code <= 2**31 - 1:
        raise ValueError(f"nightly Android versionCode out of range: {code}")
    return code


def is_nightly(tag):
    return bool(NIGHTLY.fullmatch(tag))


if __name__ == "__main__":
    commit = sys.argv[1] if len(sys.argv) > 1 else subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
    tag = nightly_version(commit)
    print(tag)
    print(android_version_code(tag))
