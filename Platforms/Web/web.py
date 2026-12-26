"""Build static Manager and an independent, self-hosted Web core feed."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from zipfile import ZipFile, ZipInfo

HERE = Path(__file__).absolute().parent
ROOT = HERE.parents[1]
TARGET = "wasm32-unknown-unknown"
ABI = "shinki.emu.native.c.v4"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def build(repo, package, target, output):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    subprocess.run(
        [
            "cargo",
            "+stable",
            "build",
            "--locked",
            "--release",
            "--target",
            TARGET,
            "-p",
            package,
        ],
        cwd=repo,
        env=env,
        check=True,
    )
    cli = os.getenv("WASM_BINDGEN", "wasm-bindgen")
    if (
        subprocess.check_output([cli, "--version"], text=True).strip()
        != "wasm-bindgen 0.2.130"
    ):
        raise RuntimeError("Install wasm-bindgen-cli 0.2.130")
    wasm = target / TARGET / "release" / (package.replace("-", "_") + ".wasm")
    subprocess.run(
        [
            cli,
            str(wasm),
            "--target",
            "web",
            "--no-typescript",
            "--out-dir",
            str(output),
        ],
        check=True,
    )


def package_core(repo, descriptor, pkg, out, base):
    feed = out / "v2"
    feed.mkdir(exist_ok=True)
    spec = json.loads(descriptor.read_text("utf8"))
    revision = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=repo, text=True
    ).strip()
    if spec.get("abi_layout") != "53484b4900040002":
        raise ValueError("Producer does not declare the current CoreKit layout")
    if spec.get("target", TARGET) not in (TARGET, "wasm32-unknown-emscripten"):
        raise ValueError("Unsupported Web toolchain")
    stem = spec.get("crate", "core").replace("-", "_")
    runtime = dict(
        display_name=spec["display_name"],
        target=spec.get("target", TARGET),
        android_context="optional",
        implementations=spec["implementations"] if "implementations" in spec else [
            dict(plugin_id=spec["plugin_id"], family_id=spec["family_id"])
        ],
    )
    common = dict(
        plugin_id=spec["plugin_id"], version=spec["version"], abi=ABI, runtime=runtime
    )
    files = {
        "shinki_emu_core.wasm": (pkg / (stem + "_bg.wasm")).read_bytes(),
        "bindings.js": (pkg / (stem + ".js")).read_bytes(),
        "adapter.js": (descriptor.parent / "adapter.js").read_bytes(),
        "web.json": descriptor.read_bytes(),
        "source-commit.txt": revision.encode(),
    }
    for identifier in spec.get("extensions", []):
        if not identifier.isascii() or not 1 <= len(identifier) <= 128 or not all(c.isalnum() or c in "_-" for c in identifier):
            raise ValueError("Invalid extension ID")
        key = f"extensions/{identifier}.zip"
        if key in files:
            raise ValueError("Duplicate extension")
        files[key] = (descriptor.parent / key).read_bytes()
    for name in spec.get("licenses", []):
        destination = "licenses/" + Path(name).name
        if destination in files:
            destination = "licenses/" + Path(name).as_posix()
        files[destination] = (repo / name).read_bytes()
    manifest = dict(
        schema="shinki.emu.core_package.v2",
        **common,
        library="shinki_emu_core.wasm",
        files=[dict(path=k, sha256=digest(v)) for k, v in files.items()],
    )
    archive = feed / (spec["plugin_id"] + "-web.zip")
    with ZipFile(archive, "w") as z:
        z.writestr(ZipInfo("core.json"), json.dumps(manifest))
        for k, v in files.items():
            z.writestr(ZipInfo(k), v)
    entry = dict(
        **common,
        platform="web-wasm32",
        license=spec["license"],
        release_tag=common["version"],
        url=base.rstrip("/") + "/v2/" + archive.name,
        size=archive.stat().st_size,
        sha256=digest(archive.read_bytes()),
    )
    return entry


def write_feed(out, entries):
    feed = out / "v2"
    feed.mkdir(exist_ok=True)
    data = json.dumps(
        dict(schema="shinki.emu.core_repository.v2", entries=entries)
    ).encode()
    (feed / "cores.json").write_bytes(data)
    index = dict(
        schema="shinki.emu.metadata.index.v1",
        source_commit=subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
        ).strip(),
        generated_at_unix_ms=0,
        files=[dict(path="cores.json", size=len(data), sha256=digest(data))],
    )
    (feed / "index.json").write_text(json.dumps(index))


def stage_shell(out):
    """Reuse the same browser shell for local builds and cached portal artifacts."""
    for name in ("shinkiemu-icon.svg", "shinkiemu-mark.svg", "shinkirou-mark.svg"):
        shutil.copy(ROOT / "Assets/Branding" / name, out)
    for name in [
        "index.html",
        "startup.js",
        "isolate.js",
        "viewport.js",
        "manager.js",
        "platform.js",
        "services.js",
        "extension-worker.js",
        "extensions.js",
        "patch-worker.js",
        "patch-io.js",
        "gpu.js",
        "storage.js",
        "catalog.js",
        "probe.js",
        "directory.js",
        "worker.js",
        "core-loader.js",
        "player.js",
        "audio-worklet.js",
        "style.css",
    ]:
        shutil.copy(HERE / name, out)
    shutil.copy(ROOT / "THIRD_PARTY_NOTICES.md", out)
    shutil.copy(
        ROOT / "Source/Tools/shinki-emu-patch/vendor/repugnant-pickle/LICENSE",
        out / "LICENSE-repugnant-pickle.txt",
    )
    effects = out / "effects"
    effects.mkdir(exist_ok=True)
    for name in (
        "lanczos3",
        "xbrz",
        "scale2x",
        "deband",
        "sharp_bilinear",
        "fsr1_easu",
        "fsr1_rcas",
    ):
        shutil.copy(ROOT / "Assets/Effects/Builtin" / (name + ".wgsl"), effects)
    # Scope the observer to the generated module. Leave the browser global alone.
    bindings = out / "pkg/shinki_emu_manager_web.js"
    shim = "import { ResizeObserver } from '../viewport.js'\n"
    code = bindings.read_text("utf8")
    if not code.startswith(shim):
        bindings.write_text(shim + code, "utf8")
    import tomllib

    version = tomllib.loads(
        (ROOT / "Source/Manager/shinki-emu-manager/Cargo.toml").read_text("utf8")
    )["package"]["version"]
    html = out / "index.html"
    commit = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    html.write_text(
        html.read_text("utf8")
        .replace("__MANAGER_VERSION__", version)
        .replace("<!-- mirage -->", (HERE / "mirage.html").read_text("utf8"))
        .replace("/* splash */", (HERE / "splash.css").read_text("utf8"))
        .replace(
            'src="startup.js"',
            'src="startup.js" data-bytes="'
            + str((out / "pkg/shinki_emu_manager_web_bg.wasm").stat().st_size)
            + '"',
        )
        .replace("tree/main/", f"tree/{commit}/"),
        "utf8",
    )


def build_extensions(target, out):
    env = dict(os.environ, CARGO_TARGET_DIR=str(target / "web-patch"))
    flags = ["-sMODULARIZE=1", "-sEXPORT_ES6=1", "-sEXPORT_NAME=ExtensionVM",
             "-sENVIRONMENT=worker", "-sALLOW_MEMORY_GROWTH=1", "-sSTACK_SIZE=4194304",
             "-sEXPORTED_RUNTIME_METHODS=FS","-sEXPORTED_FUNCTIONS=_dispatch,_main",
             "-sINVOKE_RUN=0","-sFORCE_FILESYSTEM=1","-lc++","-lc++abi","-lunwind"]
    subprocess.run(["cargo", "+stable","rustc","--locked","--target","wasm32-unknown-emscripten",
                    "--release","-p","shinki-emu-manager-core","--features","luau",
                    "--bin","shinki-extension-worker","--", *["-Clink-arg="+f for f in flags]],
                   env=env, cwd=ROOT, check=True)
    directory=target/"web-patch"/"wasm32-unknown-emscripten"/"release"
    for filename in ["shinki-extension-worker.js","shinki_extension_worker.wasm"]:
        shutil.copy(directory/filename,out/filename)


def build_patch(target, out):
    # Build the existing patch VM as a worker with MEMFS and read-only WORKERFS.
    env = dict(os.environ, CARGO_TARGET_DIR=str(target / "web-patch"))
    compiler = shutil.which("emcc")
    if not compiler:
        raise RuntimeError("Activate the Emscripten SDK before the Web build")
    env.setdefault("CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER", compiler)
    env.setdefault("EM_CACHE", str(target / "web-patch" / "emcache"))
    flags = [
        "-sMODULARIZE=1",
        "-sEXPORT_ES6=1",
        "-sEXPORT_NAME=ShinkiPatch",
        "-sENVIRONMENT=worker",
        "-sALLOW_MEMORY_GROWTH=1",
        "-sSTACK_SIZE=8388608",
        "-sEXPORTED_RUNTIME_METHODS=FS,WORKERFS,callMain",
        "-sINVOKE_RUN=0",
        "--js-library",
        str(ROOT / "Source/Tools/shinki-emu-patch/src/browser_imports.js"),
        "-lworkerfs.js",
        "-lc++",
        "-lc++abi",
        "-lunwind",
    ]
    subprocess.run(
        [
            "cargo",
            "+stable",
            "rustc",
            "--locked",
            "--target",
            "wasm32-unknown-emscripten",
            "--release",
            "-p",
            "shinki-emu-patch",
            "--features",
            "browser-worker",
            "--bin",
            "shinki-patch-worker",
            "--",
            *["-Clink-arg=" + arg for arg in flags],
        ],
        cwd=ROOT,
        env=env,
        check=True,
    )
    release = target / "web-patch" / "wasm32-unknown-emscripten" / "release"
    for name in ("shinki-patch-worker.js", "shinki_patch_worker.wasm"):
        shutil.copy(release / name, out / name)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["build", "serve", "shell"])
    parser.add_argument("--producer", type=Path, action="append", default=[])
    parser.add_argument("--base-url", default="http://127.0.0.1:8092")
    parser.add_argument("--port", type=int, default=8092)
    args = parser.parse_args()
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    out = target / "web"
    if args.command == "shell":
        stage_shell(out)
        return
    if args.command == "serve":
        subprocess.run(
            [
                "python" if os.name == "nt" else "python3",
                "-m",
                "http.server",
                str(args.port),
                "--bind",
                "127.0.0.1",
                "--directory",
                str(out),
            ],
            check=True,
        )
        return
    out.mkdir(parents=True, exist_ok=True)
    entries = []
    for descriptor in args.producer:
        descriptor = descriptor.absolute()
        repo = next(p for p in descriptor.parents if (p / ".git").exists())
        spec = json.loads(descriptor.read_text("utf8"))
        with tempfile.TemporaryDirectory(dir=target) as tmp:
            if "prebuilt" in spec:
                tmp = descriptor.parent / spec["prebuilt"]
            else:
                build(repo, spec["crate"], target / "web-exp", Path(tmp))
            entries.append(
                package_core(repo, descriptor, Path(tmp), out, args.base_url)
            )
    write_feed(out, entries)
    shutil.copy(ROOT / "LICENSE-GPL-3.0", out)
    for name in [
        "NotoSansJP-Variable.ttf",
        "NotoSansSC-Variable.ttf",
        "OFL-NotoSansJP.txt",
        "OFL-NotoSansSC.txt",
    ]:
        shutil.copy(ROOT / "Assets/Fonts" / name, out)
    build(ROOT, "shinki-emu-manager-web", target / "web-slint", out / "pkg")
    build_patch(target, out)
    build_extensions(target, out)
    stage_shell(out)
    print(out)


if __name__ == "__main__":
    main()
