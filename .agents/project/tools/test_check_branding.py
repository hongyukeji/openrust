"""只在临时目录内构造正反例，不修改实际裁决清单。"""
from pathlib import Path
import tempfile
import unittest

from check_branding import INDEX, approvals, check, check_sources, root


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


class SourceIndexTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.package = Path(folder.name).resolve()
        self.files = {INDEX, 'LICENSE.md', 'src/demo.rs'}
        self.source = self.package / 'src/demo.rs'
        self.source.parent.mkdir()
        self.source.write_text('// 上游来源及许可见 ../THIRD_PARTY_NOTICES.md。\n', encoding='utf-8')
        self.license = self.package / 'LICENSE.md'
        self.license.write_bytes((root / 'tests/upstream/LICENSE.md').read_bytes())
        self.index = self.package / INDEX
        self.row = '| [`src/demo.rs`](src/demo.rs) | `7837d40d8` | 示例 | [MIT](LICENSE.md) |'
        self.document = (
            '- [`7837d40d8`](https://github.com/laravel/rust-framework/tree/'
            '7837d40d8508957fd0e48a25d0087c851095fcc9) v0.1.3\n' + self.row + '\n'
        )
        self.index.write_text(self.document, encoding='utf-8')

    def test_complete_index_and_package_contents(self):
        self.assertEqual(check_sources(self.package, self.files), [])
        for missing in self.files:
            with self.subTest(missing=missing):
                self.assertTrue(check_sources(self.package, self.files - {missing}))

    def test_license_must_exist_and_be_complete(self):
        self.license.write_text('Copyright (c) Laravel Holdings Inc.', encoding='utf-8')
        self.assertTrue(check_sources(self.package, self.files))
        self.license.unlink()
        self.assertTrue(check_sources(self.package, self.files))

    def test_sources_must_point_back_to_their_index(self):
        for text in ['', '// 上游来源及许可见 ../../THIRD_PARTY_NOTICES.md。', '// 许可见 LICENSE-UPSTREAM.md。']:
            with self.subTest(text=text):
                self.source.write_text(text, encoding='utf-8')
                self.assertTrue(check_sources(self.package, self.files))

    def test_bad_commit_duplicate_row_and_invalid_links(self):
        for change in [
            self.row.replace('7837d40d8', 'deadbeef'),
            self.row + '\n' + self.row,
            self.row.replace('(src/demo.rs)', '(src/not_here.rs)'),
            self.row.replace('LICENSE.md', '../LICENSE.md'),
        ]:
            with self.subTest(change=change):
                self.index.write_text(self.document.replace(self.row, change), encoding='utf-8')
                self.assertTrue(check_sources(self.package, self.files))

    def test_direct_reference_must_resolve_inside_the_package(self):
        extra = self.source.parent / 'other.rs'
        extra.write_text('// 许可证见 LICENSE-UPSTREAM.md。', encoding='utf-8')
        files = self.files | {'src/other.rs', 'src/LICENSE-UPSTREAM.md'}
        self.assertTrue(check_sources(self.package, files))
        (extra.parent / 'LICENSE-UPSTREAM.md').write_bytes(self.license.read_bytes())
        self.assertEqual(check_sources(self.package, files), [])

    def test_index_cannot_omit_an_attributed_source(self):
        (self.source.parent / 'other.rs').write_bytes(self.source.read_bytes())
        self.assertTrue(check_sources(self.package, self.files | {'src/other.rs'}))


if __name__ == '__main__':
    unittest.main()
