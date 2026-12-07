#!/usr/bin/env python3
"""Resolve the Manager base and exact-target v2 core packages for mobile CI."""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import urlopen
from zipfile import ZipFile

ORG = "Project-Shinkirou"
CATALOG = "https://project-shinkirou.github.io/data/shinkiemu/v2/cores/index.json"
ABI = "shinki.emu.native.c.v3"
SCHEMA = "shinki.emu.core_package.v2"
PLATFORMS = {
    "ios": ("ios-aarch64-device-sideload.ipa", "aarch64-apple-ios", "ios-aarch64"),
    "ohos": ("ohos-aarch64-debug-test-signed.hap", "aarch64-unknown-linux-ohos", "ohos-aarch64"),
}
MAX_PACKAGE_BYTES = 512 * 1024 * 1024
VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
                     r"(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
                     r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?")
CORE_ID = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def gh_json(*args):
    return json.loads(subprocess.check_output(["gh", *args], text=True, encoding="utf-8"))


def api_pages(endpoint):
    return gh_json("api", "--paginate", "--slurp", endpoint)


def fetch_zip(url, destination, expected_size, expected_digest=None):
    origin = urlsplit(url)
    require(origin.scheme == "https" and origin.netloc == "github.com"
            and origin.path.startswith(f"/{ORG}/") and "/releases/download/" in origin.path
            and not origin.query and not origin.fragment, f"unexpected core asset URL {url}")
    require(type(expected_size) is int and 0 < expected_size <= MAX_PACKAGE_BYTES,
            f"invalid core asset size for {url}")
    sha = hashlib.sha256()
    size = 0
    with urlopen(url, timeout=120) as response, destination.open("xb") as output:
        require(urlsplit(response.url).scheme == "https", "insecure core download redirect")
        while block := response.read(1024 * 1024):
            size += len(block)
            require(size <= expected_size, f"oversized core asset {url}")
            sha.update(block)
            output.write(block)
    digest = sha.hexdigest()
    require(size == expected_size and (expected_digest is None or digest == expected_digest),
            f"asset size or digest mismatch for {url}")
    return digest


def descriptor(package):
    with ZipFile(package) as archive:
        entry = archive.getinfo("core.json")
        require(entry.file_size <= 1024 * 1024, f"oversized core.json in {package}")
        return json.loads(archive.read(entry))


def catalog_candidates(target):
    try:
        with urlopen(CATALOG, timeout=30) as response:
            catalog = json.load(response)
    except HTTPError as error:
        if error.code == 404:
            print("Mobile core catalog unavailable; checking official GitHub Releases.", flush=True)
            return []
        raise
    require(catalog["schema"] == "shinki.emu.core_repository.v2", "unexpected core catalog schema")
    return [entry for entry in catalog["entries"]
            if entry["runtime"]["target"] == target and entry["abi"] == ABI]


def release_assets(target, platform, manager_repo):
    # First-party product repos and the Manager's reviewed external producer repos.
    pins = tomllib.loads(Path("build/core-producers.toml").read_text(encoding="utf-8"))
    repos = {entry["repo"].removeprefix("https://github.com/") for entry in pins.values()}
    repos.update(item["full_name"]
                 for page in api_pages(f"orgs/{ORG}/repos?type=public&per_page=100")
                 for item in page if item["name"].startswith("shinki-emu-"))
    repos.add(manager_repo)
    suffixes = (f"-{target}.zip", f"-{platform}.zip")
    for repo in sorted(repos):
        for page in api_pages(f"repos/{repo}/releases?per_page=100"):
            for release in page:
                if release["draft"]:
                    continue
                for asset in release["assets"]:
                    if asset["name"].startswith("shinki-emu-core-") and asset["name"].endswith(suffixes):
                        yield asset


def version_key(entry):
    version = entry["version"]
    identity = entry.get("identity")
    if identity:
        return (1, identity["release_sequence"], version)
    parsed = VERSION.fullmatch(version)
    require(parsed, f"invalid core version {version}")
    major, minor, patch, pre = parsed.groups()
    prerelease = tuple((0, int(part)) if part.isdigit() else (1, part)
                       for part in pre.split(".")) if pre else ()
    return (0, (int(major), int(minor), int(patch)), not pre, prerelease, version)


def selected_version(entry, requested):
    core_id = entry["plugin_id"].lower()
    return requested is None or (core_id in requested
                                 and requested[core_id] in (None, entry["version"]))


def read_requests(value):
    if value.strip() == "all":
        return None
    result = {}
    for selector in value.split(","):
        core_id, sep, version = selector.strip().partition("@")
        require(CORE_ID.fullmatch(core_id) and (not sep or version and "@" not in version),
                f"invalid core selector {selector!r}")
        core_id = core_id.lower()
        require(core_id not in result, f"duplicate core selector {core_id}")
        result[core_id] = version if sep else None
    return result


