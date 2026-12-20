"""隔离验证 Admin 在本地盘与私有 S3 之间切换、跨节点消费及原盘清理。"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import argparse
import base64
import json
import os
import shutil
import subprocess
import tempfile
import urllib.request

from articles import Client
from databases import database, replica
from webhooks.topology_acceptance import object_storage


PNG = base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=')
SETTINGS = 'settings/ui_uploads'


def upload(client):
    payload = (b'--test\r\nContent-Disposition: form-data; name="file"; filename="avatar.png"\r\n'
               b'Content-Type: image/png\r\n\r\n' + PNG + b'\r\n--test--\r\n')
    headers = {'Content-Type': 'multipart/form-data; boundary=test', 'X-CSRF-TOKEN': client.token,
               'Accept': 'application/json'}
    with client.http.open(urllib.request.Request(client.base+'media', payload, headers), timeout=10) as result:
        assert result.status == 201
        return json.load(result)['data']['id']


def image(client, path):
    with client.http.open(client.base + path, timeout=10) as result:
        assert 'no-store' in result.headers['Cache-Control']
        return result.read()


def run(root, binary, storage, request):
    params, sql, _ = database('sqlite', root)
    executable = root / binary.name
    shutil.copy2(binary, executable)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a'*32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1', DB_CONNECTION='sqlite',
               DB_URL='', DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file', CACHE_STORE='array',
               QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4', **params) | storage
    local = dict(env, AWS_BUCKET='')
    migration = '2026_12_19_000025_add_admin_media_disk'

    def artisan(*args, fail=False):
        result = subprocess.run([executable, 'artisan', *args], cwd=root, env=env, timeout=45, capture_output=True)
        if fail:
            assert result.returncode and sql(f"SELECT migration FROM migrations WHERE migration='{migration}'") == [migration]
        else:
            result.check_returncode()

    def rollback(fail):
        steps, = sql(f"SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')")
        artisan('migrate:rollback', '--force', f'--step={steps}', f'--path=vendor/openrust-admin/database/migrations/{migration}.rs', fail=fail)

    artisan('migrate', '--force')
    sql("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    artisan('admin:user', '1')
    with replica(executable, root, env) as first, replica(executable, root, env) as second, replica(executable, root, local) as third:
        admin, peer, offline = [Client(port, 'admin', '/api') for port in (first, second, third)]
        baseline = admin.call(SETTINGS)['data']['values']
        assert baseline['disk'] == 'local'
        original = upload(peer)
        rollback(False)
        assert 'disk' not in sql("SELECT name FROM pragma_table_info('admin_media')")
        artisan('migrate', '--force')
        assert sql('SELECT disk FROM admin_media') == ['local']
        draft = dict(original=baseline, values={'disk':'s3', 'directory':'private_news'})
        offline.call(SETTINGS, 'PATCH', draft, 503)
        admin.call(SETTINGS+'/test', 'POST', draft, 204)
        assert b'.probe' not in request('GET') and peer.call(SETTINGS)['data']['values'] == baseline
        admin.call(SETTINGS, 'PATCH', draft, 204)
        remote = upload(peer)
        link = f'media/{remote}'
        key, = sql(f"SELECT path FROM admin_media WHERE id={remote} AND disk='s3'")
        assert key.startswith('admin/private_news/1/') and request('GET', key) == PNG
        assert [row['id'] for row in admin.call('media?disk=s3&type=image')['data']] == [remote]
        assert [row['id'] for row in peer.call('media?disk=local')['data']] == [original]
        request('GET', key, signed=False, status=403)
        assert image(peer, f'media/{original}') == PNG
        offline.call(link, expected=503)
        rollback(True)
        saved = peer.call(SETTINGS)['data']
        assert saved['values']['disk'] == 's3'
        peer.call(SETTINGS+'/reset', 'POST', dict(original=saved['values']), 204)
        assert image(admin, link) == PNG and image(admin, link+'/thumbnail').startswith(b'\x89PNG')
        admin.call('me/avatar', 'PUT', dict(original=None,media_id=remote), 204)
        assert image(peer, f'avatars/1/{remote}').startswith(b'\x89PNG')
        admin.call(link, 'DELETE', expected=409)
        brand = 'settings/ui_brand'
        previous = admin.call(brand)['data']['values']
        public = f'branding/{remote}'
        peer.call(public, expected=404)
        admin.call(brand, 'PATCH', dict(original=previous, values={'logo': f'media:{remote}'}), 204)
        with urllib.request.urlopen(peer.base + public, timeout=5) as result:
            assert result.read() == PNG and result.headers['Cache-Control'] == 'no-store'
        peer.call(brand, 'PATCH', dict(original=peer.call(brand)['data']['values'], values={'logo':previous['logo']}), 204)
        admin.call(public, expected=404)
        peer.call('me/avatar', 'PUT', dict(original=remote,media_id=None), 204)
        crop = peer.call(link+'/crop', 'POST', dict(x=0,y=0,width=1,height=1), 201)['data']['id']
        assert sql(f'SELECT disk FROM admin_media WHERE id={crop}') == ['local']
        result = offline.call('media','DELETE',dict(ids=[crop,remote]),202)
        assert result['data']['pending'] == [remote] and sql('SELECT disk FROM admin_media_cleanup') == ['s3']
        rollback(True)
        assert request('GET', key) == PNG
        admin.call('media/cleanup','POST',dict(ids=[remote]),204)
        request('GET', key, status=404)
        assert not sql('SELECT media_id FROM admin_media_cleanup')
        assert image(admin, f'media/{original}') == PNG
        for path in (SETTINGS, 'media', 'media/policy', 'audit?event=admin.api.settings.ui_uploads.update'):
            response = json.dumps(admin.call(path))
            assert not any(storage[name] in response for name in ('AWS_ACCESS_KEY_ID','AWS_SECRET_ACCESS_KEY','AWS_ENDPOINT','AWS_BUCKET'))
        print('Admin private S3, draft, disk switch, avatar, crop, mixed cleanup and rollback PASS')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='admin-storage-') as directory, object_storage(True) as (storage, request):
        run(Path(directory), args.binary, storage, request)
