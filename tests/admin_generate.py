"""从已编译的文章模型生成管理资源，在隔离源码里重编并验证实际 HTTP。"""

import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import time
import urllib.error
import urllib.request

from admin_articles import Client


def run():
    root = Path(__file__).resolve().parents[1]
    assert root.is_relative_to(Path.cwd() / 'target/tmp') and root.name == 'admin-generator-host'
    binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / ('main.exe' if os.name == 'nt' else 'main')
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    origin = f'http://localhost:{port}'
    db = root / 'fixture.sqlite'
    db.touch(exist_ok=False)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='b' * 32,
               APP_URL=origin, APP_HOST='127.0.0.1', APP_PORT=str(port), DB_CONNECTION='sqlite',
               DB_DATABASE=str(db), DB_URL='', DB_PREFIX='', SESSION_DRIVER='file', CACHE_STORE='file')

    def build(feature):
        cmd = ['cargo', 'build', '-q', '--locked', '-p', 'openrust']
        if feature:
            cmd.extend(['--features', feature])
        subprocess.run(cmd, cwd=root, env=env, check=True)

    def artisan(*args, success=True):
        result = subprocess.run([binary, 'artisan', *args], cwd=root, env=env, capture_output=True,
                                text=True, timeout=30)
        assert (result.returncode == 0) == success, (args, result.stdout, result.stderr)
        return result.stdout

    models = root / 'app/models'
    with (models / 'mod.rs').open('a') as modules:
        modules.write('\npub(crate) mod article;\n')
    (models / 'article.rs').write_text('''use openrust::model::model;

#[model(fillable = ["title", "content", "api_key", "status", "author_id"], hidden = ["internal"])]
pub struct Article {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub status: String,
    pub author_id: u64,
    pub api_key: Option<String>,
    pub internal: Option<String>,
}
''')
    build('admin-api')
    artisan('migrate', '--force')
    generate = ['make:admin-resource', 'Article', '--generate']
    artisan(*generate, success=False)
    artisan('make:admin-resource', '../Article', success=False)
    assert not (root / 'app/admin').exists()
    with sqlite3.connect(db) as connection:
        connection.execute("""CREATE TABLE articles (id INTEGER PRIMARY KEY, title VARCHAR(100) NOT NULL,
            content TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'draft', author_id INTEGER NOT NULL DEFAULT 1,
            api_key TEXT, internal TEXT, undeclared TEXT)""")
        connection.execute('INSERT INTO users(name,email,password) VALUES (?,?,?)',
                           ('Fixture', 'admin@example.test', '$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2'))
    artisan(*generate)
    resource = root / 'app/admin/resources/article_resource.rs'
    source = resource.read_text()
    assert all(name not in source for name in ['api_key', 'internal', 'undeclared'])
    before = {p: p.read_bytes() for p in (root / 'app').rglob('*.rs')}
    artisan(*generate, success=False)
    assert before == {p: p.read_bytes() for p in (root / 'app').rglob('*.rs')}
    for feature in ['admin-api', 'admin']:
        build(feature)
        paths = json.loads(artisan('admin:openapi'))['paths']
        schema = paths['/articles']['post']['requestBody']['content']['application/json']['schema']
        assert set(schema['properties']) == {'title', 'content'}
        assert schema['properties']['title']['maxLength'] == 100
        artisan('admin:user', '1')
        with subprocess.Popen([binary], cwd=root, env=env) as server:
            try:
                for _ in range(100):
                    try:
                        with urllib.request.urlopen(origin + '/up', timeout=3) as response:
                            assert response.status == 200
                        break
                    except urllib.error.URLError:
                        assert server.poll() is None
                        time.sleep(0.1)
                client = Client(port, 'admin', prefix='/api')
                draft = {'title': '生成器', 'content': '独立客户端'}
                invalid = client.call('articles', 'POST', dict(draft, title='字' * 101), 422)
                assert invalid['errors']['title']
                client.call('articles', 'POST', dict(draft, status='published'), 422)
                record = client.call('articles', 'POST', draft, 201)['data']['id']
                path = f'articles/{record}'
                assert client.call('articles')['meta']['total'] == 1
                assert client.call(path)['data'] == dict(draft, id=record, status='draft', author_id=1)
                client.call(path, 'PATCH', {'title': '修改后'})
                assert client.call(path)['data']['title'] == '修改后'
                client.call(path, 'DELETE')
                client.call(path, expected=404)
            finally:
                server.terminate()
                server.wait(timeout=15)
    build(None)
    assert 'make:admin-resource' not in artisan('list')
    assert 'admin/v1/articles' not in artisan('route:list')
    print('Admin resource generator PASS')


if __name__ == '__main__':
    run()
