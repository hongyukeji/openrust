"""从首个支持页面定制的修订或旧业务模块升级独立后台，沿用数据库、会话和应用源码。"""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

from admin_articles import Client
from admin_databases import database, replica
from admin_page import customize


def snapshot(root, revision, *paths):
    with subprocess.Popen(['git', 'archive', revision, *paths], stdout=subprocess.PIPE) as archive:
        with tarfile.open(fileobj=archive.stdout, mode='r|') as source:
            # git archive 使用提交时间。覆盖旧源码时让 Cargo 看见这次写入，避免沿用旧框架。
            source.extractall(root, filter=lambda item, dest: tarfile.data_filter(item, dest).replace(mtime=None))
        assert archive.wait() == 0


def run(tmp):
    assert tmp.is_relative_to(Path.cwd() / 'target/tmp')
    source = tmp / 'admin-page-host'
    source.mkdir()
    deploy = tmp / 'deploy'
    deploy.mkdir()
    params, sql, _ = database('sqlite', deploy)
    env = dict(os.environ, APP_BASE_PATH=str(deploy), APP_ENV='testing', APP_KEY='a' * 32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1', DB_CONNECTION='sqlite', DB_URL='',
               DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file', CACHE_STORE='file',
               QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4', **params)
    binary = deploy / ('main.exe' if os.name == 'nt' else 'main')
    from_module = '--from-module' in sys.argv
    start = '363862bfc' if from_module else 'a431df246'
    target = subprocess.check_output(['git', 'rev-parse', '--verify', os.environ.get('ADMIN_UPGRADE_TARGET', 'HEAD')], text=True).strip()
    print(start, '->', target, flush=True)
    snapshot(source, start)
    customize(source, component=True)
    module = source / 'public/admin-components.js'
    custom = {path: path.read_bytes() for path in [module, source / 'app/briefing.rs',
                                                  source / 'app/mod.rs', source / 'config/mod.rs']}
    previous = source / ('modules/admin' if from_module else 'vendor/openrust-admin')
    asset = previous / 'resources/assets/admin.js'
    original_script = asset.read_bytes()
    (deploy / 'public').mkdir()
    shutil.copy2(module, deploy / 'public')
    menu = {'resource': 'briefing', 'label': '编辑周报', 'group': '内容'}

    def artisan(*args):
        return subprocess.check_output([binary, 'artisan', *args], cwd=deploy, env=env, timeout=45)

    for upgrade in [False, True]:
        if upgrade:
            shutil.rmtree(previous)
            snapshot(source, target, 'Cargo.toml', 'Cargo.lock', 'modules', 'vendor')
            assert not (source / 'modules/admin').exists()
            asset = source / 'vendor/openrust-admin/resources/assets/admin.js'
            assert all(path.read_bytes() == data for path, data in custom.items())
            if not from_module:
                assert asset.read_bytes() != original_script
        # 旧版本模型宏不包含新框架的版本写入接口，使用独立的过程宏构建指纹。
        macro_profile = [] if upgrade or from_module else ['--config', 'profile.dev.package.openrust-routing-macros.opt-level=1']
        subprocess.run(['cargo', 'build', *macro_profile, '-q', '--locked', '-p', 'openrust', '--features', 'admin'],
                       cwd=source, check=True)
        staged = binary.with_suffix('.new')
        shutil.copy2(Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / binary.name, staged)
        staged.replace(binary)
        assert b'briefing' in artisan('route:list')
        if upgrade or from_module:
            packages = artisan('package:discover').split()
            assert packages.count(b'openrust-admin' if upgrade else b'module-admin') == 1
            assert (b'module-admin' if upgrade else b'openrust-admin') not in packages
        artisan('migrate', '--force')
        if from_module:
            records = sql("SELECT id || ':' || batch || ':' || migration FROM migrations WHERE migration LIKE '%admin%' ORDER BY id")
            if upgrade:
                assert records[:len(original_records)] == original_records
                assert len(records) == len({row.split(':', 2)[2] for row in records})
            else:
                assert records
                original_records = records
        if not upgrade:
            sql("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
            sql("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1")
            artisan('admin:user', '1')
        with replica(binary, deploy, env) as port:
            admin = Client(port, 'admin', '/api')
            if not upgrade:
                admin.call('menus', 'PUT', {'items': [menu]}, 204)
                role = admin.call('roles', 'POST', {'name': '编辑', 'abilities': ['admin.access', 'admin.pages.briefing.view']}, 201)['data']['id']
                admin.call(f'roles/{role}/users/2', 'PUT', {}, 204)
                for kind in ['departments', 'positions']:
                    admin.call('organization/' + kind, 'POST', {'name': '编辑'}, 201)
                admin.call('organization/members/2/1/1', 'PUT', {}, 204)
                writer = Client(port, 'writer', '/api')
            else:
                writer.base = admin.base
                assert admin.call('dashboard')['data']['links'] == []
            expected_assignment = {'department': 1, 'position': 1}
            if upgrade or from_module:
                expected_assignment['primary'] = False
            assert admin.call('organization?user=2')['data']['assignments'] == [expected_assignment]
            assert menu in writer.call('menus')['data']
            blocks = writer.call('schemas/briefing')['data']['blocks']
            assert blocks[0]['name'] == 'admin-editor' and blocks[0]['data'] == {'id': 2}
            with writer.http.open(f'http://localhost:{port}/admin/briefing', timeout=5) as response:
                html = response.read().decode()
                assert '<title>编辑部</title>' in html and 'data-primary="#00796b"' in html
                assert 'data-components="/admin-components.js"' in html
            with writer.http.open(f'http://localhost:{port}/admin-components.js', timeout=5) as response:
                assert response.read() == module.read_bytes()
            with writer.http.open(f'http://localhost:{port}/vendor/admin/admin.js', timeout=5) as response:
                assert response.read() == asset.read_bytes()
            if upgrade:
                admin.call(f'roles/{role}/users/2', 'DELETE', expected=204)
                writer.call('schemas/briefing', expected=403)
    print('Admin upgrade PASS')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        run(Path(directory).resolve())
