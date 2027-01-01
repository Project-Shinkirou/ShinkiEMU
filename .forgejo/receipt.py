"""Check per-target Manager candidates and retain timings alongside them."""
import hashlib
import json
import os
from pathlib import Path
import sys
import time
import tomllib


def check(folder, platform, version, commit, targets):
    if platform == "web":
        # web_release.py already verified every file in the ZIP.
        receipt = json.loads((folder / "manager-web.json").read_bytes())
        if receipt["tag"] != version or receipt["commit"] != commit:
            raise ValueError("Web candidate identity mismatch")
    elif platform == "android-compile":
        report = json.loads((folder / "android.json").read_bytes())
        if (report["component"], report["target"], report["status"], report["artifact"]) != (
            "manager", "aarch64-linux-android", "built", None
        ):
            raise ValueError("Expected the two-ABI compile-only Manager CI report")
    else:
        for target in targets:
            row = folder / target
            receipt = json.loads((row / "release.json").read_bytes())
            if (receipt["component"], receipt["target"], receipt["source_commit"],
                receipt["version"], receipt["release_scope"], receipt["bundled_cores"]) != (
                "manager", target, commit, version, "all", "none"
            ):
                raise ValueError(f"Wrong Manager candidate: {target}")
            asset = receipt["archive"]
            path = row / asset["name"]
            if path.parent != row or path.stat().st_size != asset["size"]:
                raise ValueError(f"Invalid candidate file: {target}")
            with path.open("rb") as stream:
                if hashlib.file_digest(stream, "sha256").hexdigest() != asset["sha256"]:
                    raise ValueError(f"Candidate hash mismatch: {target}")


if __name__ == "__main__":
    version = os.environ["VERSION"]
    commit = os.environ["SOURCE_COMMIT"]
    platform = os.environ["PLATFORM"]
    manifest = Path("Source/Manager/shinki-emu-manager/Cargo.toml")
    if tomllib.loads(manifest.read_text(encoding="utf8"))["package"]["version"] != version:
        raise ValueError("Manager version differs from release tag")
    check(Path("candidate"), platform, version, commit, sys.argv[1:])
    start = int(os.environ["STARTED_AT"])
    build = int(os.environ["BUILD_STARTED_AT"])
    end = int(time.time())
    record = dict(version=version, commit=commit, platform=platform, targets=sys.argv[1:],
                  metadata_commit=os.environ["METADATA_COMMIT"], started_at=start,
                  finished_at=end, setup_seconds=build-start, build_seconds=end-build,
                  elapsed_seconds=end-start)
    print(json.dumps(record))
    Path("candidate/timing.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf8")
