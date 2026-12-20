"""只在临时目录内构造正反例，不修改实际裁决清单。"""
import json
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

    def test_source_variants_in_content_and_paths(self):
        for word in ('LaRa-Vel', 'lara_vel', 'L.a.r.a.v.e.l', 'Go Ravel', '拉拉維爾', 'Laravle'):
            with self.subTest(word=word):
                self.assertTrue(self.scan(self.notice + '\n' + word))
                self.assertTrue(self.scan(self.notice, word))
                (self.base / word).unlink()

    def test_documentation_rejects_stale_copy(self):
        name = 'docs/guide.md'
        path = self.base / name
        path.parent.mkdir()
        for phrase in ('框架Composer', '固定 上游 Faker', '固定 助手', '固定 輔助工具',
                       'other the framework App methods', '按 行为', '與 的 JSON', 'Like storage driver,',
                       '没有框架 AI agent 运行时', '沒有框架 AI agent 執行環境',
                       'does not include a framework AI agent runtime',
                       'There is no built-in installer for Valet. Configure any external tools separately.',
                       '当前没有内置的 Valet 安装命令。需要外部工具时，请单独配置。',
                       '目前沒有內建的 Valet 安裝命令。需要外部工具時，請另行設定。'):
            with self.subTest(phrase=phrase):
                path.write_text(phrase, encoding='utf-8')
                self.assertTrue(check(self.base, [name], [])[0])
        path.write_text('框架使用上游 Faker 词表。Use the framework API.', encoding='utf-8')
        self.assertEqual(check(self.base, [name], [])[0], [])

    def test_samples_and_real_identity(self):
        for name in ('tests/search.rs', 'vendor/pkg/stubs/view.stub', 'docs/example.md'):
            with self.subTest(name=name):
                path = self.base / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('row("open_rust framework")', encoding='utf-8')
                self.assertTrue(check(self.base, [name], [])[0])
                path.write_text('APP_NAME=OpenRust\nuse openrust::db;\nrow("Orchid cookbook")', encoding='utf-8')
                self.assertEqual(check(self.base, [name], [])[0], [])

    def test_mail_sample_subjects_in_rust_and_smtp_fixture(self):
        for name, source in (
            ('tests/acceptance/tests/driver_runtime/smtp.rs', 'assert!(subject.contains("OpenRust receipt"));'),
            ('tests/notifications/sample.py', 'assert "OpenRust receipt" in message["Subject"]'),
            ('vendor/pkg/tests/mail.rs', 'let subject = format!("OpenRust payment ({locale})");'),
        ):
            with self.subTest(name=name):
                path = self.base / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(source, encoding='utf-8')
                self.assertEqual(len(check(self.base, [name], [])[0]), 1)
                path.write_text(source.replace('OpenRust receipt', 'Order receipt')
                                    .replace('OpenRust payment', 'Payment confirmation'), encoding='utf-8')
                self.assertEqual(check(self.base, [name], [])[0], [])

    def test_retired_identifiers_are_always_rejected(self):
        cases = json.loads((root / '.agents/project/audits/brand-negative-cases.json').read_text(encoding='utf-8'))
        self.assertTrue(self.scan(self.notice + '\n' + cases['label']))
        self.assertTrue(self.scan(self.notice, cases['filename']))
        with self.assertRaises(ValueError):
            approvals([{'reason': '测试', 'files': {'x': [{'line': cases['exception']}]}}])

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
