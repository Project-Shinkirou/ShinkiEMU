"""Offline tests for the one-off native recovery. No GitHub writes."""
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('publisher', Path(__file__).with_name('publish-manager.py'))
publisher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publisher)


class RecoveryTests(unittest.TestCase):
    def setUp(self):
        owner = {'full_name': publisher.RECOVERY_REPO}
        self.run_data = dict(repository=owner, head_repository=owner, path='.github/workflows/release.yml',
                             event='push', head_branch='1.0.0', head_sha=publisher.RECOVERY_SHA,
                             status='completed', conclusion='failure')
        self.jobs = [dict(name=name, conclusion=status) for name, status in (
            ('select', 'success'), ('dmg', 'success'), ('web / package', 'failure'), ('publish', 'skipped'))]
        names = ['manager-macos-dmg']
        for t in publisher.PLATFORMS.keys() | publisher.MAC_TARGETS:
            mobile = t in ('aarch64-linux-android', 'aarch64-apple-ios', 'aarch64-unknown-linux-ohos')
            job = f'mobile (bundle.zip, {t}, runner)' if mobile else f'build ({t}, manager, runner)'
            self.jobs.append(dict(name=job, conclusion='success'))
            names.append('release-files-manager@' + t)
        self.artifacts = [dict(id=i, name=n, expired=False, size_in_bytes=123, digest='sha256:' + 'a'*64,
                               workflow_run=dict(id=publisher.RECOVERY_RUN, head_sha=publisher.RECOVERY_SHA))
                          for i, n in enumerate(names, 1)]
        self.plan = dict(component='manager', version='1.0.0', release_tag='1.0.0', release_scope='all',
                         source_commit=publisher.RECOVERY_SHA, bundled_cores='none', prerelease=False)

    def check_run(self):
        calls = [self.run_data, dict(total_count=len(self.jobs), jobs=self.jobs),
                 dict(total_count=len(self.artifacts), artifacts=self.artifacts)]
        with patch.object(publisher, 'api', side_effect=calls):
            return publisher.recovery_inputs(publisher.RECOVERY_REPO)

    def test_complete_native_set(self):
        self.assertEqual(self.check_run(), '1,2,3,4,5,6,7,8')

    def test_incomplete_or_wrong_run(self):
        for field, value in [('head_sha', 'b'*40), ('head_branch', 'main'), ('event', 'workflow_dispatch'),
                             ('status', 'in_progress'), ('conclusion', 'success')]:
            with self.subTest(field=field), patch.dict(self.run_data, {field: value}), self.assertRaises(ValueError):
                self.check_run()

    def test_unsuccessful_native_jobs(self):
        for job in self.jobs:
            with (self.subTest(job=job['name']), patch.dict(job, conclusion='cancelled'),
                  self.assertRaises(ValueError)):
                self.check_run()

    def test_wrong_artifact(self):
        for change in [dict(expired=True), dict(size_in_bytes=0), dict(name='manager-web'), dict(digest=None),
                       dict(workflow_run=dict(id=1, head_sha=publisher.RECOVERY_SHA))]:
            with self.subTest(change=change), patch.dict(self.artifacts[0], change), self.assertRaises(ValueError):
                self.check_run()
        self.artifacts.pop()
        with self.assertRaises(ValueError):
            self.check_run()

    def test_recovery_cannot_skip_web_for_another_plan(self):
        for field, value in [('version', '1.0.1'), ('source_commit', 'b'*40), ('release_scope', 'no-ios'),
                             ('bundled_cores', 'configured'), ('prerelease', True)]:
            with self.subTest(field=field), patch.dict(self.plan, {field: value}), self.assertRaises(ValueError):
                publisher.release_paths(self.plan, '1.0.0', None, None, True)

    def test_web_check_remains_the_default(self):
        with patch.object(publisher, 'package_paths', return_value=['native']), patch('web_release.verify') as web:
            web.return_value = ['web']
            self.assertEqual(publisher.release_paths(self.plan, '1.0.0', None, None, True), ['native'])
            web.assert_not_called()
            self.assertEqual(publisher.release_paths(self.plan, '1.0.0', None, None, False), ['native', 'web'])
            web.assert_called_once_with(Path('bundle'), publisher.RECOVERY_SHA, '1.0.0')


if __name__ == '__main__':
    unittest.main()
