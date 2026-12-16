"""Compare the shared Slint signal contract and Cargo build inputs.

Run after building native tests and the web player. This measures source file
overlap and callback wiring. It does not infer feature parity or code coverage.
"""

import argparse
import csv
import re
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MANAGER = ROOT / "Source/Manager"
WEB = ROOT / "Platforms/Web"
DOMAIN = MANAGER / "shinki-emu-manager-domain/src"
UI = MANAGER / "shinki-emu-manager-ui-slint"
NATIVE = MANAGER / "shinki-emu-manager/src"
# Additional surface geometry signals and two Slint-internal log forwards
# are outside the original host actions.
EXCLUDED = {"present-poster", "hide-posters", "poster-frame", "view-logs"}
INTERNAL = {
    ("Library", "cover-demand"),
    ("Patch", "cover-demand"),
    ("Notices", "dismiss"),
}
HOST_ONLY = {"present_poster", "hide_posters", "poster_frame"}


def rust_files(root, glob):
    return "\n".join(p.read_text(encoding="utf-8") for p in root.glob(glob))


def wiring():
    actions = {}
    group = ""
    for line in (UI / "ui/globals.slint").read_text(encoding="utf-8").splitlines():
        if match := re.match(r"export global (\w+)", line):
            group = match[1]
        if match := re.match(r"\s*callback ([\w-]+)\(", line):
            if match[1] not in EXCLUDED:
                actions[group, match[1]] = ""
    native = rust_files(NATIVE, "host*.rs")
    browser = rust_files(WEB, "src/*.rs")
    definitions = (DOMAIN / "commands.rs").read_text(encoding="utf-8")

    def check(group, name, installer):
        key = group, name.replace("_", "-")
        if key not in actions or actions[key]:
            raise ValueError(f"Unexpected or duplicate action {key}")
        for host in (native, browser):
            if not re.search(rf"\b{installer}\s*\(", host):
                raise ValueError(f"Missing call to {installer} for {key}")
        actions[key] = installer

    for install, group, body in re.findall(
        r"signals!\(\s*(bind_\w+),\s*(\w+),\s*\w+,\s*\{(.*?)\}\s*\);", definitions, re.S
    ):
        for name in re.findall(r"\bon_(\w+)\s*=>", body):
            check(group, name, install)
    for install, body in re.findall(
        r"pub fn (bind_\w+)\(.*?\{(.*?)\n\}", definitions, re.S
    ):
        for group, name in re.findall(
            r"(?:global::<(\w+)>\(\)|settings)\s*\.on_(\w+)", body
        ):
            check(group or "Settings", name, install)

    adapter = (UI / "src/adapter.rs").read_text(encoding="utf-8")
    for group, name in INTERNAL:
        method = name.replace("-", "_")
        if not re.search(rf"global::<{group}>\(\)\s*\.on_{method}\(", adapter):
            raise ValueError(f"Missing adapter binding for {group}.{name}")
        actions[group, name] = "SlintManagerAdapter"
    # The adapter owns the update signal group. Both hosts must opt into it.
    for key in actions:
        if key[0] == "SelfUpdate":
            if not re.search(
                r"update\.on_" + key[1].replace("-", "_") + r"\(", adapter
            ):
                raise ValueError(f"Missing update callback {key}")
            check(*key, "set_on_self_update_action")
    independent = set(re.findall(r"\.on_(\w+)\(", browser)) - HOST_ONLY
    if independent:
        raise ValueError(
            f"Bind common actions in the shared Manager first: {independent}"
        )
    return actions


def inputs(target, package):
    # Cargo layouts may use deps/ or build/<package>/<hash>/out/.
    name = package.replace("-", "_")
    candidates = list((target / "build" / package).glob(f"*/out/{name}*.d"))
    candidates += list((target / "deps").glob(f"{name}-*.d"))
    for dep in sorted(candidates, key=lambda f: f.stat().st_mtime, reverse=True):
        with dep.open(encoding="utf8") as handle:
            paths = handle.readline().split(": ", 1)[-1].split()
        files = set()
        for raw in paths:
            path = (ROOT / raw).resolve()
            if (
                path.suffix == ".rs"
                and path.is_relative_to(ROOT)
                and path.is_file()
                and path.parent.name != "out"
                and "vendor" not in path.relative_to(ROOT).parts
            ):
                files.add(path)
        if files:
            return files
    raise FileNotFoundError(f"Build {package} in {target} first")


def footprint(target):
    wasm = target / "web-slint/wasm32-unknown-unknown/release"
    windows = target / "debug"
    packages = [
        "shinki-emu-" + name
        for name in (
            "manager-core",
            "manager-domain",
            "patch-model",
            "manager-ui-slint",
            "metadata",
            "probe",
            "core-distribution",
            "translation",
            "self-update",
        )
    ]
    common = set()
    browser = inputs(wasm, "shinki-emu-manager-web")
    for package in packages:
        source = inputs(wasm, package)
        browser.update(source)
        common.update(source & inputs(windows, package))
    worker = target / "web-patch/wasm32-unknown-emscripten/release"
    source = inputs(worker, "shinki-emu-patch")
    browser.update(
        source | {ROOT / "Source/Tools/shinki-emu-patch/src/browser_main.rs"}
    )
    common.update(source & inputs(windows, "shinki-emu-patch"))
    scripts = set(WEB.glob("*.js")) | {
        ROOT / "Source/Tools/shinki-emu-patch/src/browser_imports.js"
    }

    # This is a physical input size. It includes inline tests, comments and
    # inactive cfg branches. Generated Rust, dependencies and Slint are excluded.
    def lines(files):
        return sum(len(p.read_text(encoding="utf8").splitlines()) for p in files)

    print("Rust files in both builds", len(common), "/", len(browser))
    print("Physical lines in those files", lines(common), "/", lines(browser))
    print("Web JavaScript lines", lines(scripts))
    print(
        "Document storage and projection only",
        lines({DOMAIN / "documents.rs", DOMAIN / "persistence.rs"}),
    )
    print("Browser Rust inputs outside the common set")
    for path in sorted(browser - common):
        print(path.relative_to(ROOT))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", type=Path)
    parser.add_argument("--csv", type=Path)
    args = parser.parse_args()
    actions = wiring()
    counts = Counter(group for (group, _), route in actions.items() if not route)
    covered = sum(bool(route) for route in actions.values())
    print("Shared signal bindings", covered, "/", len(actions))
    print("Unbound in this contract", counts.total(), dict(counts))
    if args.csv:
        with args.csv.open("w", newline="", encoding="utf-8-sig") as file:
            writer = csv.writer(file)
            writer.writerow(["Slint global", "Action", "Shared registration"])
            for (group, name), route in actions.items():
                writer.writerow([group, name, route or "—"])
    if args.target:
        footprint(args.target)


if __name__ == "__main__":
    main()
