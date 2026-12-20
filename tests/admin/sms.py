"""以本机 Telnyx 协议服务验证后台短信试发、授权、跨进程设置及失败响应。"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
import re
import shutil
import subprocess
import tempfile
import threading

from articles import Client
from databases import database, race_updates, replica


class Provider(BaseHTTPRequestHandler):
    def do_POST(self):
        assert self.path == '/v2/messages'
        assert self.headers['Authorization'] == 'Bearer sms-private-fixture'
        payload = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        assert self.headers['Idempotency-Key'] and payload['to'] == '+15555550122'
        assert payload['from'] == '+15555550177' and re.fullmatch(r'OpenRust Admin: \d{6}', payload['text'])
        self.server.messages.append(payload['text'][-6:])
        self.send_response(400 if self.server.reject else 200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(b'{"detail":"private-error-fixture"}' if self.server.reject else b'{"data":{"id":"local"}}')


def run(root, binary, provider, redis_url=None):
    params, sql, _ = database('sqlite', root)
    executable = root / binary.name
    shutil.copy2(binary, executable)
    endpoint = f'http://127.0.0.1:{provider.server_port}'
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a' * 32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1', DB_CONNECTION='sqlite', DB_URL='',
               DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file', CACHE_STORE='file', QUEUE_CONNECTION='sync',
               SMS_SENDER='log', TELNYX_KEY='sms-private-fixture', TELNYX_ENDPOINT=endpoint,
               SMS_FROM='+15555550199', BCRYPT_ROUNDS='4', **params)
    def artisan(*args):
        subprocess.run([executable, 'artisan', *args], env=env, cwd=root, timeout=45, check=True)

    artisan('migrate', '--force')
    sql("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    artisan('admin:user', '1')
    path = 'settings/ui_sms'
    test = path + '/send-test'
    # 升级原先由宿主选用真实发送方的站点时，保留既有默认入口。
    with replica(executable, root, dict(env, SMS_SENDER='telnyx')) as port:
        previous = Client(port, 'admin', '/api').call(path)['data']
        assert previous['values'] == dict(enabled=True, profile='telnyx', sender='', template='')
    with replica(executable, root, dict(env, TELNYX_KEY='', TELNYX_API_KEY='')) as port:
        client = Client(port, 'admin', '/api')
        before = client.call(path)['data']['values']
        client.call(path, 'PATCH', dict(original=before, values=dict(profile='telnyx',enabled=True)),503)
        assert client.call(path)['data']['values'] == before
    with replica(executable, root, env) as first, replica(executable, root, env) as second:
        admin, other = [Client(port, 'admin', '/api') for port in (first, second)]
        original = admin.call(path)['data']
        defaults = dict(enabled=False, profile='', sender='', template='')
        assert original['values'] == defaults
        assert ['telnyx', 'telnyx'] in original['context']['profiles']
        assert not any(driver == 'log' for _, driver in original['context']['profiles'])
        for invalid in [dict(profile='log'),dict(profile='absent'),dict(profile='telnyx',template='x'),
                        dict(profile='tencent',sender='not-allowed',template='5'),dict(endpoint='http://example.test')]:
            admin.call(path, 'PATCH', dict(original=defaults,values=dict(enabled=True,**invalid)),422)
        v = dict(defaults, profile='telnyx', enabled=True, sender='+15555550177')
        admin.call(path, 'PATCH', dict(original=defaults, values=v), 204)
        saved = other.call(path)['data']
        assert saved['values'] == v
        other.call(path, 'PATCH', dict(original=v,revision=original['revision'],values=dict(enabled=False)),409)
        body = dict(revision=saved['revision'])
        admin.call(test, 'POST', body, 422)
        sql('ALTER TABLE users ADD COLUMN phone TEXT')
        sql("UPDATE users SET phone='+15555550122' WHERE id=1")
        admin.call(test, 'POST', dict(body,to='+15555550123'), 422)
        admin.call(test, 'POST', dict(revision=original['revision']), 409)
        other.call(test, 'POST', body, 429)
        assert not provider.messages
    # 同一账号跨进程共享限流窗口，撤权断言使用独立窗口，避免先返回 429。
    with replica(executable, root, dict(env, APP_STORAGE_PATH=str(root / 'access-storage'))) as port:
        other = Client(port, 'admin', '/api')
        role, = sql("SELECT role_id FROM admin_role_permissions WHERE ability='admin.settings.ui_sms.update'")
        sql("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_sms.update'")
        other.call(test, 'POST', body, 403)
        other.call(path, 'PATCH', dict(original=v,values=dict(enabled=False)),403)
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'admin.settings.ui_sms.update')")
        sql("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_sms.view'")
        other.call(path, expected=403)
        other.call(test, 'POST', body, 403)
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'admin.settings.ui_sms.view')")
        sql("INSERT INTO users(name,email,password,phone) VALUES ('Duplicate','duplicate@example.test','unused','+15555550122')")
        other.call(test, 'POST', body, 422)
        sql("DELETE FROM users WHERE email='duplicate@example.test'")
        assert not provider.messages
    # 独立限流仓储模拟新时间窗口。两个进程仍读取同一份持久配置。
    env['APP_STORAGE_PATH'] = str(root / 'next-storage')
    with replica(executable, root, env) as port:
        client = Client(port,'admin','/api')
        client.call(test, 'POST', body, 204)
        provider.reject = True
        failure = client.call(test, 'POST', body, 502)
        assert len(provider.messages)==2
        client.call(path, 'PATCH',dict(original=v,values=dict(template='illegal-text-template')),422)
        client.call(path+'/reset','POST',dict(original=v, **body),204)
        reset = client.call(path)['data']
        assert reset['values'] == defaults
        client.call(test,'POST',dict(revision=reset['revision']),409)
        events = client.call('audit?event=admin.api.settings.ui_sms.send_test')['data']['items']
        assert {204,502,409} <= {event['status'] for event in events}
        public = json.dumps([events, failure, original, saved, reset])
        assert all(value not in public for value in [endpoint,'sms-private-fixture','private-error-fixture','+15555550122'])
        assert all(not re.search(rf'(?<!\d){code}(?!\d)', public) for code in provider.messages)
        assert len(provider.messages)==2
    # 登录策略与验证码通道属于两个设置组。并发操作不能成功写出已启用但不可用的登录入口。
    env.update(MAIL_HOST='127.0.0.1', MAIL_PORT='2525', MAIL_SCHEME='smtp', MAIL_FROM_ADDRESS='admin@example.test')
    env.pop('MAIL_URL', None)
    for store in ['file', 'database'] + (['redis'] if redis_url else []):
        channel_race(executable, root, dict(env, CACHE_STORE=store, REDIS_URL=redis_url or ''))
    print('Admin SMS profiles, delivery, upstream failure, rate limit, revocation, audit and channel race PASS')


def channel_race(executable, root, env):
    with replica(executable, root, env) as first, replica(executable, root, env) as second:
        client, peer = [Client(port, 'admin', '/api') for port in (first, second)]
        mail, security = 'settings/ui_mail', 'settings/ui_security'
        sender = dict(enabled=True, from_name='Fixture', from_address='admin@example.test')
        client.call(mail, 'PATCH', dict(original=client.call(mail)['data']['values'], values=sender), 204)
        before = peer.call(security)['data']['values']
        assert not before['email_code']
        race_updates(client, peer, [mail, security], [dict(original=sender, values=dict(enabled=False)),
                     dict(original=before, values=dict(email_code=True))], 204, 'PATCH', rejected=(409, 422))
        latest = client.call(security)['data']['values']
        assert peer.call(mail)['data']['values']['enabled'] == latest['email_code']
        client.call(security + '/reset', 'POST', dict(original=latest), 204)
        print('Channel race PASS', env['CACHE_STORE'])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--redis-cache', action='store_true')
    args = parser.parse_args()
    with ThreadingHTTPServer(('127.0.0.1',0), Provider) as service, tempfile.TemporaryDirectory() as directory:
        service.messages = []
        service.reject = False
        threading.Thread(target=service.serve_forever, daemon=True).start()
        try:
            if args.redis_cache:
                from cache.redis_cache_acceptance import redis
                with redis() as url:
                    run(Path(directory), args.binary.resolve(), service, url)
            else:
                run(Path(directory), args.binary.resolve(), service)
        finally:
            service.shutdown()
