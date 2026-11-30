#!/usr/bin/env python3
"""Combine the two verified Manager app archives into a signed Universal DMG."""
from hashlib import file_digest
import json
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory


def run(*args):
    return subprocess.check_output(args)


def sha256(path):
    with path.open('rb') as stream:
        return file_digest(stream, 'sha256').hexdigest()


def files(app):
    paths = {}
    for path in app.rglob('*'):
        relative = path.relative_to(app)
        if '_CodeSignature' in relative.parts:
            continue
        if path.is_symlink():
            raise ValueError(f'unexpected app symlink: {relative}')
        if path.is_file():
            paths[relative] = path
    return paths


def unpack(root, target, version, commit, directory):
    row = root / target
    meta = json.loads((row / 'release.json').read_bytes())
    if (meta['component'], meta['version'], meta['target'], meta['source_commit']) != (
        'manager', version, target, commit
    ):
        raise ValueError(f'wrong release receipt: {target}')
    record = meta['archive']
    archive = row / record['name']
    if archive.parent != row or archive.stat().st_size != record['size'] or sha256(archive) != record['sha256']:
        raise ValueError(f'wrong app archive: {target}')
    run('ditto', '-x', '-k', archive, directory)
    app, = directory.glob('*.app')
    run('codesign', '--verify', '--deep', '--strict', app)
    return app


def make_dmg(root, version, commit, output):
    if output.exists():
        raise FileExistsError(output)
    with TemporaryDirectory() as work:
        work = Path(work)
        staging = work / 'image'
        intel = unpack(root, 'x86_64-apple-darwin', version, commit, staging)
        arm = unpack(root, 'aarch64-apple-darwin', version, commit, work / 'arm')
        left, right = files(intel), files(arm)
        if left.keys() != right.keys():
            raise ValueError(f'app bundles disagree: {sorted(left.keys() ^ right.keys())}')
        info = plistlib.loads(left[Path('Contents/Info.plist')].read_bytes())
        executable = Path('Contents/MacOS') / info['CFBundleExecutable']
        rust = Path('Contents/Resources/licenses/rust-licenses.html')
        for relative, path in left.items():
            if relative == executable:
                if run('lipo', '-archs', path).split() != [b'x86_64'] or run('lipo', '-archs', right[relative]).split() != [b'arm64']:
                    raise ValueError('expected separate Intel and ARM64 inputs')
                combined = work / 'universal-executable'
                run('lipo', '-create', path, right[relative], '-output', combined)
                shutil.copymode(path, combined)
                shutil.move(combined, path)
            elif relative == rust:
                shutil.copyfile(right[relative], path.with_name('rust-licenses-aarch64.html'))
            elif sha256(path) != sha256(right[relative]):
                raise ValueError(f'app resource differs between architectures: {relative}')
        if rust not in left or executable not in left:
            raise ValueError('app is missing executable or license notices')
        (staging / 'Applications').symlink_to('/Applications')
        run('codesign', '--force', '--sign', '-', intel)
        run('codesign', '--verify', '--deep', '--strict', intel)
        if set(run('lipo', '-archs', intel / executable).split()) != {b'x86_64', b'arm64'}:
            raise ValueError('Universal binary is missing a slice')
        if version not in run(intel / executable, '--version').decode().split():
            raise ValueError('unexpected Manager executable version')
        run('hdiutil', 'create', '-volname', 'ShinkiEMU', '-srcfolder', staging, '-format', 'UDZO', output)
        run('hdiutil', 'verify', output)
        mount = work / 'mounted'
        mount.mkdir()
        run('hdiutil', 'attach', '-readonly', '-nobrowse', '-mountpoint', mount, output)
        try:
            if (mount / 'Applications').readlink() != Path('/Applications'):
                raise ValueError('disk image is missing the Applications link')
            run('codesign', '--verify', '--deep', '--strict', mount / intel.name)
        finally:
            run('hdiutil', 'detach', mount)


if __name__ == '__main__':
    _, staging_root, version, commit, output = sys.argv
    make_dmg(Path(staging_root), version, commit, Path(output).resolve())
