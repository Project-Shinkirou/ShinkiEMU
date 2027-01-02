#!/usr/bin/env python3
"""Open one reviewed private input ZIP for the tagged Manager build."""

import argparse
from hashlib import file_digest
import json
from pathlib import Path
import re
import shutil
import stat
from zipfile import ZipFile

TARGETS = {
    'aarch64-linux-android': 'android-universal.zip',
    'aarch64-apple-ios': 'ios-arm64-device.zip',
    'aarch64-unknown-linux-ohos': 'ohos-arm64.zip',
}
MAX_FILE = 2 * 1024**3
MAX_EXTRACTED = 4 * 1024**3
MAX_ENTRIES = 8192
MAX_JSON = 64 * 1024
RESERVED = {'CON', 'PRN', 'AUX', 'NUL', *{f'{p}{i}' for p in ('COM', 'LPT') for i in range(1, 10)}}


def bounded_json(path):
    with path.open('rb') as stream:
        data = stream.read(MAX_JSON + 1)
    if len(data) > MAX_JSON:
        raise ValueError(f'oversized input manifest: {path.name}')
    return json.loads(data)


def manifest(store, tag, commit, target, scope, bundled_cores):
    data = bounded_json(store / 'mobile-inputs.json')
    if set(data) != {'tag', 'source_commit', 'targets', 'android_version_code'} or (data['tag'], data['source_commit']) != (tag, commit):
        raise ValueError('private input manifest describes a different tag or source commit')
    if bundled_cores == 'none':
        expected = {'aarch64-linux-android'}
    else:
        expected = TARGETS.keys() - ({'aarch64-apple-ios'} if scope == 'no-ios' else set())
    if not re.fullmatch(r'[a-f0-9]{40}', commit) or set(data['targets']) != expected or target not in expected:
        raise ValueError('private input manifest does not match the selected mobile targets')
    record = data['targets'][target]
    if (set(record) != {'size', 'sha256'} or type(record['size']) is not int or not 0 < record['size'] < MAX_FILE
            or not re.fullmatch(r'[a-f0-9]{64}', record['sha256'])):
        raise ValueError(f'malformed bundle receipt: {target}')
    code = data['android_version_code']
    if type(code) is not int or not 0 < code <= 2**31 - 1:
        raise ValueError('invalid Android versionCode in input manifest')
    return record, code


def allowed_members(archive):
    members = archive.infolist()
    if not members or len(members) > MAX_ENTRIES or sum(m.file_size for m in members) > MAX_EXTRACTED:
        raise ValueError('private input ZIP exceeds extraction limits')
    result = []
    paths = set()
    files = set()
    prefixes = set()
    for member in members:
        n = member.orig_filename
        relative = n.removesuffix('/')
        parts = relative.split('/')
        if (len(n) > 240 or '\x00' in n or any(not re.fullmatch(r'[a-zA-Z0-9_+.@ -]+', p) or p.startswith(' ')
                or p.endswith((' ', '.')) or p.split('.')[0].upper() in RESERVED for p in parts)):
            raise ValueError(f'invalid input ZIP path: {n!r}')
        if relative != 'input-lock.json' and parts[0] != 'inputs':
            raise ValueError(f'unexpected input ZIP path: {n}')
        mode = stat.S_IFMT(member.external_attr >> 16)
        valid_mode = stat.S_IFDIR if member.is_dir() else stat.S_IFREG
        if mode not in (0, valid_mode) or member.flag_bits & 1:
            raise ValueError(f'non-regular or encrypted input ZIP path: {n}')
        key = relative.lower()
        parents = {'/'.join(parts[:i]).lower() for i in range(1, len(parts))}
        if key in paths or parents & files or (not member.is_dir() and key in prefixes):
            raise ValueError(f'conflicting input ZIP path: {n}')
        paths.add(key)
        prefixes.update(parents)
        if not member.is_dir():
            files.add(key)
            result.append((member, parts))
    if 'input-lock.json' not in files or 'inputs' not in prefixes:
        raise ValueError('private input ZIP must contain inputs/ and input-lock.json')
    return result


def install(store, tag, commit, target, scope, bundled_cores, output, env_file):
    record, code = manifest(store, tag, commit, target, scope, bundled_cores)
    bundle = store / TARGETS[target]
    if bundle.stat().st_size != record['size']:
        raise ValueError(f'wrong input bundle size for {target}; fetch its exact Git LFS object')
    with bundle.open('rb') as stream:
        if file_digest(stream, 'sha256').hexdigest() != record['sha256']:
            raise ValueError(f'wrong input bundle SHA-256 for {target}')
    with ZipFile(bundle) as archive:
        members = allowed_members(archive)
        output.mkdir()
        try:
            for member, parts in members:
                path = output.joinpath(*parts)
                path.parent.mkdir(parents=True, exist_ok=True)
                with archive.open(member) as source, path.open('xb') as destination:
                    shutil.copyfileobj(source, destination, 1024**2)
            lock = bounded_json(output / 'input-lock.json')
            if lock.get('schema') != 'shinki.emu.core-input-lock.v1' or not lock.get('receipts'):
                raise ValueError('missing reviewed core input receipts')
        except BaseException:
            shutil.rmtree(output)
            raise
    effective = output.resolve()
    values = {
        'SHINKI_EMU_CORE_INPUTS': str(effective / 'inputs'),
        'SHINKI_EMU_CORE_INPUT_LOCK': str(effective / 'input-lock.json'),
    }
    if target == 'aarch64-linux-android':
        values['SHINKI_EMU_ANDROID_VERSION_CODE'] = code
    with env_file.open('a', encoding='utf-8', newline='\n') as env:
        for key, value in values.items():
            env.write(f'{key}={value}\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundled-cores', choices=('configured', 'none'), default='configured')
    parser.add_argument('--android-version-code', type=int)
    parser.add_argument('--store', type=Path, required=True)
    parser.add_argument('--tag', required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--target', choices=TARGETS, required=True)
    parser.add_argument('--scope', choices=('all', 'no-ios'), default='all')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--env', type=Path, required=True)
    args = parser.parse_args()
    install(args.store, args.tag, args.commit, args.target, args.scope, args.bundled_cores, args.output, args.env)
    if args.android_version_code is not None:
        if args.target != 'aarch64-linux-android' or not 91 <= args.android_version_code <= 2**31 - 1:
            raise SystemExit('nightly Android versionCode override is invalid')
        with args.env.open('a', encoding='utf-8', newline='\n') as env:
            env.write(f'SHINKI_EMU_ANDROID_VERSION_CODE={args.android_version_code}\n')