def main():
    version, platform, selectors, manager_repo, pack = sys.argv[1:]
    require(VERSION.fullmatch(version), "manager_version must be a bare SemVer release tag")
    suffix, target, catalog_platform = PLATFORMS[platform]
    inputs = Path("mobile-inputs")
    inputs.mkdir()
    base_name = f"ShinkiEMU-Manager-{version}-{suffix}"
    subprocess.run(["gh", "release", "download", "--repo", manager_repo, "--pattern",
                    base_name, "--dir", str(inputs), version], check=True)
    base = inputs / base_name
    receipt = json.loads(subprocess.check_output([pack, "inspect", str(base)], text=True, encoding="utf-8"))
    require(receipt["version"] == version and receipt["platform"] == platform
            and receipt["target"] == target and receipt["bundled_cores"] == "none",
            "Manager release asset is not the requested zero-core base")

    requested = read_requests(selectors)
    catalog = [entry for entry in catalog_candidates(target) if selected_version(entry, requested)]
    chosen = {}
    for entry in catalog:
        core_id = entry["plugin_id"].lower()
        previous = chosen.get(core_id)
        if previous is None or version_key(entry) > version_key(previous[0]):
            chosen[core_id] = (entry, None)
        elif version_key(entry) == version_key(previous[0]):
            require(entry["sha256"] == previous[0]["sha256"],
                    f"ambiguous catalog assets for {entry['plugin_id']}@{entry['version']}")
    if (requested is None and not chosen) or (requested is not None and requested.keys() - chosen.keys()):
        with_cache = {}
        fallback_requests = None if requested is None else {
            core_id: requested[core_id] for core_id in requested.keys() - chosen.keys()
        }
        for index, asset in enumerate(release_assets(target, catalog_platform, manager_repo)):
            package = inputs / f"candidate-{index}.zip"
            api_digest = asset.get("digest") or ""
            require(not api_digest or re.fullmatch(r"sha256:[0-9a-f]{64}", api_digest),
                    "unexpected GitHub asset digest")
            digest = fetch_zip(asset["browser_download_url"], package, asset["size"],
                               api_digest.removeprefix("sha256:") or None)
            entry = descriptor(package)
            if (entry.get("schema") != SCHEMA or entry.get("abi") != ABI
                    or (entry.get("runtime") or {}).get("target") != target
                    or not selected_version(entry, fallback_requests)):
                package.unlink()
                continue
            core_id = entry["plugin_id"].lower()
            previous = with_cache.get(core_id)
            if previous and version_key(previous[0]) >= version_key(entry):
                require(version_key(previous[0]) != version_key(entry) or previous[2] == digest,
                        f"ambiguous release assets for {entry['plugin_id']}@{entry['version']}")
                package.unlink()
                continue
            if previous:
                previous[1].unlink()
            with_cache[core_id] = (entry, package, digest)
        chosen.update({core_id: (entry, (package, digest))
                       for core_id, (entry, package, digest) in with_cache.items()})
    if requested is not None:
        require(requested.keys() <= chosen.keys(),
                f"no compatible v2 package for {', '.join(sorted(requested.keys() - chosen.keys()))}")

    fingerprint = hashlib.sha256()
    packages = []
    for index, (entry, cached) in enumerate(chosen[key] for key in sorted(chosen)):
        package = inputs / f"core-{index}.zip"
        if cached:
            downloaded, digest = cached
            downloaded.rename(package)
        else:
            require(re.fullmatch(r"[0-9a-f]{64}", entry["sha256"]), "invalid catalog asset digest")
            digest = fetch_zip(entry["url"], package, entry["size"], entry["sha256"])
            manifest = descriptor(package)
            require(manifest["schema"] == SCHEMA and all(
                manifest.get(field) == entry.get(field)
                for field in ("plugin_id", "version", "runtime", "identity", "abi")
            ), f"catalog and package metadata differ for {entry['plugin_id']}")
        packages.append(package.name)
        fingerprint.update(bytes.fromhex(digest))
        print(f"Selected {entry['plugin_id']}@{entry['version']} for {target}")
    print(f"Selected {len(packages)} native cores for {target}")
    identifier = fingerprint.hexdigest()[:16] if packages else "no-cores"
    output = f"ShinkiEMU-Manager-{version}-{platform}-assembled-{identifier}.{base.suffix[1:]}"
    (inputs / "plan.json").write_text(json.dumps({
        "base": base.name, "cores": packages, "output": output,
    }), encoding="utf-8")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(f"Mobile assembly input selection failed: {error}")
