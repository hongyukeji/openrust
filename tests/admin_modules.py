"""在隔离宿主验证模块命令、模块迁移范围和生成器写入位置。"""
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import tomllib


def run(root, binary):
    for file in ['Cargo.toml', 'Cargo.lock', *(f'modules/{m}/Cargo.toml' for m in ['admin', 'blog', 'forum'])]:
        (root / file).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(file, root / file)
    db = root / 'app.sqlite'
    db.touch()
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a' * 32,
               DB_CONNECTION='sqlite', DB_DATABASE=str(db), DB_URL='', DATABASE_URL='',
               CACHE_STORE='file', SESSION_DRIVER='file', QUEUE_CONNECTION='sync')

    def call(*args, fail=False):
        proc = subprocess.run([binary, 'artisan', *args], env=env, cwd=root, capture_output=True,
                              text=True, timeout=30)
        assert (proc.returncode != 0) == fail, (args, proc.stdout, proc.stderr)
        return proc.stdout

    manifest = root / 'Cargo.toml'
    initial = manifest.read_bytes()
    for feature in ['admin', 'blog', 'forum']:
        assert feature in call('install:' + feature, '--dry-run')
    assert 'admin-api' in call('install:admin', '--api-only', '--dry-run')
    call('make:module', '../Bad', fail=True)
    call('make:module', 'Default', fail=True)
    call('make:module', 'Admin', fail=True)
    call('module:enable', 'Settings', '--dry-run', fail=True)
    assert manifest.read_bytes() == initial
    call('make:module', 'Shop')
    updated = manifest.read_bytes()
    assert tomllib.loads(updated.decode())['features']['shop'] == ['admin-api', 'dep:module-shop']
    assert 'shop' in call('module:list')
    for action in ['install', 'enable', 'disable']:
        assert 'shop' in call('module:' + action, 'Shop', '--dry-run')
    call('make:module', 'Shop', fail=True)
    assert manifest.read_bytes() == updated
    call('make:model', 'Product', '--module=Shop')
    call('make:controller', 'ProductController', '--module=Shop')
    src = root / 'modules/shop/src'
    assert (src / 'models/product.rs').is_file()
    assert (src / 'http/controllers/product_controller.rs').is_file()
    assert not (root / 'app').exists()
    call('module:migrate', 'Shop', fail=True)
    call('module:seed', 'Blog', '--force', fail=True)
    call('module:migrate', 'Blog', '--force')
    with sqlite3.connect(db) as connection:
        tables = {row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        assert 'blog_articles' in tables and not tables.intersection({'admin_roles', 'users', 'forum_topics'}), tables
    call('module:migrate', 'Forum', '--force')
    call('module:migrate', 'Blog', '--force')
    if '--compile' in sys.argv:
        revision = os.environ.get('ADMIN_UPGRADE_TARGET', 'HEAD')
        with subprocess.Popen(['git', 'archive', revision, '.', ':(exclude)Cargo.toml'], stdout=subprocess.PIPE) as archive:
            with tarfile.open(fileobj=archive.stdout, mode='r|') as snapshot:
                snapshot.extractall(root, filter='data')
            assert archive.wait() == 0
        assert manifest.read_bytes() == updated
        with (src / 'lib.rs').open('a') as lib:
            lib.write('''
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
#[openrust::database::seeder(default)]
async fn seed_shop() -> openrust::support::ProviderResult {
    openrust::support::facades::Db::connection(None)?
        .statement("CREATE TABLE shop_marker (id INTEGER)", &[]).await?;
    Ok(())
}
''')
        build = ['cargo', 'build', '-q', '--offline', '-p', 'openrust', '--features', 'shop']
        subprocess.run(build, cwd=root, check=True)
        binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / binary.name
        call('module:seed', 'Shop', '--force')
        with sqlite3.connect(db) as connection:
            connection.execute('SELECT id FROM shop_marker')
        call('make:admin-resource', 'Product', '--module=Shop')
        assert (src / 'admin/resources/product_resource.rs').is_file()
        subprocess.run([*build, '--locked'], cwd=root, check=True)
        assert '/products' in call('admin:openapi')
    print('Admin modules PASS')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as folder:
        run(Path(folder).resolve(), Path(sys.argv[1]).resolve())
