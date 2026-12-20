"""在独立源码中编译后台页面指南，验证缓存后的两种交付模式。"""
import os
from pathlib import Path
import subprocess
import sys


def customize(root, component=False):
    assert root.is_relative_to(Path.cwd() / 'target/tmp') and root.name == 'admin-page-host'
    section = (root / 'docs/zh-Hans/packages/admin.md').read_text().split('{#pages}', 1)[1]
    page = section.split('```rust\n', 1)[1].split('```', 1)[0]
    if component:
        block = next(text for text in section.split('`') if text.startswith('Block::Component {'))
        page = page.replace('vec![Block::Details', f'vec![{block}, Block::Details')
        module = section.split('```js\n', 1)[1].split('```', 1)[0]
        (root / 'public/admin-components.js').write_text(module)
    theme = next(text for text in section.split('`') if text.startswith('values.insert("admin"'))
    with (root / 'app/briefing.rs').open('x') as source:
        source.write(page)
    with (root / 'app/mod.rs').open('a') as modules:
        modules.write('\nmod briefing;\n')
    config = root / 'config/mod.rs'
    source = config.read_text()
    assert source.count('    Ok(values)') == 1
    config.write_text(source.replace('    Ok(values)', f'    {theme}\n    Ok(values)'))


def run():
    root = Path(__file__).resolve().parents[2]
    customize(root)
    binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / ('main.exe' if os.name == 'nt' else 'main')
    for feature in ['admin', 'admin-api']:
        subprocess.run(['cargo', 'build', '-q', '--locked', '-p', 'openrust', '--features', feature],
                       cwd=root, check=True)
        command = [sys.executable, '-B', root / 'tests/admin/install.py', '--binary', binary, '--page']
        if feature == 'admin-api':
            command.append('--api-only')
        subprocess.run(command, check=True)


if __name__ == '__main__':
    run()
