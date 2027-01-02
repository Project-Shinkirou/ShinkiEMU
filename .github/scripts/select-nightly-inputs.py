#!/usr/bin/env python3
"""Print the newest reviewed private input tag and its recorded Manager commit."""
import json
from pathlib import Path
import re
import subprocess
import sys


def newest_tag(tags):
    cleaned = []
    for tag in tags:
        name = tag.removeprefix("refs/tags/").removesuffix("^{}")
        if name and name not in cleaned and not name.endswith("^{}"):
            cleaned.append(name)
    if not cleaned:
        raise ValueError("no reviewed mobile input tags")
    return sorted(cleaned, key=lambda name: [int(part) if part.isdigit() else part for part in re.split(r"[.-]", name)])[-1]


def main():
    store = Path(sys.argv[1])
    data = json.loads((store / "mobile-inputs.json").read_text("utf8"))
    tag, commit = data["tag"], data["source_commit"]
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise SystemExit("reviewed input commit is missing")
    print(tag)
    print(commit)


if __name__ == "__main__":
    if sys.argv[1:] == ["--newest-tag"]:
        print(newest_tag(sys.stdin.read().split()))
    else:
        main()
