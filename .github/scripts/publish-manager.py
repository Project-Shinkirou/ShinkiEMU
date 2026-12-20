#!/usr/bin/env python3
"""Publish the verified Manager binaries from an existing tag."""
from hashlib import file_digest
import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import quote

PLATFORMS = {
    'x86_64-pc-windows-msvc': 'windows-x86_64.zip',
    'x86_64-unknown-linux-gnu': 'linux-x86_64.AppImage',
    'aarch64-linux-android': 'android-universal.apk',
    'aarch64-apple-ios': 'ios-aarch64-device-sideload.ipa',
    'aarch64-unknown-linux-ohos': 'ohos-aarch64-debug-test-signed.hap',
}
MAC_TARGETS = {'x86_64-apple-darwin', 'aarch64-apple-darwin'}


def package_paths(root, dmg, plan):
    version, commit = plan['version'], plan['source_commit']
    expected = PLATFORMS.keys() | MAC_TARGETS
    if plan['release_scope'] == 'no-ios':
        expected -= {'aarch64-apple-ios'}
    if set(plan['targets']) != expected:
        raise ValueError('Manager release platform set changed')
    prefix = f'ShinkiEMU-Manager-{version}-'
    if dmg.name != prefix + 'macos-universal.dmg' or not dmg.is_file():
        raise ValueError('Universal DMG is missing or misnamed')
    paths = [dmg]
    for target, suffix in PLATFORMS.items():
        if target not in expected:
            continue
        row = root / target
        record = json.loads((row / 'release.json').read_bytes())
        filename = prefix + suffix
        path = row / filename
        if (record['source_commit'], record['version'], record['target'], record['archive']['name']) != (
            commit, version, target, filename
        ):
            raise ValueError(f'wrong prepared archive: {target}')
        if record['bundled_cores'] != plan['bundled_cores']:
            raise ValueError(f'wrong bundled core selection: {target}')
        if asset_record(path) != {'size': record['archive']['size'], 'digest': 'sha256:' + record['archive']['sha256']}:
            raise ValueError(f'archive differs from its receipt: {filename}')
        paths.append(path)
    return paths



def asset_record(path):
    with path.open('rb') as stream:
        return {'size': path.stat().st_size, 'digest': 'sha256:' + file_digest(stream, 'sha256').hexdigest()}


def gh(*args, body=None):
    return subprocess.check_output(['gh', *args], input=None if body is None else json.dumps(body).encode())


def api(path, body=None, method='POST'):
    return json.loads(gh('api', path, *(() if body is None else ('--method', method, '--input', '-')), body=body))


def publish(repo, plan, paths):
    tag, commit = plan['release_tag'], plan['source_commit']
    if repo != 'Project-Shinkirou/ShinkiEMU':
        raise ValueError('automatic publication is only for the Manager owner')
    expected = {p.name: asset_record(p) for p in paths}
    base = f'repos/{repo}'
    def check_tag():
        if api(f'{base}/commits/{quote(tag, safe="")}')['sha'] != commit:
            raise ValueError('remote tag no longer points to the verified commit')
    check_tag()
    name = f'ShinkiEMU Manager {plan["version"]}'
    ios = ('- iOS: re-sign the app and its Frameworks with your own identity and profile before sideloading.'
           if 'aarch64-apple-ios' in plan['targets'] else '- iOS: no build in this release.')
    core_notes = ('\n- The signed iOS/OpenHarmony packages ship without native cores.'
                  if plan['bundled_cores'] == 'none' else '')
    notes_path = Path(f"docs/en/releases/manager-{plan['version']}.md")
    release_notes = f'\n\n[Release notes](https://github.com/{repo}/blob/{commit}/{notes_path}).' if notes_path.is_file() else ''
    notes = f'''[Source at the tagged Manager commit](https://github.com/{repo}/tree/{commit}).{release_notes}

- Linux: x86_64 AppImage. Mark it executable before launching.
- macOS: Universal DMG, ad hoc signed, not notarized.
- Android 9+ (API 28): back up before replacing an installation signed with the old key; it cannot be upgraded in place.
{ios}
- OpenHarmony: experimental HAP signed with the SDK test PKI.{core_notes}
'''
    pages = gh('api', '--paginate', '--slurp', f'{base}/releases?per_page=100')
    releases = [r for page in json.loads(pages) for r in page if r['tag_name'] == tag]
    if len(releases) > 1 or any(not r['draft'] or r['target_commitish'] != commit for r in releases):
        raise ValueError('refusing to alter an existing public release or a different draft')
    draft = releases[0] if releases else api(f'{base}/releases', {
        'tag_name': tag, 'target_commitish': commit, 'name': name, 'body': notes,
        'draft': True, 'prerelease': plan['prerelease'],
    })
    endpoint = f'{base}/releases/{draft["id"]}'
    def assets():
        return {a['name']: {'size': a['size'], 'digest': a['digest']} for a in api(endpoint + '/assets?per_page=100')}
    existing = assets()
    if existing.keys() - expected.keys():
        raise ValueError('draft contains unexpected attachments')
    for path in paths:
        if existing.get(path.name) != expected[path.name]:
            gh('release', 'upload', tag, str(path), '--repo', repo, '--clobber')
    if assets() != expected:
        raise ValueError('GitHub assets do not match the verified binary set')
    check_tag()
    release = api(endpoint, {'draft': False, 'body': notes, 'prerelease': plan['prerelease']}, 'PATCH')
    print(release['html_url'])


if __name__ == '__main__':
    _, repo, expected_tag, plan_file, root, dmg = sys.argv
    plan = json.loads(Path(plan_file).read_bytes())
    if plan['release_tag'] != expected_tag or plan['release_scope'] not in {'all', 'no-ios'} or plan['component'] != 'manager':
        raise ValueError('release plan does not match the event tag')
    paths = package_paths(Path(root), Path(dmg), plan)
    from web_release import verify
    paths.extend(verify(Path("bundle"), plan["source_commit"], expected_tag))
    publish(repo, plan, paths)
