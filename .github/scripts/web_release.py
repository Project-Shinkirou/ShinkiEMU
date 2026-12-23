"""Build and verify the standalone Web release independently of any core feed."""
import hashlib
import json
from pathlib import Path
import sys
import tomllib
import zipfile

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


def identity(commit, tag):
    version = tomllib.loads(Path("Source/Manager/shinki-emu-manager/Cargo.toml").read_text("utf8"))["package"]["version"]
    if tag not in (version, "preview-" + commit, "web-" + commit):
        raise ValueError("Web version mismatch")
    return dict(schema="shinki.manager.web.v1", repository="Project-Shinkirou/ShinkiEMU",
                commit=commit, tag=tag, version=version, abi_layout="53484b4900040002")


def verify(folder, commit, tag):
    archive = folder / f"ShinkiEMU-Manager-{tag}-web.zip"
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
    archive = folder / f"ShinkiEMU-Manager-{tag}-web.zip"
    files = {}
    with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as z:
        for path in sorted(src.rglob("*")):
            name = path.relative_to(src).as_posix()
            if path.is_file() and not name.startswith("v2/"):
                data = path.read_bytes()
                files[name] = digest(data)
                z.writestr(name, data)
        z.writestr("manager.json", json.dumps(dict(identity(commit, tag), files=files)))
    pin = dict(commit=commit, tag=tag, sha256=digest(archive.read_bytes()))
    (folder / "manager-web.json").write_text(json.dumps(pin) + "\n")
    verify(folder, commit, tag)
    print(pin)


if __name__ == "__main__":
    package(Path(sys.argv[1]), Path(sys.argv[2]), *sys.argv[3:])
