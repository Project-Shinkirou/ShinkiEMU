"""Build and verify the standalone Web release independently of any core feed."""
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib
import zipfile

WEB_HOTFIX = "1.0.1"
NATIVE_BASE = "1.0.0"

REQUIRED = {
    "index.html", "startup.js", "isolate.js", "manager.js", "worker.js", "catalog.js",
    "pkg/shinki_emu_manager_web_bg.wasm", "pkg/shinki_emu_manager_web.js",
    "shinki_patch_worker.wasm", "shinki_extension_worker.wasm",
    "shinki-patch-worker.js", "shinki-extension-worker.js",
    "NotoSansSC-Variable.ttf", "NotoSansJP-Variable.ttf",
    "LICENSE-GPL-3.0", "THIRD_PARTY_NOTICES.md",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def native_version():
    return tomllib.loads(Path("Source/Manager/shinki-emu-manager/Cargo.toml").read_text("utf8"))["package"]["version"]


def release_version(tag):
    """Product version encoded by a release tag, or None for non-release tags."""
    version = native_version()
    if tag == WEB_HOTFIX and version == NATIVE_BASE:
        return WEB_HOTFIX
    if tag == version:
        return tag
    prefix = version + "-"
    if tag.startswith(prefix) and re.fullmatch(r"[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*", tag[len(prefix):]):
        return tag
    return None


def stamped_version(tag):
    release = release_version(tag)
    return release if release is not None and release != native_version() else None


def archive_name(tag):
    # Older native updaters treat any ShinkiEMU-Manager-* asset as a native update.
    if stamped_version(tag) is not None:
        return f"ShinkiEMU-Web-Manager-{tag}.zip"
    return f"ShinkiEMU-Manager-{tag}-web.zip"


def identity(commit, tag):
    version = release_version(tag)
    if version is None:
        if tag not in ("preview-" + commit, "web-" + commit):
            raise ValueError("Web version mismatch")
        version = native_version()
    return dict(schema="shinki.manager.web.v1", repository="Project-Shinkirou/ShinkiEMU",
                commit=commit, tag=tag, version=version, abi_layout="53484b4900040002")


def verify(folder, commit, tag):
    archive = folder / archive_name(tag)
    receipt = folder / "manager-web.json"
    if json.loads(receipt.read_bytes()) != dict(commit=commit, tag=tag, sha256=digest(archive.read_bytes())):
        raise ValueError("wrong Web receipt")
    with zipfile.ZipFile(archive) as z:
        names = set(z.namelist())
        if len(names) != len(z.namelist()) or not REQUIRED <= names:
            raise ValueError("incomplete Web release")
        files = {}
        for name in names - {"manager.json"}:
            if "/" in name and name.split("/")[0] not in ("pkg", "effects"):
                raise ValueError(name)
            data = z.read(name)
            if name == "index.html" and release_version(tag) is not None:
                if data.count(b'name="manager-version"') != 1 or f'name="manager-version" content="{tag}"'.encode() not in data:
                    raise ValueError("wrong Web product version")
            if not data or (name.endswith(".wasm") and not data.startswith(b"\0asm")):
                raise ValueError(name)
            if name.endswith(".ttf") and len(data) < 100000:
                raise ValueError("missing LFS font")
            files[name] = digest(data)
        if json.loads(z.read("manager.json")) != dict(identity(commit, tag), files=files):
            raise ValueError("invalid Web manifest")
    return [archive, receipt]


def package(src, folder, commit, tag):
    folder.mkdir(parents=True)
    archive = folder / archive_name(tag)
    stamped = stamped_version(tag)
    files = {}
    with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as z:
        for path in sorted(src.rglob("*")):
            name = path.relative_to(src).as_posix()
            if path.is_file() and not name.startswith("v2/"):
                data = path.read_bytes()
                if name == "index.html" and stamped is not None:
                    # web.py starts with the native version. Stamp only the Web
                    # product metadata, before computing any manifest hashes.
                    before = f'name="manager-version" content="{native_version()}"'.encode()
                    if data.count(before) != 1:
                        raise ValueError("unexpected Web base version")
                    data = data.replace(before, f'name="manager-version" content="{stamped}"'.encode())
                files[name] = digest(data)
                z.writestr(name, data)
        z.writestr("manager.json", json.dumps(dict(identity(commit, tag), files=files)))
    pin = dict(commit=commit, tag=tag, sha256=digest(archive.read_bytes()))
    (folder / "manager-web.json").write_text(json.dumps(pin) + "\n")
    verify(folder, commit, tag)
    print(pin)


if __name__ == "__main__":
    package(Path(sys.argv[1]), Path(sys.argv[2]), *sys.argv[3:])
