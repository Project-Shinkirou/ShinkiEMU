#!/usr/bin/env python3
"""Publish the reviewed Web-only hotfix. Native release selection is unchanged."""
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

from web_release import NATIVE_BASE, WEB_HOTFIX, native_version, verify

OWNER = "Project-Shinkirou/ShinkiEMU"
LANGUAGES = {"zh-cn": "简体中文", "en": "English", "ja": "日本語"}


def plan(commit, tag):
    if tag != WEB_HOTFIX or native_version() != NATIVE_BASE or not re.fullmatch("[0-9a-f]{40}", commit):
        raise ValueError("wrong Web hotfix identity")
    links = []
    for lang, label in LANGUAGES.items():
        path = Path(f"docs/{lang}/releases/manager-{tag}.md")
        if not path.read_text("utf8").startswith(f"# ShinkiEMU Manager Web {tag}\n"):
            raise ValueError(f"missing Web release notes for {lang}")
        links.append(f"[{label}](https://github.com/{OWNER}/blob/{commit}/{path.as_posix()})")
    return (
        "Web only. Fixes the translation sample action in browser builds. "
        f"[Native downloads remain at {NATIVE_BASE}](https://github.com/{OWNER}/releases/tag/{NATIVE_BASE})."
        "\n\n" + " · ".join(links)
    )


def api(path, data=None, method="POST"):
    command = ["gh", "api", path]
    if data is not None:
        command += ["--method", method, "--input", "-"]
    return json.loads(subprocess.check_output(
        command, input=None if data is None else json.dumps(data).encode()
    ))


def publish(commit, tag, repo, folder):
    notes = plan(commit, tag)
    if repo != OWNER or subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != commit:
        raise ValueError("Web release owner or checkout mismatch")
    paths = verify(folder, commit, tag)
    expected = {p.name: (p.stat().st_size, "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest()) for p in paths}
    base = f"repos/{repo}"

    def check_tag():
        if api(f"{base}/commits/{tag}")["sha"] != commit:
            raise ValueError("Web release tag moved")

    check_tag()
    pages = json.loads(subprocess.check_output([
        "gh", "api", "--paginate", "--slurp", f"{base}/releases?per_page=100"
    ]))
    matched = [r for page in pages for r in page if r["tag_name"] == tag]
    if len(matched) > 1 or any(not r["draft"] or r["target_commitish"] != commit for r in matched):
        raise ValueError("refusing to replace a public release or an unrelated draft")
    fields = {"name": f"ShinkiEMU Manager Web {tag}", "body": notes, "prerelease": False}
    draft = matched[0] if matched else api(f"{base}/releases", {
        **fields, "tag_name": tag, "target_commitish": commit, "draft": True,
    })
    endpoint = f"{base}/releases/{draft['id']}"

    def assets():
        return {a["name"]: (a["size"], a["digest"]) for a in api(endpoint + "/assets?per_page=100")}

    existing = assets()
    if not existing.items() <= expected.items():
        raise ValueError("unexpected Web draft assets")
    for path in paths:
        if path.name not in existing:
            subprocess.run(["gh", "release", "upload", tag, str(path), "--repo", repo], check=True)
    if assets() != expected:
        raise ValueError("uploaded Web assets failed verification")
    check_tag()
    current = api(endpoint)
    if not current["draft"] or current["tag_name"] != tag or current["target_commitish"] != commit:
        raise ValueError("Web draft changed")
    result = api(endpoint, {**fields, "draft": False, "make_latest": "false"}, "PATCH")
    if result["draft"] or result["prerelease"] or result["tag_name"] != tag:
        raise ValueError("unexpected Web publication result")
    print(result["html_url"])


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan", commit, tag]:
            print(plan(commit, tag))
        case ["publish", commit, tag, owner, source]:
            publish(commit, tag, owner, Path(source))
        case _:
            raise SystemExit("expected plan COMMIT TAG or publish COMMIT TAG OWNER FOLDER")
