"""只在临时目录内构造正反例，不修改实际裁决清单。"""
from pathlib import Path
import tempfile
import unittest

from check_branding import approvals, check


class BrandingTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.base = Path(folder.name)
        self.name = 'LICENSE.laravel'
        self.notice = 'Copyright Laravel'
        self.groups = [{'reason': '版权原文', 'files': {
            self.name: [{'path': True}, {'line': self.notice}],
        }}]

    def scan(self, text, extra=None):
        (self.base / self.name).write_text(text, encoding='utf-8')
        if extra:
            (self.base / extra).touch()
        return check(self.base, [p.name for p in self.base.iterdir()], self.groups)[0]

    def test_indentation_and_line_position_do_not_matter(self):
        self.assertEqual(self.scan('\n   ' + self.notice), [])

    def test_file_name_does_not_approve_unrelated_content(self):
        self.assertTrue(self.scan(self.notice + '\nLaravel'))
        self.assertTrue(self.scan(self.notice + ' Laravel'))

    def test_duplicate_and_missing_notices_fail(self):
        self.assertTrue(self.scan(self.notice + '\n' + self.notice))
        self.assertTrue(self.scan(''))
        self.assertTrue(check(self.base, [], self.groups)[0])

    def test_new_file_requires_its_own_decision(self):
        self.assertTrue(self.scan(self.notice, 'other.lARaVel'))

    def test_retired_identifiers_are_always_rejected(self):
        self.assertTrue(self.scan(self.notice + '\nopenrust-test-artifacts'))
        self.assertTrue(self.scan(self.notice, 'openrust-test-fixture'))
        with self.assertRaises(ValueError):
            approvals([{'reason': '测试', 'files': {'x': [{'line': 'laravel_session laravel_unique_job'}]}}])

    def test_empty_reason_or_duplicate_decision_fails(self):
        with self.assertRaises(ValueError):
            approvals(self.groups * 2)
        self.groups[0]['reason'] = ' '
        with self.assertRaises(ValueError):
            approvals(self.groups)


if __name__ == '__main__':
    unittest.main()
