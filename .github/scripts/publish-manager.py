#!/usr/bin/env python3
"""Publish the verified Manager binaries from an existing tag."""
from hashlib import file_digest
import json
from pathlib import Path
import re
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
RECOVERY_REPO = 'Project-Shinkirou/ShinkiEMU'
RECOVERY_TAG = '1.0.0'
RECOVERY_SHA = '6272bd60205a3a410e6736b4d0fb4678376e1c5c'
RECOVERY_RUN = 53117910090


def recovery_inputs(repo):
    """Accept only the original release run with a complete native matrix."""
    if repo != RECOVERY_REPO:
        raise ValueError('wrong recovery repository')
    base = f'repos/{repo}/actions/runs/{RECOVERY_RUN}'
    run = api(base)
    if (run['repository']['full_name'], run['head_repository']['full_name'],
        run['path'], run['event'], run['head_branch'], run['head_sha'],
        run['status'], run['conclusion']) != (
            repo, repo, '.github/workflows/release.yml', 'push', RECOVERY_TAG, RECOVERY_SHA,
            'completed', 'failure'):
        raise ValueError('unexpected original release run')
    jobs = api(base + '/jobs?per_page=100')
    if jobs['total_count'] != len(jobs['jobs']):
        raise ValueError('incomplete release job list')
    states = {job['name']: job['conclusion'] for job in jobs['jobs']}
    if (len(states) != len(jobs['jobs']) or states.get('web / package') != 'failure'
            or states.get('publish') != 'skipped'
            or any(states.get(job) != 'success' for job in ('select', 'dmg'))):
        raise ValueError('unexpected release job state')
    targets = PLATFORMS.keys() | MAC_TARGETS
    for target in targets:
        prefix = 'mobile (' if target.startswith('aarch64-') and target not in MAC_TARGETS else 'build ('
        matches = [state for name, state in states.items()
                   if name.startswith(prefix) and target in name[len(prefix):-1].split(', ')]
        if matches != ['success']:
            raise ValueError(f'expected a successful build for {target}')
    items = api(base + '/artifacts?per_page=100')
    required = {'release-files-manager@' + t for t in targets} | {'manager-macos-dmg'}
    if (items['total_count'] != len(items['artifacts']) or len(items['artifacts']) != len(required)
            or {a['name'] for a in items['artifacts']} != required):
        raise ValueError('incomplete or unexpected native artifact set')
    for a in items['artifacts']:
        if (a['expired'] or a['size_in_bytes'] <= 0
                or a['workflow_run']['head_sha'] != RECOVERY_SHA
                or a['workflow_run']['id'] != RECOVERY_RUN
                or not re.fullmatch(r'sha256:[0-9a-f]{64}', a['digest'] or '')):
            raise ValueError(f'invalid recovery artifact: {a["name"]}')
    return ','.join(str(a['id']) for a in items['artifacts'])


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


def publish(repo, plan, paths, *, native_recovery=False):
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
- OpenHarmony: HAP signed with the SDK test PKI.{core_notes}
'''
    if native_recovery:
        notes += '\nThis release contains the native Manager packages only. The Web build is not included.\n'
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


def release_paths(plan, expected_tag, root, dmg, native_recovery):
    if plan['release_tag'] != expected_tag or plan['release_scope'] not in {'all', 'no-ios'} or plan['component'] != 'manager':
        raise ValueError('release plan does not match the event tag')
    if native_recovery and (expected_tag, plan['version'], plan['source_commit'], plan['release_scope'],
                            plan['bundled_cores'], plan['prerelease']) != (
            RECOVERY_TAG, RECOVERY_TAG, RECOVERY_SHA, 'all', 'none', False):
        raise ValueError('native recovery is limited to the original Manager 1.0.0 release')
    paths = package_paths(root, dmg, plan)
    if not native_recovery:
        from web_release import verify
        paths.extend(verify(Path("bundle"), plan["source_commit"], expected_tag))
    return paths


if __name__ == '__main__':
    if sys.argv[1:2] == ['--recovery-inputs']:
        print(recovery_inputs(sys.argv[2]))
        sys.exit(0)
    native_recovery = sys.argv[1:2] == ['--recover-native-1.0.0']
    repo, expected_tag, plan_file, root, dmg = sys.argv[2 if native_recovery else 1:]
    plan = json.loads(Path(plan_file).read_bytes())
    paths = release_paths(plan, expected_tag, Path(root), Path(dmg), native_recovery)
    if native_recovery:
        recovery_inputs(repo)
    publish(repo, plan, paths, native_recovery=native_recovery)
