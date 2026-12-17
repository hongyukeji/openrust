"""在干净的隔离源码里编译设置指南示例，再验证独立制品。"""
import os
from pathlib import Path
import subprocess
import sys


def run():
    root = Path(__file__).resolve().parents[1]
    assert root.is_relative_to(Path.cwd() / 'target/tmp') and root.name == 'admin-settings-host'
    docs = root / 'docs/zh-Hans/packages'
    model = (docs / 'settings.md').read_text().split('```rust\n', 1)[1].split('```', 1)[0]
    page = (docs / 'admin.md').read_text().split('{#settings}', 1)[1].split('```rust\n', 1)[1].split('```', 1)[0]
    app = root / 'app'
    with (app / 'settings.rs').open('x') as settings:
        settings.write(model + '\n' + page)
    with (app / 'mod.rs').open('a') as modules:
        modules.write('\npub(crate) mod settings;\n')
    provider = app / 'providers/app_service_provider.rs'
    source = provider.read_text()
    provider.write_text(source[:source.index('    fn boot(')] + '''    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            openrust_settings::SettingsServiceProvider::register_settings::<crate::app::settings::SiteSettings>(app).await
        })
    }
}
''')
    binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / ('main.exe' if os.name == 'nt' else 'main')
    for feature in ['admin', 'admin-api']:
        subprocess.run(['cargo', 'build', '-q', '--locked', '-p', 'openrust', '--features', feature + ',settings,activitylog'],
                       cwd=root, check=True)
        cmd = [sys.executable, '-B', root / 'tests/admin_install.py', '--binary', binary, '--site-settings', '--activitylog']
        if feature == 'admin-api':
            cmd.append('--api-only')
        subprocess.run(cmd, check=True)


if __name__ == '__main__':
    run()
