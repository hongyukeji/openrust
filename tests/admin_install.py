"""在独立目录验证管理后台制品、宿主用户、会话与撤权。"""

import argparse
import hashlib
import http.cookiejar
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.error
import urllib.request


def run(root, args):
    binary = root / args.binary.name
    shutil.copy2(args.binary, binary)
    db = root / 'app.sqlite'
    db.touch()
    with socket.socket() as listener:
        listener.bind(('127.0.0.1', args.preview or 0))
        port = listener.getsockname()[1]
    base = f'http://127.0.0.1:{port}'
    env = dict(os.environ, PATH=str(root), APP_BASE_PATH=str(root), APP_ENV='testing',
               APP_KEY='a' * 32, APP_URL=base, APP_HOST='127.0.0.1', APP_PORT=str(port),
               DB_CONNECTION='sqlite', DB_DATABASE=str(db), DB_URL='', DB_PREFIX='',
               SESSION_DRIVER='file', CACHE_STORE='file', QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4',
               INERTIA_HOME='true' if args.inertia_build else 'false')
    if args.inertia_build:
        shutil.copytree(args.inertia_build, root / 'public/build')

    def artisan(*command):
        subprocess.run([binary, 'artisan', *command], cwd=root, env=env, check=True, timeout=30)

    artisan('migrate', '--force')
    with sqlite3.connect(db) as connection:
        connection.execute('INSERT INTO users(name,email,password) VALUES (?,?,?)',
                           ('Fixture', 'admin@example.test', '$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2'))
        connection.execute("INSERT INTO users(name,email,password) SELECT 'Reader','reader@example.test',password FROM users WHERE id=1")
    artisan('admin:user', '1')
    client = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def request(path, status=200, body=None, token=''):
        headers = {'Accept': 'application/json', 'Content-Type': 'application/json', 'X-CSRF-TOKEN': token}
        req = urllib.request.Request(base + path, None if body is None else json.dumps(body).encode(), headers)
        try:
            result = client.open(req, timeout=5)
        except urllib.error.HTTPError as error:
            result = error
        with result:
            data = result.read()
            assert result.status == status, (path, result.status, data[:300])
            return data

    server = subprocess.Popen([binary], cwd=root, env=env)
    try:
        for _ in range(100):
            try:
                request('/up')
                break
            except urllib.error.URLError:
                assert server.poll() is None
                time.sleep(0.1)
        else:
            raise TimeoutError(base)
        for path in ['/admin', '/admin/articles', '/vendor/admin/admin.js', '/vendor/admin/app.css']:
            request(path, 404 if args.api_only else 200)
        # 先验证后台能独立渲染，再加入宿主首页模板。
        views = root / 'resources/views'
        views.mkdir(parents=True, exist_ok=True)
        template = 'app.blade.html' if args.inertia_build else 'welcome.blade.html'
        shutil.copy2(Path(__file__).resolve().parents[1] / 'resources/views' / template, views)
        home = request('/')
        assert b'<html' in home and b'/vendor/admin/' not in home
        if args.inertia_build:
            manifest = (root / 'public/build/manifest.json').read_bytes()
            entry = json.loads(manifest)['resources/js/app.tsx']['file']
            assert entry.encode() in home and request('/build/' + entry)
            page = urllib.request.Request(base + '/', headers={
                'X-Inertia': 'true', 'X-Inertia-Version': hashlib.md5(manifest).hexdigest(),
            })
            with client.open(page, timeout=5) as response:
                assert response.headers['X-Inertia'] == 'true'
                assert json.load(response)['component'] == 'Welcome'
        if not args.api_only:
            assert b'/vendor/admin/admin.js?id=' in request('/admin/roles')
        api = '/api/admin/v1/'
        request(api + 'me', 401)
        token = json.loads(request(api + 'session'))['data']['csrf_token']
        credentials = {'email': 'admin@example.test', 'password': 'admin-session-fixture'}
        request(api + 'login', 403, credentials)
        login = json.loads(request(api + 'login', 200, credentials, token))['data']
        assert login['allowed'] and login['csrf_token'] != token
        assert json.loads(request(api + 'me'))['data']['id'] == 1
        if args.preview:
            print(base + '/admin', flush=True)
            try:
                server.wait(timeout=180)
            except subprocess.TimeoutExpired:
                pass
        with sqlite3.connect(db) as connection:
            connection.execute('DELETE FROM admin_role_users')
        request(api + 'me', 403)
        request(api + 'logout', 204, {}, login['csrf_token'])
        request(api + 'me', 401)
    finally:
        if server.poll() is None:
            server.send_signal(signal.SIGINT)
            server.wait(timeout=15)
    print('Admin HTTP PASS')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--api-only', action='store_true')
    parser.add_argument('--preview', type=int)
    parser.add_argument('--inertia-build', type=Path, help='使用已构建的 Inertia public/build 目录验证首页')
    with tempfile.TemporaryDirectory(prefix='admin-host-') as directory:
        run(Path(directory), parser.parse_args())
