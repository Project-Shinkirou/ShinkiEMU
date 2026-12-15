"""Build static Manager and an independent, self-hosted Web core feed."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib
from zipfile import ZipFile, ZipInfo

HERE = Path(__file__).absolute().parent
ROOT = HERE.parents[1]
PIN = tomllib.loads((ROOT / "build/core-producers.toml").read_text("utf8"))[
    "ethornell-rs"
]
TARGET = "wasm32-unknown-unknown"
ABI = "shinki.emu.native.c.v3"
# Local experimental producer, descended from the reviewed native source.
WEB_COMMIT = "e54c92fb8c12c344541a7959fc4fb8125c6c541c"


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


def package_core(repo, pkg, out, base):
    feed = out / "v2"
    feed.mkdir(exist_ok=True)
    runtime = dict(
        display_name="ethornell-rs",
        target=TARGET,
        android_context="optional",
        implementations=[dict(plugin_id="ethornell-rs", family_id="ethornell")],
    )
    common = dict(
        plugin_id="ethornell-rs", version="0.1.0-web.2", abi=ABI, runtime=runtime
    )
    # Bind the worker to the JS import surface of this reviewed producer.
    glue_hash = digest((pkg / "shinki_emu_ethornell_web.js").read_bytes())
    (out / "binding.js").write_text(
        "export const binding = " + json.dumps(glue_hash), "utf8"
    )
    files = {p.name: p.read_bytes() for p in pkg.iterdir() if p.is_file()}
    for name in ["LICENSE-MPL-2.0", "MODIFICATIONS.md"]:
        files["licenses/" + name] = (repo / name).read_bytes()
    files["source-commit.txt"] = WEB_COMMIT.encode()
    manifest = dict(
        schema="shinki.emu.core_package.v2",
        **common,
        library="shinki_emu_ethornell_web_bg.wasm",
        files=[dict(path=k, sha256=digest(v)) for k, v in files.items()]
    )
    archive = feed / "ethornell-web.zip"
    with ZipFile(archive, "w") as z:
        z.writestr(ZipInfo("core.json"), json.dumps(manifest))
        for k, v in files.items():
            z.writestr(ZipInfo(k), v)
    entry = dict(
        **common,
        platform="web-wasm32",
        license="MPL-2.0",
        release_tag=common["version"],
        url=base.rstrip("/") + "/v2/" + archive.name,
        size=archive.stat().st_size,
        sha256=digest(archive.read_bytes())
    )
    data = json.dumps(
        dict(schema="shinki.emu.core_repository.v2", entries=[entry])
    ).encode()
    (feed / "cores.json").write_bytes(data)
    index = dict(
        schema="shinki.emu.metadata.index.v1",
        source_commit=WEB_COMMIT,
        generated_at_unix_ms=0,
        files=[dict(path="cores.json", size=len(data), sha256=digest(data))],
    )
    (feed / "index.json").write_text(json.dumps(index))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["build", "serve"])
    parser.add_argument("--core-dir", type=Path, default=os.getenv("BGI_REPO"))
    parser.add_argument("--base-url", default="http://127.0.0.1:8092")
    parser.add_argument("--port", type=int, default=8092)
    args = parser.parse_args()
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    out = target / "web"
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
    sibling = ROOT.parent / "ethornell-rs"
    repo = args.core_dir or (
        sibling if (sibling / ".git").exists() else target / "ethornell-src"
    )
    if not repo.exists():
        raise RuntimeError(
            "Provide the local experimental ethornell-rs checkout via --core-dir or BGI_REPO"
        )

    def git(*cmd):
        return subprocess.check_output(["git", *cmd], cwd=repo, text=True).strip()

    if git("rev-parse", "HEAD") != WEB_COMMIT or git("status", "--porcelain"):
        raise RuntimeError("Use a clean ethornell-rs checkout at " + WEB_COMMIT)
    subprocess.run(
        ["git", "merge-base", "--is-ancestor", PIN["commit"], WEB_COMMIT],
        cwd=repo,
        check=True,
    )
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        build(repo, "shinki-emu-ethornell-web", target / "web-exp", Path(tmp))
        package_core(repo, Path(tmp), out, args.base_url)
    upstream = repo / "platform/wasm"
    for name in ["audio-worklet.js", "style.css"]:
        shutil.copy(upstream / name, out)
    for name in ["index.html", "manager.js", "storage.js", "catalog.js", "probe.js"]:
        shutil.copy(HERE / name, out)
    # Keep upstream browser input, dialogs, audio and frame scheduling at the exact pin.
    js = (upstream / "main.js").read_text("utf8")
    player = js[js.index("const MOVE") : js.index("async function setting")].split(
        "// --- Settings"
    )[0]
    player += js[
        js.index("async function startAudio") : js.index("async function start(gameId")
    ]
    player += js[
        js.index("function onWorkerMessage") : js.index(
            'showFont();\nif (!("transferControl'
        )
    ].replace("location.reload();", "finish();")
    (out / "player.js").write_text(
        (HERE / "player.js").read_text("utf8") + "\n" + player, "utf8"
    )
    worker = (upstream / "worker.js").read_text("utf8")
    worker = (
        worker[
            worker.index("const files") : worker.index(
                "globalThis.ethornellSaveUserFile"
            )
        ]
        + worker[worker.index("// --- Engine loop") :]
    )
    worker = (
        worker.replace("start(message).catch", "load(message).catch")
        .replace("new WebEngine(", "new CoreKitSession(exports.shinki_emu_query,")
        .replace(
            "message.hidpiText,", "message.hidpiText, message.width, message.height,"
        )
        .replace("stopped = true;", "stopped = true; engine?.free(); engine = null;")
        .replace(
            "engine.step(now);",
            "engine.step(now); if (capture) { capture=false; postMessage({type:'surface', size:engine.snapshot().byteLength}); }",
        )
        .replace('case "start":', 'case "snapshot": capture=true; break; case "start":')
        .replace(
            "await init();",
            "const exports=await init({module_or_path:message.wasm}); if (typeof exports.shinki_emu_query !== 'function') throw Error('Missing CoreKit ABI');",
        )
        .replace("await loadSaves(gameId)", "message.saves")
    )
    (out / "worker.js").write_text(
        (HERE / "worker.js").read_text("utf8") + "\n" + worker, "utf8"
    )
    for name in [
        "NotoSansJP-Variable.ttf",
        "NotoSansSC-Variable.ttf",
        "OFL-NotoSansJP.txt",
        "OFL-NotoSansSC.txt",
    ]:
        shutil.copy(ROOT / "Assets/Fonts" / name, out)
    build(ROOT, "shinki-emu-manager-web", target / "web-slint", out / "pkg")
    print(out)


if __name__ == "__main__":
    main()
