#!/usr/bin/env python3
"""Wrap the staged Linux Manager distribution in a type-2 AppImage."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from urllib.request import urlopen


TOOL = (
    "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage",
    "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0",
)
RUNTIME = (
    "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
    "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
)
SOURCES = {
    "type2-runtime.tar.gz": (
        "https://codeload.github.com/AppImage/type2-runtime/tar.gz/dd6cebedcbddde9c82f89b011e8e1d40b6e43868",
        "f5fec23be76e50e2445ed2d018bac49b367490fc483c62c4637e99ec705d27ba",
    ),
    "fuse-3.15.0.tar.xz": (
        "https://github.com/libfuse/libfuse/releases/download/fuse-3.15.0/fuse-3.15.0.tar.xz",
        "70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0",
    ),
    "squashfuse-0.5.2.tar.gz": (
        "https://github.com/vasi/squashfuse/archive/0.5.2.tar.gz",
        "db0238c5981dabbd80ee09ae15387f390091668ca060a7bc38047912491443d3",
    ),
}


RUNTIME_LICENSES = {
    "musl-COPYRIGHT": (
        "https://raw.githubusercontent.com/ifduyue/musl/v1.2.5/COPYRIGHT",
        "f9bc4423732350eb0b3f7ed7e91d530298476f8fec0c6c427a1c04ade22655af",
    ),
    "mimalloc-LICENSE": (
        "https://raw.githubusercontent.com/microsoft/mimalloc/v2.1.9/LICENSE",
        "82ade5d7d9b029044b5fbbc326207fc47c2d44ee4dd71e8a559c36d728217de9",
    ),
    "zstd-LICENSE": (
        "https://raw.githubusercontent.com/facebook/zstd/v1.5.7/LICENSE",
        "7055266497633c9025b777c78eb7235af13922117480ed5c674677adc381c9d8",
    ),
    "zlib-LICENSE": (
        "https://raw.githubusercontent.com/madler/zlib/v1.3.1/LICENSE",
        "845efc77857d485d91fb3e0b884aaa929368c717ae8186b66fe1ed2495753243",
    ),
}


def download(source, path):
    url, sha256 = source
    with urlopen(url, timeout=60) as response, path.open("xb") as file:
        shutil.copyfileobj(response, file)
    with path.open("rb") as file:
        if hashlib.file_digest(file, "sha256").hexdigest() != sha256:
            raise ValueError(f"SHA-256 mismatch for {url}")


def package(staged, output):
    with tempfile.TemporaryDirectory(prefix="manager-appimage-", dir=output.parent) as directory:
        work = Path(directory)
        app = work / "ShinkiEMU.AppDir"
        payload = app / "usr/bin"
        shutil.copytree(staged, payload)
        (payload / "shinki-emu-manager").chmod(0o755)
        shutil.copyfile(payload / "share/applications/shinkiemu.desktop", app / "shinkiemu.desktop")
        shutil.copyfile(payload / "share/icons/hicolor/256x256/apps/shinkiemu.png", app / "shinkiemu.png")
        launcher = app / "AppRun"
        launcher.write_text(
            '#!/bin/sh\n'
            'appdir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd) || exit 1\n'
            'export LD_LIBRARY_PATH="$appdir/usr/bin${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"\n'
            'exec "$appdir/usr/bin/shinki-emu-manager" "$@"\n',
            encoding="utf-8",
        )
        launcher.chmod(0o755)

        notices = payload / "licenses/appimage"
        notices.mkdir(parents=True)
        for name, source in (SOURCES | RUNTIME_LICENSES).items():
            download(source, notices / name)
        notices.joinpath("README.txt").write_text(
            "The AppImage Type 2 runtime is built from AppImage/type2-runtime commit\n"
            "dd6cebedcbddde9c82f89b011e8e1d40b6e43868, released as 20251108.\n"
            "The source archives contain the licenses, runtime build recipe and libfuse patch.\n"
            "The recipe uses Alpine 3.21 musl, zlib, zstd and mimalloc packages.\n"
            "Alpine package recipes and sources: https://gitlab.alpinelinux.org/alpine/aports/-/tree/3.21-stable\n"
            "The runtime and Manager are separate executables. To replace the runtime,\n"
            "build a compatible Type 2 runtime from the sources, extract the SquashFS\n"
            "payload starting at the byte offset reported by --appimage-offset, then\n"
            "concatenate the rebuilt runtime and the payload into a new executable file.\n",
            encoding="utf-8",
        )
        tool, runtime = work / "appimagetool.AppImage", work / "runtime"
        download(TOOL, tool)
        download(RUNTIME, runtime)
        tool.chmod(0o755)
        image = work / output.name
        env = {**os.environ, "ARCH": "x86_64", "APPIMAGE_EXTRACT_AND_RUN": "1"}
        subprocess.run(
            [tool, "--no-appstream", "--runtime-file", runtime, app, image],
            env=env,
            check=True,
        )
        with image.open("rb") as file:
            header = file.read(20)
        if header[:6] != b"\x7fELF\x02\x01" or header[8:11] != b"AI\x02" or header[18:20] != b"\x3e\x00":
            raise ValueError("expected an x86_64 type-2 AppImage")
        image.chmod(0o755)
        image.rename(output)


if __name__ == "__main__":
    _, staged, output = sys.argv
    package(Path(staged).resolve(strict=True), Path(output).absolute())
