"""在独立目录验证管理后台制品、宿主用户、会话与撤权。"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import argparse
import base64
from email import message_from_bytes, policy as email_policy
from contextlib import closing
import hashlib
import http.cookiejar
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request


def manage_factor(page,base,api,credentials,session):
    from playwright.sync_api import expect
    from installation.init_full_acceptance import totp
    http=page.context.request
    def post(path,data,status):
        r=http.post(base+path,headers={'X-CSRF-TOKEN':session()['csrf_token'],'Accept':'application/json'},data=data)
        assert r.status==status,(path,r.status)
        return r

    routes=session()['host_methods']['two_factor']
    assert len(routes)==8 and all(value.startswith('/user/') for value in routes.values())
    def status(enabled, pending):
        response=http.get(base+routes['status'],headers={'Accept':'application/json'})
        assert response.status==200 and response.headers['cache-control']=='no-store, private'
        assert response.json()['data']=={'enabled':enabled,'confirmation_required':pending}

    def open_panel(width):
        page.set_viewport_size({'width':width,'height':850})
        page.goto(base+'/admin?tab=profile')
        panel=page.locator('.two-factor')
        expect(panel).to_be_visible()
        return panel
    panel=open_panel(390)
    def unlock(password):
        panel.locator('[autocomplete=current-password]').fill(password)
        panel.locator('button[type=submit]').click()
    unlock('incorrect')
    expect(panel.locator('.ant-alert-error')).to_be_visible()
    expect(panel.locator('code')).to_have_count(0)
    unlock(credentials['password'])
    def action(label):
        panel.get_by_role('button',name=label,exact=True).click()
    def confirm(label):
        action(label)
        page.locator('.ant-popconfirm').get_by_role('button',name=label,exact=True).click()
    def codes():
        items=panel.locator('li code')
        expect(items).to_have_count(8)
        rows=items.all_text_contents()
        assert len(set(rows))==8
        return rows
    expect(panel.get_by_role('button',name='Set up authenticator',exact=True)).to_be_visible()
    status(False, False)
    with page.expect_response(lambda r:r.url==base+routes['secret']) as read:
        action('Set up authenticator')
    assert read.value.status==200 and read.value.headers['cache-control']=='no-store, private'
    secret=panel.locator('code').inner_text()
    assert secret==read.value.json()['data']['secretKey']
    status(False, True)
    assert page.evaluate('document.documentElement.scrollWidth <= window.innerWidth')
    # 刷新后不保留密钥。重新确认密码后，继续原来的配置。
    panel=open_panel(1440)
    expect(panel.locator('code')).to_have_count(0)
    unlock(credentials['password'])
    action('Resume setup')
    assert panel.locator('code').inner_text()==secret
    panel.locator('[autocomplete=one-time-code]').fill(totp(secret,int(time.time())//30))
    with page.expect_response(lambda r:r.url==base+routes['codes'] and r.request.method=='GET') as received:
        panel.locator('button[type=submit]').click()
    assert received.value.status==200 and received.value.headers['cache-control']=='no-store, private'
    previous=codes()
    status(True, False)
    assert secret not in panel.inner_text()
    action('Close')
    expect(panel.locator('code')).to_have_count(0)
    unlock(credentials['password'])
    confirm('Regenerate recovery codes')
    fresh=codes()
    assert set(previous).isdisjoint(fresh)
    assert page.evaluate("parts=>parts.every(p=>![location.href,JSON.stringify(sessionStorage),JSON.stringify(localStorage)].some(x=>x.includes(p)))",[secret,*previous,*fresh])
    post(api.removeprefix(base)+'logout',{},204)
    assert post('/login',credentials,200).json()['data']['two_factor']
    post('/two-factor-challenge',{'recovery_code':previous[0]},422)
    assert not session()['authenticated']
    post('/two-factor-challenge',{'recovery_code':fresh[0]},204)
    assert session()['allowed']
    panel=open_panel(390)
    unlock(credentials['password'])
    confirm('Disable two-factor authentication')
    expect(panel.get_by_text('Disabled',exact=True)).to_be_visible()
    status(False, False)
    expect(panel.locator('code')).to_have_count(0)
    page.set_viewport_size({'width':1280,'height':900})
    print('Browser two-factor setup, resume, recovery rotation, invalidation and disable PASS',flush=True)


def passkey_login(base,credentials,db,manage):
    from playwright.sync_api import sync_playwright,expect
    with sync_playwright() as pw,pw.chromium.launch() as browser:
        context=browser.new_context(locale='en-US')
        page=context.new_page()
        dev=context.new_cdp_session(page)
        dev.send('WebAuthn.enable')
        dev.send('WebAuthn.addVirtualAuthenticator',{'options':dict(protocol='ctap2',transport='internal',hasResidentKey=True,hasUserVerification=True,isUserVerified=True,automaticPresenceSimulation=True)})
        api=base+'/api/admin/v1/'
        def session():return context.request.get(api+'session').json()['data']
        page.goto(base+'/admin?tab=password')
        expect(page.locator('.passkey-login')).to_be_visible()
        assert 'forgot_password' not in session()['host_methods']
        expect(page.locator('a[href*="forgot-password"]')).to_have_count(0)
        page.locator('[autocomplete=username]').fill(credentials['email'])
        page.locator('[autocomplete=current-password]').fill(credentials['password'])
        page.keyboard.press('Enter')
        panel=page.locator('.register-passkey')
        panel.locator('input#name').fill('Admin browser')
        panel.locator('[autocomplete=current-password]').fill('incorrect')
        with page.expect_response(lambda r:r.url.endswith('/user/confirm-password')) as rejected:
            panel.locator('button[type=submit]').click()
        assert rejected.value.status==422
        if manage:
            # 注册通行密钥前，错误的密码不能解锁认证器信息。
            url = session()['host_methods']['two_factor']['status']
            locked = context.request.get(base+url,headers={'Accept':'application/json'})
            assert locked.status==423,locked.status
        expect(panel.locator('.ant-alert-error')).to_be_visible()
        panel.locator('[autocomplete=current-password]').fill(credentials['password'])
        with page.expect_response(lambda r:r.url.endswith('/user/passkeys') and r.request.method=='POST') as saved:
            panel.locator('button[type=submit]').click()
        assert saved.value.ok,saved.value.text()
        assert saved.value.json()['name']=='Admin browser'
        if manage:
            manage_factor(page,base,api,credentials,session)
        assert context.request.post(api+'logout',headers={'X-CSRF-TOKEN':session()['csrf_token'],'Accept':'application/json'},data={}).status==204
        page.reload(wait_until='networkidle')
        before=session()
        assert not before['authenticated'] and not {'register','two_factor'}.intersection(before['host_methods'])
        with page.expect_response(lambda r:r.url.endswith('/passkeys/login')) as signed:
            page.locator('.passkey-login').click()
        assert signed.value.ok,signed.value.text()
        expect(page.locator('.workspace')).to_be_visible()
        after=session()
        assert after['allowed'] and after['csrf_token']!=before['csrf_token']
        assert context.request.get(api+'me').json()['data']['id']==1
        for event,action in [('login','passkey'),('login','password'),('passkeys.store','passkey')]:
            rows=context.request.get(api+'audit?event=admin.api.'+event).json()['data']['items']
            assert any(row.get('action')==action and row['actor']=='1' and 200<=row['status']<300 for row in rows),rows
        assert context.request.post(api+'logout',headers={'X-CSRF-TOKEN':after['csrf_token'],'Accept':'application/json'},data={}).status==204
        with closing(sqlite3.connect(db)) as connection,connection:
            connection.execute('INSERT INTO admin_suspensions(user_id) VALUES (1)')
        page.reload(wait_until='networkidle')
        with page.expect_response(lambda r:r.url.endswith('/passkeys/login')) as signed:
            page.locator('.passkey-login').click()
        assert signed.value.ok
        denied=session()
        assert denied['authenticated'] and not denied['allowed'] and not {'register','two_factor'}.intersection(denied['host_methods'])
        assert context.request.get(api+'me',headers={'Accept':'application/json'}).status==403
        expect(page.locator('.workspace')).to_have_count(0)
        assert context.request.post(api+'logout',headers={'X-CSRF-TOKEN':denied['csrf_token'],'Accept':'application/json'},data={}).status==204
        with closing(sqlite3.connect(db)) as connection,connection:
            connection.execute('DELETE FROM admin_suspensions WHERE user_id=1')
        print('Admin Fortify WebAuthn enrollment, sign-in, audit and suspension PASS')


def fortify_login(request, api, session, credentials):
    from installation.init_full_acceptance import totp

    def current():
        return json.loads(request(api + 'session'))['data']

    assert session['login'] == '/login' and session['challenge'] == '/two-factor-challenge'
    token = session['csrf_token']
    request(api + 'login', 404, credentials, token)
    request(session['login'], 200, credentials, token)
    token = current()['csrf_token']
    assert not json.loads(request(api + 'me/profile'))['data']['editable']
    request('/user/confirm-password', 201, {'password': credentials['password']}, token)
    request('/user/two-factor-authentication', 200, {}, token)
    secret = json.loads(request('/user/two-factor-secret-key'))['data']['secretKey']
    recovery = json.loads(request('/user/two-factor-recovery-codes'))['data']
    assert isinstance(recovery, list) and len(recovery) == 8
    request('/user/confirmed-two-factor-authentication', 200, {'code': totp(secret, int(time.time()) // 30)}, token)
    request(api + 'logout', 204, {}, token)
    guest = current()
    request(api + 'login', 404, credentials, guest['csrf_token'])
    result = request(guest['login'], 200, credentials, guest['csrf_token'])
    assert json.loads(result)['data']['two_factor']
    pending = current()
    assert not pending['allowed'] and not pending['authenticated']
    request(api + 'me', 401)
    invalid = request(pending['challenge'], 422, {'code': 'invalid'}, pending['csrf_token'])
    assert json.loads(invalid)['errors']['code']
    request(api + 'roles', 401)
    request(pending['challenge'], 204, {'recovery_code': recovery[0]}, current()['csrf_token'])
    verified = current()
    assert verified['allowed'] and verified['csrf_token'] != pending['csrf_token']
    request(api + 'logout', 204, {}, verified['csrf_token'])
    request(api + 'me', 401)
    guest = current()
    result = request(guest['login'], 200, credentials, guest['csrf_token'])
    assert json.loads(result)['data']['two_factor']
    replay = request(guest['challenge'], 422, {'recovery_code': recovery[0]}, current()['csrf_token'])
    assert json.loads(replay)['errors']['recovery_code']
    request(api + 'me', 401)
    request(guest['challenge'], 204, {'recovery_code': recovery[1]}, current()['csrf_token'])
    return current()


def create_admin(binary, root, env):
    import fcntl
    import pty
    import select
    import termios

    def terminal():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    master, slave = pty.openpty()
    # 等待退出前读取完整输出，避免终端关闭时阻塞。
    password = b'Six!42'
    try:
        with subprocess.Popen([binary, 'artisan', 'admin:user', '--create'], cwd=root, env=env,
                              stdin=slave, stdout=slave, stderr=slave, preexec_fn=terminal) as child:
            original = termios.tcgetattr(slave)
            try:
                for label, answer in [('姓名', b'Fixture'), ('邮箱', b'admin@example.test'),
                                      ('密码', password), ('确认密码', password), ('创建用户', b'yes')]:
                    output = b''
                    while label.encode() not in output or not output.endswith(b' > '):
                        assert select.select([master], [], [], 5)[0], label
                        output += os.read(master, 65536)
                        assert password not in output
                    if answer == password:
                        assert not termios.tcgetattr(slave)[3] & termios.ECHO
                    os.write(master, answer + b'\r')
                result = b''
                deadline = time.monotonic() + 15
                while '授予后台管理角色'.encode() not in result:
                    if select.select([master], [], [], 0.1)[0]:
                        result += os.read(master, 65536)
                    assert password not in result
                    if time.monotonic() > deadline:
                        raise TimeoutError('确认后命令未结束', result[-400:])
                assert termios.tcgetattr(master) == original
                while child.poll() is None:
                    if select.select([master], [], [], 0.1)[0]:
                        result += os.read(master, 65536)
                    if time.monotonic() > deadline:
                        raise TimeoutError('授权成功后命令未结束')
                assert child.returncode == 0 and password not in result
            finally:
                if child.poll() is None:
                    child.kill()
    finally:
        os.close(slave)
        os.close(master)


def run(root, args, *, manage=False):
    from auth.fortify_install import MailServer, Smtp
    class Channel(Smtp):
        def handle(self):
            if args.api_only:
                self.wfile.write(b'421 fixture unavailable\r\n')
            else:
                super().handle()

    binary = root / args.binary.name
    shutil.copy2(args.binary, binary)
    db = root / 'app.sqlite'
    db.touch()
    with socket.socket() as listener:
        listener.bind(('127.0.0.1', args.preview or 0))
        port = listener.getsockname()[1]
    host = 'localhost' if args.fortify else '127.0.0.1'
    base = f'http://{host}:{port}'
    env = dict(os.environ, PATH=str(root), APP_BASE_PATH=str(root), APP_ENV='testing',
               APP_KEY='a' * 32, APP_URL=base, APP_HOST='127.0.0.1', APP_PORT=str(port),
               DB_CONNECTION='sqlite', DB_DATABASE=str(db), DB_URL='', DB_PREFIX='',
               SESSION_DRIVER='database' if args.database_sessions else 'file', SESSION_ENCRYPT='false', CACHE_STORE='file', QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4',
               INERTIA_HOME='true' if args.inertia_build else 'false')
    if args.inbox or args.database_queue:
        env['QUEUE_CONNECTION'] = 'database'
    if args.database_queue:
        env['APP_DISABLED_RUNNERS'] = 'queue,schedule'
    if args.inertia_build:
        shutil.copytree(args.inertia_build, root / 'public/build')

    smtp=MailServer(('127.0.0.1',0),Channel)
    smtp.messages=[]
    env.update(MAIL_MAILER='log',MAIL_HOST='127.0.0.1',MAIL_PORT=str(smtp.server_address[1]),MAIL_SCHEME='smtp',
               MAIL_FROM_ADDRESS='default@example.test',MAIL_FROM_NAME='Host')
    for key in ('MAIL_URL','MAIL_USERNAME','MAIL_PASSWORD'):
        env.pop(key,None)

    def artisan(*command):
        subprocess.run([binary, 'artisan', *command], cwd=root, env=env, check=True, timeout=30)

    if args.page:
        artisan('config:cache')
    artisan('migrate', '--force')
    if args.api_only:
        # 单独的旧版副本：同名组织与无归属部门并存，两个部门共用一个岗位。
        legacy=root/'legacy-organization.sqlite'
        with closing(sqlite3.connect(db)) as source,closing(sqlite3.connect(legacy)) as dest:
            source.backup(dest)
        def upgrade(*command):
            subprocess.run([binary,'artisan',*command,'--force'],cwd=root,env=dict(env,DB_DATABASE=str(legacy)),check=True,timeout=30)
        with closing(sqlite3.connect(legacy)) as old,old:
            old.execute("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data) VALUES ('00000000-0000-4000-8000-000000000001','host','users',1,'{}')")
            steps,=old.execute("SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='2026_12_19_000018_default_admin_organization')").fetchone()
        assert steps >= 2
        upgrade('migrate:rollback',f'--step={steps}')
        with closing(sqlite3.connect(legacy)) as old,old:
            assert 'leader_id' not in [row[1] for row in old.execute('PRAGMA table_info(admin_organizations)')]
            assert 'code' not in [row[1] for row in old.execute('PRAGMA table_info(admin_roles)')]
            old.execute("INSERT INTO admin_roles(name) VALUES ('Legacy')")
            old.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES(1,'admin.access')")
            old.execute("INSERT INTO admin_departments(name) VALUES ('Support'),('Review')")
            old.execute("INSERT INTO admin_positions(name) VALUES ('Assistant')")
            old.execute('INSERT INTO admin_assignments VALUES (2,1,1),(2,2,1)')
        upgrade('migrate')
        upgrade('migrate')
        with closing(sqlite3.connect(legacy)) as old:
            assert old.execute('SELECT type FROM notifications').fetchall()==[('host',)]
            assert old.execute('SELECT name,code,description,ability FROM admin_roles JOIN admin_role_permissions ON role_id=id').fetchall()==[('Legacy',None,'','admin.access')]
            assert old.execute('SELECT DISTINCT leader_id FROM admin_organizations').fetchall()==[(0,)]
            seeded,=old.execute('SELECT id FROM admin_organizations WHERE is_default=1').fetchall()
            assert seeded[0]!=1 and old.execute('SELECT DISTINCT organization_id FROM admin_departments').fetchall()==[seeded]
            assert old.execute('SELECT shared_organization_id FROM admin_positions').fetchall()==[seeded]
            assert old.execute('SELECT user_id,department_id,position_id,is_primary FROM admin_assignments ORDER BY department_id').fetchall()==[(2,1,1,None),(2,2,1,None)]
    if args.create_admin:
        create_admin(binary, root, env)
    with closing(sqlite3.connect(db)) as connection, connection:
        if not args.create_admin:
            connection.execute('INSERT INTO users(name,email,password) VALUES (?,?,?)',
                               ('Fixture', 'admin@example.test', '$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2'))
        connection.execute("INSERT INTO users(name,email,password) SELECT 'Reader','reader@example.test',password FROM users WHERE id=1")
    if not args.create_admin:
        artisan('admin:user', '1')
    if args.inbox:
        from worker import retry
        retry(artisan, db)
    client = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

    def request(path, status=200, body=None, token='', method=None):
        headers = {'Accept': 'application/json', 'Content-Type': 'application/json', 'X-CSRF-TOKEN': token}
        req = urllib.request.Request(base + path, None if body is None else json.dumps(body).encode(), headers, method=method)
        try:
            result = client.open(req, timeout=5)
        except urllib.error.HTTPError as error:
            result = error
        with result:
            data = result.read()
            allowed = status if isinstance(status, tuple) else (status,)
            assert result.status in allowed, (path, result.status, data[:300])
            return data

    flags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == 'nt' else 0
    server = subprocess.Popen([binary], cwd=root, env=env, creationflags=flags)
    threading.Thread(target=smtp.serve_forever,daemon=True).start()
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
        for path in ['/admin', '/admin/articles']:
            request(path, 404 if args.api_only else 200)
        assets = Path(__file__).resolve().parents[2] / 'vendor/openrust-admin/resources/assets'
        for filename in ['admin.js', 'app.css']:
            content = request('/vendor/admin/' + filename, 404 if args.api_only else 200)
            if not args.api_only:
                assert content == (assets / filename).read_bytes(), f'嵌入资源与当前构建不一致 {filename}'
        # 先验证后台能独立渲染，再加入宿主首页模板。
        views = root / 'resources/views'
        views.mkdir(parents=True, exist_ok=True)
        template = 'app.blade.html' if args.inertia_build else 'welcome.blade.html'
        shutil.copy2(Path(__file__).resolve().parents[2] / 'resources/views' / template, views)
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
        request(api + 'me/devices', 401)
        request(api + 'avatars/1/1',401)
        request(api + 'maintenance',401)
        request(api + 'roles/members/2/devices',401)
        request(api + 'roles/members/2/password',401)
        request(api + 'permissions',401)
        actors=api+'roles/scopes/users'
        request(actors,401)
        session = json.loads(request(api + 'session'))['data']
        token = session['csrf_token']
        request(api + 'me/devices',401,{},token,'DELETE')
        credentials = {'email': 'admin@example.test', 'password': 'Six!42' if args.create_admin else 'admin-session-fixture'}
        request(api + 'login', 403, credentials)
        if args.fortify:
            if args.passkey:
                passkey_login(base,credentials,db,manage)
                if manage:
                    return
            login = fortify_login(request, api, session, credentials)
        else:
            login = json.loads(request(api + 'login', 200, credentials, token))['data']
        assert login['allowed'] and login['csrf_token'] != token
        assert ('two_factor' in (login.get('host_methods') or {}))==bool(args.fortify)
        if args.fortify:
            request(api+'roles/members/2/password',404)
        else:
            request(api+'roles/members/1/password',403)
        assert json.loads(request(api + 'me'))['data']['id'] == 1
        for module in args.module:
            resource = 'blog-articles' if module == 'blog' else 'forum-topics'
            for locale, blog, forum, title, options in [
                ('en', 'Blog drafts', 'Forum topics', 'Title', ['Question', 'Discussion']),
                ('zh-Hans', '博客草稿', '论坛主题', '标题', ['提问', '讨论']),
                ('zh-Hant', '部落格草稿', '論壇主題', '標題', ['提問', '討論']),
                ('en', 'Blog drafts', 'Forum topics', 'Title', ['Question', 'Discussion']),
            ]:
                suffix = '?locale=' + locale
                menu = {m['resource']:m['label'] for m in json.loads(request(api+'menus'+suffix))['data']}
                assert menu[resource] == (blog if module == 'blog' else forum), (locale, menu[resource])
                ability = 'blog.article.view_any' if module == 'blog' else 'forum.topic.view_any'
                assert json.loads(request(api+'me'+suffix))['data']['permission_labels'][ability]['group'] == menu[resource]
                assert json.loads(request(api+'roles/scopes'+suffix))['data']['resources'][resource] == menu[resource]
                schema = json.loads(request(api+'schemas/'+resource+suffix))['data']
                fields = {f['name']:f for f in schema['fields']}
                assert fields['title']['label'] == title, (locale, fields['title'])
                if module == 'blog':
                    move, restore, submit = schema['custom']
                    assert [move['name'], restore['name'], submit['name']]==['move_category','restore','submit']
                    assert submit['label']=={'en':'Submit for review','zh-Hans':'提交审核','zh-Hant':'提交審核'}[locale]
                    assert not submit['bulk']
                    assert restore['label']=={'en':'Restore draft','zh-Hans':'恢复草稿','zh-Hant':'還原草稿'}[locale],restore
                    assert restore['icon']=='history' and restore['on_edit'] is True
                    assert {'en':'references stay unchanged','zh-Hans':'参考资料保持不变','zh-Hant':'參考資料保持不變'}[locale] in restore['confirmation']
                    assert restore['fields'][0]['label']=={'en':'Source revision','zh-Hans':'来源版本','zh-Hant':'來源版本'}[locale]
                if module == 'forum':
                    assert fields['kind']['options'] == [['question',options[0]],['discussion',options[1]]]
                    assert schema['form']['properties']['kind']['x-enum-labels'] == options
            print('Localized menu and schema PASS', resource, flush=True)
        directory = api + 'dashboard/pages'
        pages = {item['id']:item for item in json.loads(request(directory))['data']}
        assert len(pages)==56 and pages['W01']['connected'] and pages['W01']['target']==''
        assert pages['M02']['target']=='@queue' and pages['U01']['target']=='@members'
        assert json.loads(request(directory+'/U02'))['data']==pages['U02']
        assert pages['U06']['target']=='@scopes'
        assert pages['S01']['target']=='@website'
        assert pages['S03']['target']=='@security'
        assert pages['S04']['target']=='@uploads'
        assert pages['S05']['target']=='@mail'
        assert pages['S06']['target']=='@parameters'
        assert [pages[k]['target'] for k in ('S07','S08')]==['@dictionary-types','@dictionary-items']
        dictionaries=api+'dashboard/dictionaries'
        token=login['csrf_token']
        labels=dict(code='channels',label='渠道',enabled=True,entries=[dict(value='web',label='网页',enabled=True)])
        request(dictionaries,422,dict(labels,entries=labels['entries']*2),token)
        dictionary=json.loads(request(dictionaries,201,labels,token))['data']
        endpoint=dictionaries+'/'+str(dictionary['id'])
        request(dictionaries,409,labels,token)
        request(endpoint,409,{'revision':1},token,'DELETE')
        request(endpoint,200,dict(labels,revision=1,entries=[]),token,'PUT')
        request(endpoint,409,dict(labels,revision=1),token,'PUT')
        request(endpoint,204,{'revision':2},token,'DELETE')
        if 'forum' in args.module:
            source=dict(code='forum_kind',label='主题类型',en='Topic kind',enabled=True)
            dictionary=json.loads(request(dictionaries,201,source,token))['data']
            endpoint=dictionaries+'/'+str(dictionary['id'])
            data=json.loads(request(dictionaries))['data']
            assert data['bindings']['forum_kind']['references']==['forum-topics.kind']
            entries=data['items'][0]['entries']
            assert [i['value'] for i in entries]==['question','discussion']
            request(endpoint,422,dict(source,revision=1,entries=entries+[dict(value='other',label='Other',enabled=True)]),token,'PUT')
            request(endpoint,409,{'revision':1},token,'DELETE')
            topic=api+'forum-topics'
            sample=dict(title='Original',content='Example',kind='question')
            original=json.loads(request(topic,201,sample,token))['data']['id']
            entries[0].update(enabled=False,label='问答',en='Questions',color='#006688')
            entries[1].update(en='Community discussion')
            request(endpoint,200,dict(source,revision=1,entries=entries[::-1]),token,'PUT')
            schema=json.loads(request(api+'schemas/forum-topics'))['data']
            field=next(f for f in schema['fields'] if f['name']=='kind')
            assert field['disabled_options']==['question'] and field['colors']['question']=='#006688'
            assert schema['form']['properties']['kind']['enum']==['discussion']
            localized=json.loads(request(api+'schemas/forum-topics?locale=en'))['data']
            assert localized['form']['properties']['kind']['x-enum-labels']==['Community discussion']
            assert json.loads(request(topic+'?filter[kind]=question'))['meta']['total']==1
            request(topic,422,sample,token)
            request(topic+'/'+str(original),200,{'title':'Revised','versions':{str(original):1}},token,'PATCH')
            request(topic+'/'+str(original),200,{'versions':{str(original):2}},token,'DELETE')
            assert any(r['record']==dictionary['id'] and r['status']==200 for r in json.loads(request(api+'audit?event=admin.api.dictionaries.update'))['data']['items'])
        website=api+'settings/website'
        initial=json.loads(request(website))['data']['values']
        for invalid in [{'icon':'//example.test/x.png'},{'logo':'/../x.png'},{'timezone':'Not/AZone'},{'password':'secret'}]:
            request(website,422,{'original':initial,'values':invalid},login['csrf_token'],'PATCH')
        change={'original':initial,'values':{'name':'Editorial <demo>','icon':'/images/icon.png','description':'News','timezone':'Asia/Shanghai'}}
        request(website,204,change,login['csrf_token'],'PATCH')
        request(website,409,change,login['csrf_token'],'PATCH')
        saved=json.loads(request(website))['data']['values']
        assert saved['description']=='News' and saved['timezone']=='Asia/Shanghai'
        if not args.api_only:
            html=request('/admin').decode()
            assert 'content="Editorial &lt;demo&gt;"' in html and 'rel="icon" href="/images/icon.png"' in html
        request(website,204,{'original':saved,'values':{'description':''}},login['csrf_token'],'PATCH')
        assert json.loads(request(website))['data']['values']['description']==''
        org=api+'organization'
        def create_node(kind, name, **fields):
            return json.loads(request(f'{org}/{kind}',201,dict(name=name,**fields),token))['data']['id']
        initial_org=json.loads(request(org))['data']
        assert not initial_org['departments'] and not initial_org['positions']
        default,=initial_org['companies']
        assert default['code']=='default' and default['enabled'] and default['is_default']
        first_company=default['id']
        first_path=f'{org}/companies/{first_company}'
        request(first_path,409,{},token,'DELETE')
        request(first_path+'/status',409,{'enabled':False},token,'PUT')
        request(first_path,200,{'name':'Head office'},token,'PUT')
        old_dept=create_node('departments','Headquarters')
        shared=create_node('positions','Legacy position')
        company=create_node('companies','Publishing')
        other_company=create_node('companies','External')
        company_leader=f'{org}/companies/{company}/leader'
        company_roster=f'{org}/companies/{company}/members'
        switch=f'{org}/companies/{company}/default'
        request(switch,422,{},token,'PUT')
        request(switch,204,{'original':first_company},token,'PUT')
        request(switch,409,{'original':first_company},token,'PUT')
        newsroom=create_node('departments','Newsroom')
        data=json.loads(request(org))['data']
        assert [c['id'] for c in data['companies'] if c['is_default']]==[company]
        assert next(c for c in data['companies'] if c['id']==first_company)['code']=='default'
        assert {d['id']:d['organization_id'] for d in data['departments']}=={old_dept:first_company,newsroom:company}
        request(f'{org}/members/2/{newsroom}/{shared}',422,{},token,'PUT')
        request(f'{org}/members/2/{old_dept}/{shared}',204,{},token,'PUT')
        request(f'{org}/members/2/{old_dept}/{shared}',204,{},token,'DELETE')
        assert any(e.get('action')=='set_default' and e['ids']==[first_company,company] for e in json.loads(request(api+'audit?event=admin.api.organization.default'))['data']['items'])
        request(first_path+'/default',204,{'original':company},token,'PUT')
        branch=create_node('departments','Local',organization_id=company,parent_id=newsroom)
        leaf=create_node('departments','Desk',organization_id=company,parent_id=branch)
        editor_position=create_node('positions','Editor',department_id=newsroom)
        reporter_position=create_node('positions','Reporter',department_id=leaf)
        scopes=json.loads(request(api+'roles/scopes'))['data']
        assert scopes['department_tree']
        desk=next(d for d in scopes['departments'] if d['id']==leaf)
        assert desk['parent_id']==branch and desk['organization_name']=='Publishing'
        parent_path=f'{org}/departments/{newsroom}'
        for invalid in (leaf,newsroom,999999,-1):
            request(parent_path,422,dict(name='Newsroom',parent_id=invalid),token,'PUT')
        request(parent_path,409,dict(name='Newsroom',organization_id=other_company),token,'PUT')
        request(parent_path,409,{},token,'DELETE')
        request(org+'/departments',422,dict(name='Bad',organization_id=other_company,parent_id=branch),token)
        leaf_path=f'{org}/departments/{leaf}'
        leader=leaf_path+'/leader'
        dept_status=leaf_path+'/status'
        request(parent_path+'/status',409,{'enabled':False},token,'PUT')
        request(dept_status,422,{'enabled':0},token,'PUT')
        request(dept_status,204,{'enabled':False},token,'PUT')
        request(org+'/departments',409,dict(name='Blocked',organization_id=company,parent_id=leaf),token)
        request(org+'/positions',409,dict(name='Blocked',department_id=leaf),token)
        request(org+f'/members/2/{leaf}/{reporter_position}',409,{},token,'PUT')
        assert leaf not in [d['id'] for d in json.loads(request(api+'roles/scopes'))['data']['departments']]
        assert not next(d for d in json.loads(request(org))['data']['departments'] if d['id']==leaf)['enabled']
        request(dept_status,204,{'enabled':True},token,'PUT')
        assert {e.get('action') for e in json.loads(request(api+'audit?event=admin.api.organization.status'))['data']['items'] if e['status']==204}=={'enable','disable'}
        company_status=f'{org}/companies/{other_company}/status'
        position_status=f'{org}/positions/{reporter_position}/status'
        request(f'{org}/companies/{company}/status',409,{'enabled':False},token,'PUT')
        for url in (company_status,position_status):
            request(url,422,{'enabled':False,'name':'Changed'},token,'PUT')
            request(url,204,{'enabled':False},token,'PUT')
        org_data=json.loads(request(org))['data']
        request(f'{org}/companies/{other_company}/default',409,{'original':first_company},token,'PUT')
        request(f'{org}/companies/{other_company}/leader',409,dict(original=0,leader_id=2),token,'PUT')
        assert [c['name'] for c in org_data['companies'] if not c['enabled']]==['External']
        assert [p['name'] for p in org_data['positions'] if not p['enabled']]==['Reporter']
        request(org+'/departments',409,dict(name='Blocked',organization_id=other_company),token)
        request(leaf_path,409,dict(name='Desk',organization_id=other_company,parent_id=0),token,'PUT')
        request(org+f'/members/2/{leaf}/{reporter_position}',409,{},token,'PUT')
        for url in (company_status,position_status):
            request(url,204,{'enabled':True},token,'PUT')
        events=json.loads(request(api+'audit?event=admin.api.organization.status'))['data']['items']
        for kind,record in [('company',other_company),('position',reporter_position)]:
            for action in ('enable','disable'):
                assert any(e.get('action')==f'{action}_{kind}' and e['record']==record for e in events)
        for bad in ({'leader_id':2},{'leader_id':-1,'original':0},{'leader_id':2,'original':0}):
            request(leader,422,bad,token,'PUT')
            request(company_leader,422,bad,token,'PUT')
        for bad in (-1,1000000,1.5):
            request(leaf_path,422,dict(name='Desk',sort_order=bad),token,'PUT')
        request(leaf_path,200,dict(name='Desk',sort_order=90),token,'PUT')
        for parent in (0,branch):
            request(leaf_path,200,dict(name='Desk',parent_id=parent),token,'PUT')
            request(leaf_path,200,dict(name='Desk'),token,'PUT')
            rows=json.loads(request(org))['data']['departments']
            assert next(row for row in rows if row['id']==leaf)['parent_id']==parent
            assert rows[-1]['id']==leaf and rows[-1]['sort_order']==90
        assert any(row['record']==leaf for row in json.loads(request(api+'audit?event=admin.api.organization.rename'))['data']['items'])
        with closing(sqlite3.connect(db)) as connection, connection:
            role=connection.execute("INSERT INTO admin_roles(name) VALUES ('scope-test')").lastrowid
            connection.execute('INSERT INTO admin_role_users(role_id,user_id) VALUES (?,1)',(role,))
            department=connection.execute("INSERT INTO admin_departments(name,organization_id) VALUES ('Alpha',0)").lastrowid
            position=connection.execute("INSERT INTO admin_positions(name,department_id) VALUES ('Desk',?)",(department,)).lastrowid
        scope_path=api+f'roles/{role}/scopes'
        effective=api+'roles/scopes/effective/'
        assert json.loads(request(actors+'?search=Reader'))['data']==[{'id':2,'name':'Reader'}]
        assert json.loads(request(actors+'?search=1'))['data'][0]['id']==1
        assert json.loads(request(actors+'?page=2&per_page=1'))['data']==[{'id':2,'name':'Reader'}]
        request(actors+'?search=%20',422)
        request(effective+'1',422,dict(operation='read',resource='todos'),token)
        request(scope_path,422,dict(operation='read',resource='todos',mode='own',departments=[]),login['csrf_token'],'PUT')
        request(directory+'/unknown',404)
        groups=api+'roles/groups'
        csrf=login['csrf_token']
        payload={'name':'Editors','code':'Editorial','description':'Team','enabled':True}
        request(groups,422,dict(payload,code='bad code'),csrf)
        key=json.loads(request(groups,201,payload,csrf))['data']['id']
        item=f'{groups}/{key}'
        members=item+'/members'
        request(groups,409,dict(payload,code='editorial'),csrf)
        request(members,422,{'ids':[1,1]},csrf,'PUT')
        request(members,404,{'ids':[1,999999]},csrf,'PUT')
        assert not json.loads(request(members))['data']
        request(members,204,{'ids':[1,2]},csrf,'PUT')
        assert json.loads(request(groups))['data'][0]['members']==2
        assert json.loads(request(members+'?search=Reader'))['data']==[{'id':2,'name':'Reader'}]
        assert not json.loads(request(item+'/candidates'))['data']
        with closing(sqlite3.connect(db)) as connection:
            assert not connection.execute('SELECT 1 FROM admin_role_users WHERE user_id=2').fetchone()
        request(item,409,None,csrf,'DELETE')
        snapshot_group=dict(payload,code='editorial')
        request(item,200,dict(payload,enabled=False,original=snapshot_group),csrf,'PUT')
        request(item,409,dict(payload,name='Stale',original=snapshot_group),csrf,'PUT')
        assert json.loads(request(api+'audit?event=admin.api.groups.update'))['data']['items'][0]['status']==409
        request(item,422,dict(payload,original=None),csrf,'PUT')
        request(members,409,{'ids':[2,999999]},csrf,'DELETE')
        assert json.loads(request(groups))['data'][0]['members']==2
        team=dict(payload,name='Archive',code='archive',enabled=False)
        dest=json.loads(request(groups,201,team,csrf))['data']['id']
        archive=f'{groups}/{dest}'
        for bad in ('page=0','per_page=101','enabled=2','search='+'a'*101):
            request(groups+'?'+bad,422)
        for page,ids in [(1,[dest]),(2,[key]),(3,[])]:
            result=json.loads(request(groups+f'?page={page}&per_page=1&enabled=0'))
            assert result['meta']['total']==2 and [r['id'] for r in result['data']]==ids
        for term in ('EDITORIAL','ditors'):
            result=json.loads(request(groups+f'?page=1&member_id=2&enabled=0&search={term}'))
            assert result['meta']['total']==1 and result['data'][0]==dict(snapshot_group,id=key,enabled=False,members=2)
        for term in ('_', '%25', '!'):
            assert not json.loads(request(groups+'?search='+term))['data']
        move=f'{item}/transfer/{dest}'
        request(groups+'?member_id=0',422)
        request(f'{item}/transfer/{key}',422,{'ids':[1]},csrf)
        request(move,409,{'ids':[1]},csrf)
        request(archive,200,dict(team,enabled=True),csrf,'PUT')
        request(move,409,{'ids':[1,999999]},csrf)
        request(archive+'/members',204,{'ids':[2]},csrf,'PUT')
        directory_path=api+'roles/members?group_id='
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute("UPDATE users SET created_at='2024-02-29 23:59:59.999' WHERE id=2")
        member_dates=api+'roles/members?'
        for dates,expected in [('created_from=2024-02-29&created_through=2024-02-29',[2]),('created_from=2024-03-01',[]),('created_through=2024-02-28',[]),(f'group_id={dest}&created_from=2024-02-29&status=unassigned',[2])]:
            assert [r['id'] for r in json.loads(request(member_dates+dates))['data']['items']]==expected
        for invalid in ('created_from=2023-02-29','created_through=2024-03-01T00:00:00','created_from=2024-03-01&created_through=2024-02-29'):
            request(member_dates+invalid,422)
        for bad in ('-1','unknown','999999'):
            request(directory_path+bad,422)
        assert json.loads(request(directory_path+'0'))['meta']['total']==0
        matching=json.loads(request(directory_path+str(key)+'&search=Reader&status=unassigned&per_page=1'))
        assert matching['meta']['total']==1 and matching['data']['items'][0]['group_ids']==[key,dest]
        assert not next(g for g in matching['data']['groups'] if g['id']==key)['enabled']
        assert not matching['data']['items'][0]['role_ids']
        jobs=org+f'/members/2/{leaf}/{reporter_position}'
        request(jobs,204,{},csrf,'PUT')
        request(position_status,409,{'enabled':False},csrf,'PUT')
        request(dept_status,409,{'enabled':False},csrf,'PUT')
        second_position=create_node('positions','Proofreader',department_id=leaf)
        extra_job=org+f'/members/2/{leaf}/{second_position}'
        request(extra_job,204,{},csrf,'PUT')
        primary=org+'/users/2/primary'
        first_post=dict(department=leaf,position=reporter_position)
        second_post=dict(department=leaf,position=second_position)
        select_post=dict(original=None,primary=first_post)
        request(org+'/users/1/primary',403,select_post,csrf,'PUT')
        for invalid in ({},dict(primary=first_post),dict(select_post,user=1),dict(select_post,primary=dict(first_post,position=0)),dict(select_post,primary=None)):
            request(primary,422,invalid,csrf,'PUT')
        request(primary,409,dict(select_post,primary=dict(department=newsroom,position=editor_position)),csrf,'PUT')
        request(primary,204,select_post,csrf,'PUT')
        request(primary,409,dict(original=None,primary=second_post),csrf,'PUT')
        request(primary,204,dict(original=first_post,primary=second_post),csrf,'PUT')
        assert json.loads(request(org+'?user=2'))['data']['assignments']==[dict(first_post,primary=False),dict(second_post,primary=True)]
        roster_users=org+'/users?with_assignments=1&search=Reader&per_page=1&assignment='
        for scope in (f'companies:{company}',f'departments:{newsroom}',f'positions:{second_position}'):
            page_data=json.loads(request(roster_users+scope))
            assert page_data['meta']['total']==1 and page_data['data']==[dict(id=2,name='Reader',assignments=[dict(first_post,primary=False),dict(second_post,primary=True)])]
        assert json.loads(request(roster_users+f'companies:{other_company}'))['meta']['total']==0
        request(roster_users+'positions:999999',422)
        request(org+'/users?with_assignments=yes',422)
        request(primary,204,dict(original=second_post,primary=None),csrf,'PUT')
        request(primary,204,select_post,csrf,'PUT')
        changed=json.loads(request(api+'audit?event=admin.api.organization.primary'))['data']['items']
        assert any(r.get('action')=='change_primary' and r['user']==2 and r['ids']==[leaf,reporter_position,leaf,second_position] for r in changed)
        request(leader,204,dict(leader_id=2,original=0),csrf,'PUT')
        request(f'{org}/companies/{other_company}/leader',422,dict(leader_id=2,original=0),csrf,'PUT')
        request(company_leader,204,dict(leader_id=2,original=0),csrf,'PUT')
        request(company_leader,409,dict(leader_id=0,original=0),csrf,'PUT')
        request(leader,409,dict(leader_id=0,original=0),csrf,'PUT')
        request(parent_path+'/leader',422,dict(leader_id=2,original=0),csrf,'PUT')
        lead=next(d for d in json.loads(request(org))['data']['departments'] if d['id']==leaf)
        assert lead['leader_id']==2 and lead['leader_name']=='Reader'
        with closing(sqlite3.connect(db)) as connection:
            assert not connection.execute('SELECT 1 FROM admin_role_users WHERE user_id=2').fetchone()
        roster_url=org+f'/departments/{leaf}/members'
        nodes=json.loads(request(org))['data']
        assert next(c['leader_name'] for c in nodes['companies'] if c['id']==company)=='Reader'
        for kind,node,count in [('companies',company,1),('companies',other_company,0),('departments',leaf,1),('departments',branch,0),('positions',reporter_position,1),('positions',second_position,1)]:
            assert next(i['members'] for i in nodes[kind] if i['id']==node)==count
            listed=json.loads(request(f'{org}/{kind}/{node}/members?per_page=1'))
            assert listed['meta']['total']==count and listed['data']==([{'id':2,'name':'Reader'}] if count else [])
        assert not json.loads(request(roster_url+'?search=1'))['data']
        assert json.loads(request(roster_url+'?search=Reader'))['meta']['total']==1
        request(roster_url+'?page=0',422)
        request(org+'/positions/999999/members',404)
        assert json.loads(request(company_roster+'?search=Reader'))['meta']['total']==1
        request(org+'/companies/999999/members',404)
        request(extra_job,204,{},csrf,'DELETE')
        request(jobs,409,{},csrf,'DELETE')
        replacement=dict(organization=company,department=leaf,position=second_position)
        old=dict(replacement,position=reporter_position)
        new_job=dict(organization=company,department=newsroom,position=editor_position)
        for invalid in ({},old,dict(replacement,position=0),dict(replacement,organization=True),dict(replacement,user=1)):
            request(jobs,422,invalid,csrf,'PATCH')
        request(org+f'/members/1/{leaf}/{reporter_position}',403,replacement,csrf,'PATCH')
        request(jobs,409,new_job,csrf,'PATCH')
        request(jobs,204,replacement,csrf,'PATCH')
        request(jobs,409,replacement,csrf,'PATCH')
        assert json.loads(request(org+'?user=2'))['data']['assignments']==[dict(second_post,primary=True)]
        request(extra_job,204,old,csrf,'PATCH')
        history=json.loads(request(api+'audit?event=admin.api.organization.transfer'))['data']['items']
        assert any(r.get('action')=='transfer_assignment' and r['user']==2 and r['department']==leaf and r['position']==reporter_position and r['ids']==[company,leaf,second_position] for r in history)
        request(leader,204,dict(leader_id=0,original=2),csrf,'PUT')
        request(jobs,409,{},csrf,'DELETE')
        events=json.loads(request(api+'audit?event=admin.api.organization.leader'))['data']['items']
        assert all(any(e.get('action')==action and e['record']==leaf and e['ids']==[2] for e in events) for action in ('set_leader','clear_leader'))
        request(org+f'/positions/{second_position}',204,{},csrf,'DELETE')
        request(org+f'/members/2/{newsroom}/{editor_position}',204,{},csrf,'PUT')
        assert json.loads(request(company_roster))['meta']['total']==1
        assigned=directory_path+str(dest)+'&assignment='
        for filt in (f'companies:{company}',f'departments:{newsroom}',f'departments:{branch}',f'positions:{reporter_position}'):
            result=json.loads(request(assigned+filt))
            assert result['meta']['total']==1 and len(result['data']['items'][0]['assignments'])==2
        assert json.loads(request(assigned+f'companies:{other_company}'))['meta']['total']==0
        for bad in ('positions:999999','departments:0','users:1','1'):
            request(assigned+bad,422)
        request(jobs,204,{},csrf,'DELETE')
        assert not json.loads(request(roster_url))['data']
        assert json.loads(request(assigned+f'departments:{branch}'))['meta']['total']==0
        request(org+f'/members/2/{newsroom}/{editor_position}',409,{},csrf,'DELETE')
        request(company_leader,204,dict(leader_id=0,original=2),csrf,'PUT')
        entries=json.loads(request(api+'audit?event=admin.api.organization.company_leader'))['data']['items']
        assert all(any(e.get('action')==action and e['record']==company and e['ids']==[2] for e in entries) for action in ('set_leader','clear_leader'))
        request(org+f'/members/2/{newsroom}/{editor_position}',204,{},csrf,'DELETE')
        request(move,409,{'ids':[1,2]},csrf)
        assert len(json.loads(request(members))['data'])==2
        assert len(json.loads(request(groups+'?member_id=1'))['data'])==1
        request(archive+'/members',204,{'ids':[2]},csrf,'DELETE')
        request(move,204,{'ids':[1,2]},csrf)
        assert json.loads(request(directory_path+str(key)))['meta']['total']==0
        assert [g['id'] for g in json.loads(request(groups+'?member_id=2'))['data']]==[dest]
        assert len(json.loads(request(archive+'/members'))['data'])==2
        with closing(sqlite3.connect(db)) as connection:
            assert not connection.execute('SELECT 1 FROM admin_role_users WHERE user_id=2').fetchone()
        transfers=json.loads(request(api+'audit?event=admin.api.groups.transfer'))['data']['items']
        assert any(r['record']==key and r['destination']==dest and r.get('ids')==[1,2] and r['status']==204 for r in transfers)
        request(members,409,{'ids':[2]},csrf,'PUT')
        request(item,204,None,csrf,'DELETE')
        request(members,404)
        audit_rows=json.loads(request(api+'audit?event=admin.api.groups.attach'))['data']['items']
        assert any(r.get('ids')==[1,2] and r['record']==key and r['status']==204 for r in audit_rows)
        if args.page:
            page = request('/admin/briefing', 404 if args.api_only else 200)
            if not args.api_only:
                assert '<title>编辑部</title>' in page.decode() and b'data-primary="#00796b"' in page
            assert any(item['resource'] == 'briefing' for item in json.loads(request(api + 'menus'))['data'])
            blocks = json.loads(request(api + 'schemas/briefing'))['data']['blocks']
            assert blocks == [{'type': 'details', 'title': '当前账号', 'items': [['用户编号', '1']]}]
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.pages.briefing.view'")
            request(api + 'schemas/briefing', 403)
            assert all(item['resource'] != 'briefing' for item in json.loads(request(api + 'menus'))['data'])
        assert 'admin.users.export' in json.loads(request(api+'me'))['data']['abilities']
        packages=[p['name'] for p in json.loads(request(api+'dashboard/packages'))['data']]
        assert packages.count('openrust-admin')==1 and 'module-admin' not in packages, packages
        assert {'openrust-settings','openrust-activitylog','openrust-sms','openrust-horizon','openrust-pulse','openrust-telescope'} <= set(packages), packages
        if not args.inbox:
            assert json.loads(request(api+'notifications'))['data']==[]
        if args.inbox:
            messages = json.loads(request(api + 'notifications?unread=1'))['data']
            assert len(messages) == 1 and messages[0]['title'] == '后台任务完成' and 'internal' not in messages[0]
            request(api + 'notifications/' + messages[0]['id'] + '/read', 204, {}, login['csrf_token'], 'PUT')
            assert not json.loads(request(api + 'notifications?unread=1'))['data']
        audit = json.loads(request(api + 'audit?event=admin.api.login'))['data']
        if not args.fortify:
            entry = audit['items'][0]
            assert entry['event'] == 'admin.api.login' and entry['actor'] == '1' and entry['status'] == 200
            assert entry['ip']=='127.0.0.1',entry
            assert json.loads(request(api+'roles/members?search=2'))['data']['items'][0]['last_login'] is None
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,?)',(role,'admin.access'))
                connection.execute('INSERT INTO admin_role_users(role_id,user_id) VALUES (?,2)',(role,))
            previous_client=client
            client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
            try:
                guest=json.loads(request(api+'session'))['data']
                response=json.loads(request(api+'login',200,dict(credentials,email='reader@example.test'),guest['csrf_token']))['data']
                request(api+'audit?event=admin.api.login&actor=2',403)
                request(api+'me/activity?actor=1',422)
                personal=json.loads(request(api+'me/activity'))['data']['items']
                assert personal and all(r['actor']=='2' for r in personal)
                assert any(r['event']=='admin.api.login' for r in personal)
                if args.database_sessions:
                    with closing(sqlite3.connect(db)) as connection, connection:
                        assert connection.execute("UPDATE sessions SET user_id=2,user_agent='foreign device' WHERE user_id=1").rowcount==1
                    try:
                        own=json.loads(request(api+'me/devices'))['data']['items']
                        assert len(own)==1 and own[0]['current']
                    finally:
                        with closing(sqlite3.connect(db)) as connection, connection:
                            connection.execute("UPDATE sessions SET user_id=1 WHERE user_agent='foreign device'")
                request(api+'logout',204,{},response['csrf_token'])
            finally:
                client=previous_client
                with closing(sqlite3.connect(db)) as connection, connection:
                    connection.execute('DELETE FROM admin_role_users WHERE role_id=? AND user_id=2',(role,))
                    connection.execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.access'",(role,))
            history=json.loads(request(api+'audit?event=admin.api.login&actor=2'))['data']['items']
            assert len(history)==1 and history[0]['ip']=='127.0.0.1'
            assert json.loads(request(api+'roles/members?search=2'))['data']['items'][0]['last_login']==dict(created_at=history[0]['created_at'],ip='127.0.0.1')
        assert all(value not in json.dumps(audit) for value in [credentials['email'], credentials['password'], token])
        path = api + 'settings/ui_brand'
        original = json.loads(request(path))['data']['values']
        png=base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=')
        def upload_image(content=png,status=201,folder=None):
            body=b'--image-test\r\nContent-Disposition: form-data; name="file"; filename="brand-test.png"\r\nContent-Type: image/png\r\n\r\n'+content+b'\r\n--image-test--\r\n'
            req=urllib.request.Request(base+api+'media'+('' if folder is None else f'?folder_id={folder}'),body,{'Content-Type':'multipart/form-data; boundary=image-test','X-CSRF-TOKEN':login['csrf_token'],'Accept':'application/json'})
            try:
                result=client.open(req,timeout=5)
            except urllib.error.HTTPError as error:
                assert error.code==status and 'file' in json.load(error)['errors']
                return
            with result:
                assert result.status==status
                return json.load(result)['data']['id']
        uploads=api+'settings/ui_uploads'
        baseline=json.loads(request(uploads))['data']['values']
        assert baseline['disk']=='local'
        for invalid in [dict(disk='public'),dict(disk='other'),dict(directory='../public'),dict(max_kib=5121),dict(jpeg=False,png=False,webp=False,pdf=False)]:
            request(uploads,422,dict(original=baseline,values=invalid),token,'PATCH')
        target=root/'storage/app/private/admin'
        target.mkdir(parents=True,exist_ok=True)
        (target/'blocked').write_bytes(b'file')
        bad=dict(original=baseline,values=dict(directory='blocked'))
        request(uploads+'/test',503,bad,token)
        request(uploads,503,bad,token,'PATCH')
        draft=dict(original=baseline,values=dict(directory='news',max_kib=1,png=False))
        request(uploads+'/test',204,draft,token)
        assert not list((target/'news').iterdir())
        assert json.loads(request(uploads))['data']['values']==baseline
        request(uploads,204,draft,token,'PATCH')
        request(uploads,409,draft,token,'PATCH')
        policy=json.loads(request(api+'media/policy'))['data']
        assert policy==dict(max_kib=1,extensions=['jpg','jpeg','webp','pdf'])
        upload_image(status=422)
        current=dict(baseline,**draft['values'])
        request(uploads,204,dict(original=current,values={'png':True}),token,'PATCH')
        upload_image(png+b'x'*1024,422)
        upload_started=int(time.time())
        image_id=upload_image()
        assert len(list((target/'news/1').iterdir()))==1
        request(uploads+'/reset',204,dict(original=dict(current,png=True)),token)
        assert request(api+f'media/{image_id}')==png
        assert any(r['status']==204 for r in json.loads(request(api+'audit?event=admin.api.settings.ui_uploads.test'))['data']['items'])
        image=f'media:{image_id}'
        public=api+f'branding/{image_id}'
        private=api+f'media/{image_id}'
        import struct,zlib
        def chunk(tag,data):
            return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data))
        wide=png[:8]+chunk(b'IHDR',struct.pack('>IIBBBBB',384,128,8,2,0,0,0))+chunk(b'IDAT',zlib.compress((b'\0'+b'\xff\0\0'*192+b'\0\xff\0'*192)*128))+chunk(b'IEND',b'')
        source_id=upload_image(wide)
        source_path=api+f'media/{source_id}'
        def dimensions(content):
            assert content[:8]==png[:8]
            return struct.unpack('>II',content[16:24])
        assert dimensions(request(source_path+'/thumbnail'))==(192,64)
        region=dict(x=192,y=0,width=192,height=128)
        for bad in [dict(region,x=193),dict(region,width=0),dict(region,y=-1),dict(region,user_id=2)]:
            request(source_path+'/crop',422,bad,token)
        copy_id=json.loads(request(source_path+'/crop',201,region,token))['data']['id']
        assert dimensions(request(api+f'media/{copy_id}'))==(192,128) and request(source_path)==wide
        assert any(e.get('ids')==[copy_id] for e in json.loads(request(api+'audit?event=admin.api.media.crop'))['data']['items'])
        request(api+'media',204,dict(ids=[source_id,copy_id]),token,'DELETE')
        request(source_path+'/thumbnail',404)
        request(uploads,204,dict(original=baseline,values=dict(png=False)),token,'PATCH')
        request(private+'/crop',422,dict(x=0,y=0,width=1,height=1),token)
        request(uploads+'/reset',204,dict(original=dict(baseline,png=False)),token)
        for invalid in [dict(minutes=0),dict(minutes=61),dict(minutes=5,public=True)]:
            request(private+'/link',422,invalid,token)
        deadline=int(time.time())+900
        link=json.loads(request(private+'/link',200,dict(minutes=15),token))['data']
        signed=link['url']
        assert signed.startswith(private+'/temporary?') and deadline<=link['expires_at']<=int(time.time())+900
        assert request(signed)==png
        request(private+'/temporary',403)
        request(signed+'&extra=1',403)
        guest=urllib.request.Request(base+signed,headers={'Accept':'application/json'})
        try:
            urllib.request.urlopen(guest,timeout=5).close()
            raise AssertionError('guest downloaded private media')
        except urllib.error.HTTPError as error:
            assert error.code==401
        issued=json.loads(request(api+'audit?event=admin.api.media.link'))['data']['items']
        assert any(e['record']==image_id and e['actor']=='1' and e['status']==200 for e in issued)
        assert 'signature' not in json.dumps(issued)
        def library(filters):
            return json.loads(request(api+'media?'+filters))['meta']['total']
        attachment=json.loads(request(api+'media'))['data'][0]
        assert (attachment['width'],attachment['height'])==(1,1)
        stamp=attachment['uploaded_at']
        assert upload_started<=stamp<=int(time.time())
        assert library(f'uploaded_from={stamp}&uploaded_before={stamp+1}&type=image')==1
        assert library(f'uploaded_before={stamp}')==library(f'uploaded_from={stamp+1}')==0
        for invalid in ['uploaded_from=-1','uploaded_before=bad','uploaded_from=5&uploaded_before=5','uploaded_from=6&uploaded_before=5']:
            request(api+'media?'+invalid,422)
        for invalid in ['user_id=0','user_id=abc','usage=unknown','type=html']:
            request(api+'media?'+invalid,422)
        assert library('user_id=1&type=image&usage=unused&search=brand-test')==1
        assert library('user_id=2')==library('usage=used')==library('type=pdf')==0
        request(public,404)
        with closing(sqlite3.connect(db)) as connection, connection:
            admin_role=connection.execute("SELECT id FROM admin_roles WHERE name='administrator'").fetchone()[0]
            connection.execute('UPDATE admin_media SET user_id=2 WHERE id=?',(image_id,))
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.media.manage_all'")
        bind={'original':original,'values':{'logo':image}}
        assert library('user_id=2&usage=unused')==0
        assert library(f'uploaded_from={stamp}')==0
        request(signed,404)
        request(private+'/thumbnail',404)
        request(private+'/crop',404,region,token)
        request(private+'/link',404,dict(minutes=1),token)
        request(path,404,bind,login['csrf_token'],'PATCH')
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute('UPDATE admin_media SET user_id=1 WHERE id=?',(image_id,))
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.media.view'")
        request(path,403,bind,login['csrf_token'],'PATCH')
        request(api+'media?usage=used',403)
        request(signed,403)
        request(private+'/thumbnail',403)
        request(private+'/crop',403,region,token)
        request(private+'/link',403,dict(minutes=1),token)
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.executemany('INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,?)',[(admin_role,'admin.media.manage_all'),(admin_role,'admin.media.view')])
        request(path,404,{'original':original,'values':{'logo':image,'background':'media:999999'}},login['csrf_token'],'PATCH')
        request(public,404)
        assert original['layout']=='side' and original['watermark'] is False
        change = {'original':original,'values':{'title':'研发 <后台>', 'primary':'#189456','logo':image,'background':image,'layout':'mixed','watermark':True}}
        for invalid in [dict(layout='floating'),dict(watermark='yes')]:
            request(path,422,dict(original=original,values=invalid),token,'PATCH')
        request(path, 422, {'original':original,'values':{'primary':'#123'}}, login['csrf_token'], 'PATCH')
        request(path, 204, change, login['csrf_token'], 'PATCH')
        request(path, 409, change, login['csrf_token'], 'PATCH')
        assert json.loads(request(path))['data']['values'] == change['values']
        with urllib.request.urlopen(base+public,timeout=5) as response:
            assert response.read()==png and response.headers['Content-Type']=='image/png' and response.headers['Cache-Control']=='no-store'
        refs=json.loads(request(api+'media?type=image&search=brand-test'))['data'][0]['references']
        assert sorted(refs)==['ui_brand.background','ui_brand.logo']
        assert library('usage=used&type=image')==1 and library('usage=unused')==0
        folders=api+'media/folders'
        for invalid in ['..','a/b','   ','a'*81]:
            request(folders,422,dict(name=invalid),token)
        request(api+'media?folder_id=-1',422)
        fid=json.loads(request(folders,201,dict(name='Logos'),token))['data']['id']
        folder_path=folders+f'/{fid}'
        request(folders,409,dict(name=' Logos '),token)
        request(folder_path,200,dict(name='Identity'),token,'PUT')
        assert json.loads(request(folders))['data']==[dict(id=fid,user_id=1,name='Identity')]
        second=upload_image(folder=fid)
        assert library(f'folder_id={fid}')==library('folder_id=0')==1
        request(folder_path+'/move',422,dict(ids=[image_id,image_id]),token)
        request(folder_path+'/move',404,dict(ids=[image_id,999999]),token)
        assert library('folder_id=0')==1
        request(folder_path+'/move',204,dict(ids=[image_id,second]),token)
        assert library(f'folder_id={fid}')==2 and library(f'folder_id={fid}&usage=used')==1
        assert json.loads(request(api+f'media?folder_id={fid}&usage=used'))['data'][0]['uploaded_at']==stamp
        assert request(public)==request(private)==request(signed)==png
        request(folder_path,409,{},token,'DELETE')
        events=json.loads(request(api+'audit?event=admin.api.media.folders.move'))['data']['items']
        assert any(e.get('destination')==fid and e.get('ids')==[image_id,second] and e['actor']=='1' for e in events)
        request(folders+'/0/move',204,dict(ids=[image_id,second]),token)
        request(folder_path,204,{},token,'DELETE')
        request(folder_path+'/move',404,dict(ids=[image_id]),token)
        media=api+'media'
        cleanup=media+'/cleanup'
        def delete_files(ids,status):
            return request(media,status,dict(ids=ids),token,'DELETE')
        delete_files([second,image_id],409)
        delete_files([second,second],422)
        delete_files([second,999999],404)
        assert request(private)==request(f'{media}/{second}')==png
        third=upload_image()
        with closing(sqlite3.connect(db)) as connection, connection:
            paths=[root/'storage/app/private'/connection.execute('SELECT path FROM admin_media WHERE id=?',(key,)).fetchone()[0] for key in (second,third)]
            connection.execute("CREATE TRIGGER refuse_media BEFORE DELETE ON admin_media BEGIN SELECT RAISE(ABORT,'fixture'); END")
        delete_files([second,third],500)
        assert all(path.read_bytes()==png for path in paths) and json.loads(request(cleanup))['data']==[]
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute('DROP TRIGGER refuse_media')
        blocked=paths[1]
        blocked.rename(blocked.with_suffix('.saved'))
        blocked.mkdir()
        assert json.loads(delete_files([second,third],202))['data']==dict(pending=[third])
        assert not paths[0].exists() and json.loads(request(cleanup))['data']==[third]
        request(f'{media}/{third}',404)
        blocked.rmdir()
        blocked.with_suffix('.saved').rename(blocked)
        request(cleanup,404,dict(ids=[second,third]),token)
        assert blocked.read_bytes()==png
        request(cleanup,204,dict(ids=[third]),token)
        assert not blocked.exists() and json.loads(request(cleanup))['data']==[]
        events=json.loads(request(api+'audit?event=admin.api.media.bulk_delete'))['data']['items']
        assert any(e.get('ids')==[second,third] and e['status']==202 for e in events)
        assert not any('brand-test.png' in str(e) for e in events)
        request(private,409,{},login['csrf_token'],'DELETE')
        current_site=json.loads(request(website))['data']['values']
        request(website,204,{'original':current_site,'values':{'icon':image}},login['csrf_token'],'PATCH')
        log = json.loads(request(api + 'audit?event=admin.api.settings.ui_brand.update'))['data']['items']
        assert any(row['actor']=='1' and row['status']==204 for row in log)
        if not args.api_only:
            html = request('/admin/settings').decode()
            assert '<title>研发 &lt;后台&gt;</title>' in html and 'data-primary="#189456"' in html
            assert 'data-layout="mixed"' in html and 'data-watermark="true"' in html
            assert f'data-logo="{public}"' in html and f'data-background="{public}"' in html and f'rel="icon" href="{public}"' in html
        assert json.loads(request(path))['data']['resettable']
        def snapshot(data):
            return dict(original=data['values'],revision=data['revision'])
        brand=json.loads(request(path))['data']
        assert brand['parameters']['logo']==dict(default='',overridden=True,locked=False)
        request(path+'/reset/hidden',404,snapshot(brand),token)
        request(path+'/reset/logo',422,dict(original=brand['values']),token)
        request(path+'/reset/logo',204,snapshot(brand),token)
        updated=json.loads(request(path))['data']
        assert updated['values']==dict(change['values'],logo='')
        assert not updated['parameters']['logo']['overridden']
        assert sorted(json.loads(request(api+'media?type=image'))['data'][0]['references'])==['ui_brand.background','website.icon']
        assert request(public)==png
        request(path,204,dict(snapshot(updated),values={'logo':image}),token,'PATCH')
        request(path+'/reset/logo',409,snapshot(brand),token)
        request(path,409,dict(snapshot(brand),values={'title':'stale'}),token,'PATCH')
        events=json.loads(request(api+'audit?event=admin.api.settings.ui_brand.reset_parameter'))['data']['items']
        assert any(r['status']==204 and r['action']=='logo' for r in events)
        request(path+'/reset',422,change,login['csrf_token'])
        request(path+'/reset',409,{'original':original},login['csrf_token'])
        request(path+'/reset',204,{'original':change['values']},login['csrf_token'])
        assert json.loads(request(path))['data']['values']==original
        assert request(public)==png
        request(private,409,{},login['csrf_token'],'DELETE')
        # 同一文件可以同时是公开图标和私有头像，移除最后一个公开引用应立即撤销公开链接。
        avatar_path=api+'me/avatar'
        request(avatar_path,404 if args.fortify else 204,dict(original=None,media_id=image_id),token,'PUT')
        assert request(public)==png
        request(website,204,{'original':dict(current_site,icon=image),'values':{'icon':''}},login['csrf_token'],'PATCH')
        request(public,404)
        if not args.fortify:
            assert dimensions(request(api+f'avatars/1/{image_id}'))==(1,1)
            replacement=upload_image(wide)
            request(avatar_path,204,dict(original=image_id,media_id=replacement),token,'PUT')
            request(api+f'avatars/1/{image_id}',404)
            assert dimensions(request(api+f'avatars/1/{replacement}'))==(192,64)
            request(avatar_path,409,dict(original=image_id,media_id=None),token,'PUT')
            request(avatar_path,204,dict(original=replacement,media_id=None),token,'PUT')
            request(api+f'media/{replacement}',204,{},token,'DELETE')
        assert library('usage=unused')==1 and library('usage=used')==0
        request(public,404)
        assert request(private)==png
        if not args.browser:
            request(private,204,{},login['csrf_token'],'DELETE')
        log=json.loads(request(api+'audit?event=admin.api.settings.ui_brand.reset'))['data']['items']
        assert any(r['actor']=='1' and r['status']==204 for r in log)
        if not args.api_only:
            assert '研发 &lt;后台&gt;' not in request('/admin').decode()
        security=api+'settings/ui_security'
        mail=api+'settings/ui_mail'
        sms=api+'settings/ui_sms'
        sms_data=json.loads(request(sms))['data']
        assert 'profiles' in sms_data['context'] and not any(driver=='log' for _,driver in sms_data['context']['profiles'])
        request(sms,422,dict(snapshot(sms_data),values=dict(enabled=True,profile='log')),token,'PATCH')
        send=mail+'/send-test'
        mail_data=json.loads(request(mail))['data']
        assert next(f for f in mail_data['fields'] if f['name']=='from_address')['kind']=='email'
        assert mail_data['values']==dict(enabled=False,from_address='default@example.test',from_name='Host')
        if args.api_only:
            request(send,409,dict(revision=mail_data['revision']),token)
        else:
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_mail.update'")
            request(send,403,dict(revision=mail_data['revision']),token)
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.settings.ui_mail.update')",(admin_role,))
        for invalid in [dict(from_address='invalid'),dict(password='not-allowed'),dict(host='not-allowed')]:
            request(mail,422,dict(snapshot(mail_data),values=invalid),token,'PATCH')
        sender=dict(enabled=True,from_name='Editorial',from_address='team@example.test')
        request(mail,204,dict(snapshot(mail_data),values=sender),token,'PATCH')
        saved_mail=json.loads(request(mail))['data']
        assert saved_mail['values']==sender
        test_message=dict(revision=saved_mail['revision'])
        request(send,422,dict(test_message,to='reader@example.test'),token)
        assert not smtp.messages
        if not args.browser:
            request(send,502 if args.api_only else 204,test_message,token)
        security_data=json.loads(request(security))['data']
        defaults=security_data['values']
        assert defaults==dict(allow_registration=True,password_min=6,password_composition='length',attempts=5,decay_seconds=60,session_minutes=0,login_mode='configured',password_login=True,login_captcha=False,email_code=False,sms_code=False,code_ttl=300,code_interval=60,code_daily=10,code_attempts=5)
        if not args.fortify:
            assert security_data['context']['registration_routes']==[]
            request('/register',404)
        change=dict(snapshot(security_data),values={'allow_registration':False})
        with closing(sqlite3.connect(db)) as conn,conn:
            assert conn.execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.settings.ui_security.update'",(admin_role,)).rowcount==1
        request(security,403,change,token,'PATCH')
        assert json.loads(request(security))['data']['values']==defaults
        with closing(sqlite3.connect(db)) as conn,conn:
            conn.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.settings.ui_security.update')",(admin_role,))
        request(security,422,dict(change,values={'allow_registration':'open'}),token,'PATCH')
        request(security,204,change,token,'PATCH')
        closed=json.loads(request(security))['data']
        assert closed['values']==dict(defaults,allow_registration=False)
        request(security+'/reset/allow_registration',204,snapshot(closed),token)
        security_data=json.loads(request(security))['data']
        assert security_data['values']==defaults
        for minutes in [-1,1,4,1441,True]:
            request(security,422,dict(original=defaults,values={'session_minutes':minutes}),token,'PATCH')
        for invalid in [dict(password_login=False),dict(sms_code=True),dict(code_interval=15),dict(code_ttl=601),dict(code_attempts=6),dict(code_ttl=60,code_interval=120),dict(code_daily=21)]:
            request(security,422,dict(original=defaults,values=invalid),token,'PATCH')
        assert security_data['context']['host_login']==bool(args.fortify)
        first=security_data
        assert first['parameters']['attempts']==dict(default=5,overridden=False,locked=False)
        request(security,204,dict(snapshot(first),values={'attempts':5}),token,'PATCH')
        same=json.loads(request(security))['data']
        assert same['values']==defaults and same['parameters']['attempts']['overridden']
        request(security,409,dict(snapshot(first),values={'login_mode':'email'}),token,'PATCH')
        request(security+'/reset/attempts',409,snapshot(first),token)
        request(security+'/reset/attempts',204,snapshot(same),token)
        for invalid in [dict(password_min=5),dict(password_min=33),dict(password_composition='unknown'),dict(attempts=0),dict(decay_seconds=901),dict(login_mode='phone'),dict(login_mode='none'),dict(login_mode=''),dict(login_mode='username_phone')]:
            request(security,422,dict(original=defaults,values=invalid),token,'PATCH')
        strict=dict(defaults,password_min=20,password_composition='strong',attempts=2,decay_seconds=120,login_mode='email_username')
        request(security,204,dict(original=defaults,values=strict),token,'PATCH')
        assert json.loads(request(api+'session'))['data']['login_fields']==session['login_fields']
        assert json.loads(request(api+'me'))['data']['password_min']==20
        assert json.loads(request(api+'me'))['data']['password_composition']=='strong'
        if not args.fortify:
            for endpoint,method,fields in [('me/password','PUT',dict(current_password=credentials['password'])),('roles/members','POST',dict(name='Example',email='short@example.test',role_id=role))]:
                for weak in ['Example-123456','ExampleWithoutSymbols1234']:
                    rejected=json.loads(request(api+endpoint,422,dict(fields,password=weak,password_confirmation=weak),token,method))
                    assert 'password' in rejected['errors'] and weak not in json.dumps(rejected),rejected
            previous_client=client
            client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
            try:
                guest=json.loads(request(api+'session'))['data']
                for status in (401,401,429):
                    request(api+'login',status,dict(email='reader@example.test',password='wrong'),guest['csrf_token'])
            finally:
                client=previous_client
            failed_login=json.loads(request(api+'audit?event=admin.api.login'))['data']['items'][0]
            assert failed_login['status']==429 and failed_login['actor'] is None and failed_login['ip']=='127.0.0.1'
            assert json.loads(request(api+'audit?event=admin.api.login&actor=2'))['data']['items']==history
            stamp=failed_login['created_at']//1000
            limited=api+'audit?event=admin.api.login&status=429'
            assert json.loads(request(limited+f'&created_from={stamp}&created_before={stamp+1}'))['data']['items']==[failed_login]
            for extra in (f'&created_before={stamp}',f'&created_from={stamp+1}','&actor=2'):
                assert not json.loads(request(limited+extra))['data']['items']
            for invalid in ('status=99','status=600','status=bad','created_from=-1','created_before=bad','created_from=1&created_before=1'):
                request(api+'audit?'+invalid,422)
            records=json.loads(request(api+'audit?status=204'))['data']
            assert len(records['items'])==20 and records['next']
            more=json.loads(request(api+'audit?status=204&before='+str(records['next'])))['data']['items']
            assert more and all(e['status']==204 for e in records['items']+more) and more[0]['id']<records['next']
        assert any(r['status']==204 for r in json.loads(request(api+'audit?event=admin.api.settings.ui_security.update'))['data']['items'])
        request(security+'/reset',204,dict(original=strict),token)
        assert json.loads(request(api+'me'))['data']['password_min']==6
        assert json.loads(request(api+'me'))['data']['password_composition']=='length'
        if args.database_queue:
            def monitor(kind):
                return json.loads(request(api + 'dashboard/' + kind))['data']

            assert monitor('schedule')['heartbeat']['status'] == 'unknown'
            artisan('schedule:run')
            run = monitor('schedule')['heartbeat']
            assert run['status'] == 'recent' and run['exit_code'] == 0 and run['duration_ms'] >= 0, run
            assert set(run) == {'status', 'window_seconds', 'at', 'exit_code', 'duration_ms'}
            # 全业务调试制品的常驻内存可能超过默认的 128 MiB。保留内存检查并验证正常清空退出。
            artisan('queue:work', 'database', '--queue=other', '--stop-when-empty', '--memory=256')
            assert monitor('queue')['heartbeat']['status'] == 'unknown'
            other = monitor('queue?connection=database&queue=other&minutes=60')
            assert other['workers'][0]['queues'] == ['other'] and len(other['trend']) == 60, other
            request(api + 'dashboard/queue?connection=database&queue=unregistered', 404)
            system = monitor('system')
            assert system['metrics']['memory_total'] > 0 and all(p['status']=='ok' for p in system['health'].values()), system
            endpoint = api + 'dashboard/queue/'
            request(endpoint + 'pause', 204, {}, login['csrf_token'])
            artisan('queue:pause', '--all')
            state = monitor('queue')
            assert state['paused'] and state['global_paused'] and state['queue_paused']
            request(endpoint + 'resume', 204, {}, login['csrf_token'])
            state = monitor('queue')
            assert state['paused'] and state['global_paused'] and not state['queue_paused']
            request(endpoint + 'pause', 204, {}, login['csrf_token'])
            artisan('queue:resume', '--all')
            state = monitor('queue')
            assert state['paused'] and not state['global_paused'] and state['queue_paused']
            with closing(sqlite3.connect(db)) as connection, connection:
                now = int(time.time()) - 90
                connection.execute('INSERT INTO jobs(queue,payload,attempts,available_at,created_at) VALUES(?,?,0,?,?)',
                                   (state['queue'], 'private-pending-fixture', now, now))
            artisan('queue:work', 'database', '--queue=other,' + state['queue'], '--stop-when-empty', '--memory=256')
            state = monitor('queue')
            assert state['heartbeat']['status'] == 'recent', state
            assert state['sizes']['oldest_pending_seconds'] >= 90 and state['sizes']['pending'] == 1
            assert 'private-pending-fixture' not in json.dumps(state)
            with closing(sqlite3.connect(db)) as connection, connection:
                assert connection.execute('SELECT attempts,reserved_at FROM jobs').fetchall() == [(0, None)]
                connection.execute('DELETE FROM jobs WHERE payload=?', ('private-pending-fixture',))
            request(endpoint + 'resume', 204, {}, login['csrf_token'])
            assert monitor('queue')['sizes']['oldest_pending_seconds'] is None
            from uuid import uuid4
            ids = [str(uuid4()) for _ in range(4)]
            batch = str(uuid4())
            with closing(sqlite3.connect(db)) as connection, connection:
                for uid in ids:
                    payload = dict(version=1, uuid=uid, name='fixture.missing', data={'private':'hidden-body'}, options={'backoff':[], 'max_tries':1})
                    if uid == ids[-1]:
                        payload['batch_id'] = batch
                    connection.execute('INSERT INTO failed_jobs(uuid,connection,queue,payload,exception,failed_at) VALUES(?,?,?,?,?,?)',
                                       (uid,'database','other',json.dumps(payload),'token=hidden-secret','2026-12-01 12:00:00'))
                connection.execute('INSERT INTO job_batches(id,name,total_jobs,pending_jobs,failed_jobs,failed_job_ids,options,created_at) VALUES(?,?,?,?,?,?,?,?)',
                                   (batch,'Fixture batch',3,2,1,json.dumps(ids[-1:]),'{"member_tracking":true}',now))
                connection.execute('INSERT INTO job_batch_jobs(batch_id,job_id,status) VALUES(?,?,?)',(batch,str(uuid4()),'succeeded'))
                connection.execute('INSERT INTO job_batch_jobs(batch_id,job_id,status) VALUES(?,?,?)',(batch,ids[-1],'failed'))
            failures = monitor('failures')['items']
            assert len(failures)==4 and 'hidden-' not in json.dumps(failures), failures
            def action(name,body,status=200):
                result=request(api+'dashboard/'+name,status,body,login['csrf_token'])
                if status==200:
                    return [item['status'] for item in json.loads(result)['data']['items']]
            action('failures/retry',{'ids':ids[:1]*2},422)
            assert action('failures/retry',{'ids':ids[:2]})==['queued','queued']
            assert action('failures/retry',{'ids':ids[:1]})==['missing']
            from concurrent.futures import ThreadPoolExecutor
            with ThreadPoolExecutor(max_workers=2) as pool:
                results=list(pool.map(lambda _:action('failures/retry',{'ids':[ids[2]]})[0],range(2)))
            assert results.count('queued')==1 and set(results)<={'queued','missing','busy'}, results
            receipts=json.loads(request(api+'audit?event=admin.api.failures.retry'))['data']['items']
            assert any(r['actor']=='1' and len(r.get('results',[]))==2 and all(x['status']=='queued' for x in r['results']) for r in receipts), receipts
            row=monitor('batches')['items'][0]
            assert row['progress']==33 and row['succeeded']==row['failed']==1, row
            assert action(f'batches/{batch}/retry',{})==['queued']
            action(f'batches/{batch}/cancel',{},204)
            assert monitor('batches')['items'][0]['cancelled_at']
            action(f'batches/{batch}/cancel',{},409)
            assert not monitor('failures')['items']
            artisan('queue:work','database','--queue=other','--stop-when-empty','--tries=1','--memory=256')
            failed=monitor('failures')['items']
            assert len(failed)==3 and all(row['attempts']==1 for row in failed), failed
            trend=monitor('queue?connection=database&queue=other')['trend']
            assert sum(p['failed'] or 0 for p in trend)==3, trend
            assert action('failures/delete',{'ids':[failed[0]['id']]})==['deleted']
            action('queue/restart',{},204)
            with closing(sqlite3.connect(db)) as connection, connection:
                assert connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.failures.retry'").rowcount==1
            action('failures/retry',{'ids':[failed[-1]['id']]},403)
            assert monitor('failures')['items'][-1]['id']==failed[-1]['id']
        if args.browser:
            from playwright.sync_api import expect, sync_playwright
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data,created_at) VALUES (?, 'fixture', 'openrust.admin', 1, ?, CURRENT_TIMESTAMP)",
                                   ('00000000-0000-4000-8000-000000000002',json.dumps({'title':'First inbox message','body':'Inbox fixture'})))
            with sync_playwright() as driver:
                browser = driver.chromium.launch()
                page = browser.new_page(locale='en-US')
                page.goto(base+'/admin?tab=schedule')
                page.locator('[autocomplete=username]').fill(credentials['email'])
                page.locator('[autocomplete=current-password]').fill(credentials['password'])
                page.locator('[autocomplete=current-password]').press('Enter')
                expect(page.locator('.workspace')).to_be_visible()
                expect(page.locator('aside .ant-menu-root > li.ant-menu-submenu')).to_have_count(7)
                expect(page.get_by_role('button',name='All menus',exact=True)).to_have_count(0)
                bell=page.locator('a[aria-label="Notifications"]')
                expect(bell.locator('.ant-badge-count')).to_have_attribute('title','1')
                bell.click()
                message=page.get_by_role('row').filter(has_text='First inbox message')
                message.get_by_role('button',name='Mark as read',exact=True).click(timeout=5000)
                expect(message.get_by_role('button',name='Mark as unread',exact=True)).to_be_visible()
                expect(bell.locator('.ant-badge-count')).to_have_count(0)
                assert json.loads(request(api+'notifications?unread=1'))['data']==[]
                page.locator('button.personal').click()
                account_menu=page.locator('.account-menu .ant-dropdown-menu:visible')
                expect(account_menu).to_be_visible()
                expect(account_menu.locator('a[href*="tab=preferences"]')).to_be_visible()
                geometry=account_menu.evaluate('''menu=>Array.from(menu.querySelectorAll('[role=menuitem]'),row=>{
                    // 读取行内布局，避免入场缩放动画将屏幕坐标暂时压到同一个点。
                    const icon=row.querySelector('.anticon')
                    const label=row.querySelector('.ant-dropdown-menu-title-content')
                    return [icon.offsetLeft,label.offsetLeft,label.offsetLeft-icon.offsetLeft-icon.offsetWidth,row.offsetHeight]
                })''')
                assert len(geometry)>=3 and len({tuple(row[:2]) for row in geometry})==1,geometry
                assert all(gap==6 and height>=40 for _,_,gap,height in geometry),geometry
                if not args.fortify:
                    page.get_by_role('link',name='Signed-in devices',exact=True).click()
                    expect(page.locator('.my-devices')).to_contain_text('This device')
                    expect(page.locator('.my-devices .ant-card')).to_have_count(2 if args.database_sessions else 1)
                    if args.database_sessions:
                        previous_client=client
                        client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
                        client.addheaders=[('User-Agent','Device to revoke')]
                        try:
                            guest=json.loads(request(api+'session'))['data']
                            request(api+'login',200,credentials,guest['csrf_token'])
                            page.reload()
                            expect(page.locator('.my-devices .ant-card')).to_have_count(3)
                            device=page.locator('.my-devices .ant-card').filter(has_text='Device to revoke')
                            device.get_by_role('button',name='Sign out this device').click()
                            dialog=page.get_by_role('dialog')
                            dialog.locator('input[type=password]').fill(credentials['password'])
                            with page.expect_response(lambda r:r.url.endswith('/me/devices') and r.request.method=='DELETE') as revoked:
                                dialog.locator('button.ant-btn-primary').click()
                            assert revoked.value.status==204
                            expect(page.locator('.my-devices .ant-card')).to_have_count(2)
                            expect(device).to_have_count(0)
                            request(api+'me',401)
                        finally:
                            client=previous_client
                        request(api+'me')
                    page.goto(base+'/admin?tab=page-J01')
                    logform=page.locator('.audit-filters')
                    logform.get_by_label('Logged from',exact=True).fill('2020-01-01')
                    logform.get_by_label('HTTP',exact=True).fill('429')
                    with page.expect_response(lambda r:'/audit?' in r.url and 'status=429' in r.url and 'created_from=' in r.url) as results:
                        logform.get_by_role('button',name='Apply filters').click()
                    assert results.value.json()['data']['items']==[failed_login]
                    expect(page.locator('.page-body tbody tr.ant-table-row')).to_have_count(1)
                    logform.get_by_role('button',name='Clear filters').click()
                    expect(page.locator('.page-body tbody')).to_contain_text('401')
                else:
                    page.locator('button.personal').click()
                page.goto(base+'/admin/roles')
                grid=page.locator('.role-grid')
                expect(grid.locator('tbody')).to_contain_text('administrator')
                page.locator('.role-filters').get_by_text('Custom',exact=True).click()
                expect(grid.locator('tbody')).not_to_contain_text('administrator')
                grid.locator('button.ant-btn-primary').click()
                editor=page.locator('.role-editor')
                editor.locator('#name').fill('First reviewer')
                editor.locator('#code').fill('Review_Team')
                editor.locator('#description').fill('News desk')
                with page.expect_response(lambda r:r.url.endswith('/roles') and r.request.method=='POST') as created:
                    editor.locator('button[type=submit]').click()
                assert created.value.status==201,created.value.text()
                role_id=created.value.json()['data']['id']
                search=page.get_by_placeholder('Role name or code')
                search.fill('REVIEW_TEAM');search.press('Enter')
                expect(grid.locator('tbody tr.ant-table-row')).to_have_count(1)
                expect(grid).to_contain_text('review_team')
                grid.get_by_role('button',name='Copy role').click()
                expect(editor.locator('#description')).to_have_value('News desk')
                editor.locator('#name').fill('Second reviewer')
                with page.expect_response(lambda r:r.url.endswith(f'/roles/{role_id}/copy')) as duplicated:
                    editor.locator('button[type=submit]').click()
                assert duplicated.value.status==201,duplicated.value.text()
                copied_id=duplicated.value.json()['data']['id']
                page.reload()
                copied=grid.locator('tbody tr').filter(has_text='Second reviewer')
                expect(copied).to_contain_text(f'role-{copied_id}')
                copied.get_by_role('button',name='Edit',exact=True).click()
                expect(editor.locator('.permissions')).not_to_contain_text('OpenRust Admin')
                editor.locator('.permissions .ant-checkbox-group label').filter(has=page.locator('span[title="admin.media.view"]')).click()
                expect(editor.locator('.permission-changes span[title="admin.media.view"]')).to_be_visible()
                delta=editor.locator('.permission-changes')
                delta.get_by_text('Revoked',exact=True).click()
                expect(delta.locator('span[title="admin.media.view"]')).to_have_count(0)
                delta.get_by_text('Granted',exact=True).click()
                expect(delta.locator('span[title="admin.media.view"]')).to_be_visible()
                with page.expect_response(lambda r:r.url.endswith(f'/roles/{copied_id}') and r.request.method=='PUT') as updated:
                    editor.locator('button[type=submit]').click()
                assert updated.value.status==200,updated.value.text()
                expect(copied.locator('span[title="admin.media.view"]')).to_be_visible()
                page.goto(base+'/admin/roles?tab=permissions')
                for key,label in [('access','Access admin panel'),('audit.view','Activity log'),('dictionaries.manage','Manage dictionaries'),('maintenance.control','Control maintenance mode')]:
                    expect(page.locator(f'thead span[title="admin.{key}"]').first).to_have_text(label)
                expect(page.locator('.rail .side-footer')).to_have_count(0)
                page.get_by_placeholder('Role name or code').fill('Second reviewer')
                page.get_by_placeholder('Role name or code').press('Enter')
                expect(page.locator('.page-body tbody tr.ant-table-row')).to_have_count(1)
                page.get_by_placeholder('Resource, action or permission key').fill('admin.media.')
                page.locator('.role-filters .ant-select').click()
                page.locator('.ant-select-item-option').filter(has_text='Granted only').click()
                expect(page.locator('thead span[title="admin.media.view"]').first).to_be_visible()
                expect(page.locator('thead span[title="admin.media.delete"]')).to_have_count(0)
                expect(page.locator('.page-body tbody input[type=checkbox]').first).to_be_checked()
                with closing(sqlite3.connect(db)) as connection,connection:
                    connection.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES(?,'old_plugin.approve')",(copied_id,))
                page.get_by_role('button',name='Sync permissions').click()
                sync=page.locator('.permission-sync')
                expect(sync).to_contain_text('Second reviewer')
                expect(sync).to_contain_text('old_plugin.approve')
                sync.get_by_role('button',name='Remove grants',exact=False).click()
                with page.expect_response(lambda r:r.url.endswith(f'/roles/{copied_id}/permissions/sync')) as cleared:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert cleared.value.status==200 and cleared.value.json()['data']['removed']==1
                expect(sync).to_contain_text('No custom role grants to clean up')
                with closing(sqlite3.connect(db)) as connection:
                    assert connection.execute('SELECT ability FROM admin_role_permissions WHERE role_id=? ORDER BY ability',(copied_id,)).fetchall()==[('admin.access',),('admin.media.view',)]
                for key in [copied_id,role_id]:request(api+f'roles/{key}',204,{},csrf,'DELETE')
                page.goto(base+'/admin?tab=page-U05')
                tree=page.locator('.menu-editor')
                search_menu=tree.get_by_placeholder('Search name, group or resource key')
                search_menu.fill('media')
                tree.locator('.ant-tree-title').last.click()
                expect(tree.locator('form input.ant-input[readonly]')).to_have_value('media')
                name_field=tree.locator('form input.ant-input').nth(1)
                name_field.fill('Draft media')
                menu_path=api+'menus'
                original=next(x for x in json.loads(request(menu_path))['data'] if x['resource']=='media')
                remote_menu=dict(original,label='Remote media')
                request(menu_path,204,dict(original=[original],items=[remote_menu]),csrf,'PUT')
                with page.expect_response(lambda r:r.url.endswith('/menus') and r.request.method=='PUT') as conflict:
                    tree.locator('button[type=submit]').click()
                assert conflict.value.status==409
                expect(name_field).to_have_value('Draft media')
                tree.get_by_role('button',name='Discard draft and reload').click()
                expect(tree.locator('.ant-tree')).to_contain_text('Remote media')
                search_menu.fill('media')
                tree.locator('.ant-tree-title').last.click()
                group=tree.locator('form .ant-select-auto-complete input')
                group.fill('Media library')
                tree.get_by_role('textbox',name='Localized label',exact=True).fill('Media sources')
                tree.get_by_role('combobox',name='Icon',exact=True).click()
                page.locator('.ant-select-dropdown:visible .ant-select-item-option').filter(has_text='tags').first.click()
                levels=tree.get_by_role('combobox',name='Subfolders (up to 3, press Enter to add)')
                for folder in ['Publishing','Downloads']:
                    levels.fill(folder)
                    levels.press('Enter')
                with page.expect_response(lambda r:r.url.endswith('/menus') and r.request.method=='PUT') as nested:
                    tree.locator('button[type=submit]').click()
                assert nested.value.status==204,nested.value.text()
                updated=next(x for x in json.loads(request(menu_path))['data'] if x['resource']=='media')
                assert updated==dict(remote_menu,group='Media library',subgroups=['Publishing','Downloads'],options=dict(labels={'en':'Media sources'},icon='tags')),updated
                page.goto(base+'/admin/media')
                menus=page.locator('aside.rail')
                expect(menus.get_by_role('link',name='Media sources',exact=True)).to_be_visible()
                expect(menus.locator('li.ant-menu-item-selected .anticon-tags')).to_have_count(1)
                for name in ['Media library','Publishing','Downloads']:
                    expect(menus.locator('.ant-menu-submenu-selected > .ant-menu-submenu-title').filter(has_text=name)).to_have_count(1)
                request(menu_path,204,dict(original=[updated],items=[original]),csrf,'PUT')
                page.goto(base+'/admin?tab=page-U02')
                expect(page.locator('.user-groups')).to_be_visible()
                rail=page.locator('aside.rail')
                title=rail.locator('.ant-menu-submenu-selected > .ant-menu-submenu-title')
                expect(title).to_have_css('color','rgb(255, 255, 255)')
                page.evaluate('window.originalShell=document.querySelector(".shell")')
                documents=[]
                def record_document(req):
                    if req.resource_type=='document': documents.append(req.url)
                page.on('request',record_document)
                rail.locator('a[href*="tab=members"]').click()
                expect(page.locator('.member-grid')).to_be_visible()
                rail.locator('li.ant-menu-item:has(a[href*="tab=groups"])').click(position={'x':12,'y':16})
                expect(page.locator('.user-groups')).to_be_visible()
                page.go_back()
                expect(page.locator('.member-grid')).to_be_visible()
                page.go_forward()
                expect(page.locator('.user-groups')).to_be_visible()
                page.remove_listener('request',record_document)
                assert not documents and page.evaluate('window.originalShell===document.querySelector(".shell")'),documents
                page.locator('.user-groups button.ant-btn-primary').click()
                page.locator('#group-form').get_by_label('Group name').fill('Review team')
                page.locator('#group-form').get_by_label('Code',exact=True).fill('review')
                page.locator('.ant-modal-footer .ant-btn-primary').click()
                expect(page.locator('.user-groups')).to_contain_text('Review team')
                page.reload()
                expect(page.locator('.user-groups')).to_contain_text('Review team')
                group_search=page.get_by_placeholder('Group name / Code',exact=True)
                group_search.fill('REVIEW')
                with page.expect_response(lambda r:'roles/groups?' in r.url and 'search=REVIEW' in r.url) as filtered:
                    group_search.press('Enter')
                assert filtered.value.json()['meta']['total']==1
                expect(page.locator('.user-groups tbody')).not_to_contain_text('Archive')
                review=filtered.value.json()['data'][0]
                review_path=groups+'/'+str(review['id'])
                page.locator('.user-groups tbody tr').filter(has_text='Review team').get_by_role('button').nth(1).click()
                page.locator('#group-form').get_by_label('Description').fill('Draft')
                request(review_path,200,dict(name='Review team',code='review',description='Concurrent edit',enabled=True),csrf,'PUT')
                with page.expect_response(lambda r:r.url.endswith(review_path) and r.request.method=='PUT') as stale:
                    page.locator('.ant-modal-footer .ant-btn-primary').click()
                assert stale.value.status==409,(stale.value.status,stale.value.request.post_data,stale.value.text()[:200])
                expect(page.locator('#group-form').get_by_label('Description')).to_have_value('Draft')
                page.locator('.ant-modal-close').click()
                expect(page.locator('.user-groups tbody')).to_contain_text('Concurrent edit')
                group_search.fill('')
                group_search.press('Enter')
                expect(page.locator('.user-groups tbody')).to_contain_text('Archive')
                page.get_by_placeholder('Member ID',exact=True).fill('2')
                page.get_by_placeholder('Member ID',exact=True).press('Enter')
                expect(page.locator('.user-groups')).not_to_contain_text('Review team')
                page.locator('.user-groups tbody tr').filter(has_text='Archive').get_by_role('button').first.click()
                page.locator('.ant-drawer tbody tr').filter(has_text='Reader').locator('input[type=checkbox]').check()
                page.locator('.group-destination').click()
                page.get_by_text('Review team (review)',exact=True).last.click()
                page.get_by_role('button',name='Move members',exact=True).click()
                with page.expect_response(lambda r:'/transfer/' in r.url) as moved:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert moved.value.status==204
                expect(page.locator('.user-groups')).to_contain_text('Review team')
                expect(page.locator('.user-groups')).not_to_contain_text('Archive')
                page.goto(base+'/admin?tab=page-U01')
                grid=page.locator('.member-grid')
                expect(grid.locator('tbody')).to_contain_text('Review team')
                page.get_by_label('Created through',exact=True).fill('2024-02-28')
                expect(grid.locator('.ant-empty')).to_be_visible()
                page.reload()
                expect(page.get_by_label('Created through',exact=True)).to_have_value('2024-02-28')
                expect(grid.locator('.ant-empty')).to_be_visible()
                page.get_by_label('Created through',exact=True).fill('')
                expect(grid.locator('tbody')).to_contain_text('Reader')
                if not args.fortify:
                    expect(grid.locator('tbody')).to_contain_text('127.0.0.1')
                    grid.locator('tbody tr').filter(has_text='Reader').get_by_role('button').last.click()
                    page.locator('.member-login-history .ant-collapse-header').click()
                    expect(page.locator('.member-logins')).to_contain_text('127.0.0.1')
                    if args.database_sessions:
                        previous_client=client
                        with closing(sqlite3.connect(db)) as connection, connection:
                            connection.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES (?, 'admin.access')",(role,))
                            connection.execute('INSERT INTO admin_role_users(role_id,user_id) VALUES (?,2)',(role,))
                        try:
                            client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
                            client.addheaders=[('User-Agent','Reader browser')]
                            guest=json.loads(request(api+'session'))['data']
                            request(api+'login',200,dict(credentials,email='reader@example.test'),guest['csrf_token'])
                            page.locator('.member-devices .ant-collapse-header').click()
                            card=page.locator('.team-devices .ant-card').filter(has_text='Reader browser')
                            card.get_by_role('button',name='Revoke this session').click()
                            dialog=page.locator('.ant-modal')
                            expect(dialog).to_contain_text('Reader #2')
                            dialog.locator('input[type=password]').fill(credentials['password'])
                            with page.expect_response(lambda r:r.url.endswith('/roles/members/2/devices') and r.request.method=='DELETE') as removed:
                                dialog.locator('button.ant-btn-primary').click()
                            assert removed.value.json()['data']==dict(revoked=1,changed=0)
                            expect(page.locator('.team-devices')).to_contain_text('No active sessions')
                            request(api+'me',401)
                        finally:
                            client=previous_client
                            with closing(sqlite3.connect(db)) as connection, connection:
                                connection.execute('DELETE FROM admin_role_users WHERE role_id=? AND user_id=2',(role,))
                                connection.execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.access'",(role,))
                    else:
                        page.locator('.member-devices .ant-collapse-header').click()
                        expect(page.locator('.team-devices')).to_contain_text('Member devices require database sessions.')
                    page.locator('.ant-drawer-close').click()
                    with closing(sqlite3.connect(db)) as connection, connection:
                        connection.execute('INSERT INTO admin_role_users(role_id,user_id) VALUES (?,2)',(role,))
                    try:
                        page.reload()
                        grid.locator('tbody tr').filter(has_text='Reader').get_by_role('button').last.click()
                        page.locator('.member-reset .ant-collapse-header').click()
                        reset=page.locator('.member-password')
                        expect(reset).to_contain_text('Reader #2')
                        reset.locator('input[autocomplete=current-password]').fill(credentials['password'])
                        for field in reset.locator('input[autocomplete=new-password]').all():
                            field.fill('123456')
                        with page.expect_response(lambda r:r.url.endswith('/roles/members/2/password') and r.request.method=='PUT') as updated:
                            reset.get_by_role('button',name='Reset member password').click()
                        assert updated.value.status==204,updated.value.status
                        expect(reset).to_have_count(0)
                    finally:
                        with closing(sqlite3.connect(db)) as connection, connection:
                            connection.execute('DELETE FROM admin_role_users WHERE role_id=? AND user_id=2',(role,))
                    page.reload()
                page.locator('.member-group-filter').click()
                page.locator('.ant-select-item-option').filter(has_text='Review team').click()
                expect(page.locator('.member-group-filter')).to_contain_text('Review team')
                page.reload()
                expect(page.locator('.member-group-filter')).to_contain_text('Review team')
                for action_name,method in [('Leave group','DELETE'),('Join group','PUT')]:
                    grid.locator('tbody tr').filter(has_text='Reader').get_by_role('button').last.click()
                    page.locator('.member-groups .member-role').filter(has_text='Review team').get_by_role('button',name=action_name).click()
                    with page.expect_response(lambda r:'/groups/' in r.url and r.request.method==method) as updated:
                        page.locator('.ant-popconfirm .ant-btn-primary').click()
                    assert updated.value.status==204
                    expect(grid.locator('tbody')).not_to_contain_text('Reader')
                    if method=='DELETE':
                        page.locator('.member-group-filter').click()
                        page.locator('.ant-select-item-option').filter(has_text='Ungrouped').click()
                        expect(grid.locator('tbody')).to_contain_text('Reader')
                assert json.loads(request(groups+'?member_id=2'))['data'][0]['code']=='review'
                assert json.loads(request(api+'audit?event=admin.api.groups.attach'))['data']['items'][0]['ids']==[2]
                page.goto(base+'/admin?tab=page-U01')
                grid.locator('tbody tr').filter(has_text='Reader').get_by_role('button').last.click()
                page.locator('.member-assignments .ant-collapse-header').click()
                editor=page.locator('.assignment-editor')
                for i,label in enumerate(['Publishing','Publishing / Newsroom / Local / Desk','Reporter']):
                    editor.locator('.ant-select').nth(i).click()
                    page.locator('.ant-select-item-option:visible').filter(has_text=label).first.click()
                with page.expect_response(lambda r:'/organization/members/' in r.url and r.request.method=='PUT') as linked:
                    editor.get_by_role('button',name='Assign position').click()
                assert linked.value.status==204
                expect(grid.locator('tbody')).to_contain_text('Reporter')
                def transfer_position(dept,position):
                    if not editor.is_visible():
                        page.locator('.member-assignments .ant-collapse-header').click()
                    editor.locator('tbody').get_by_role('button',name='Transfer').click()
                    editor.locator('.ant-select').nth(1).click()
                    page.locator('.ant-select-dropdown:visible').get_by_text(dept,exact=True).click()
                    editor.locator('.ant-select').nth(2).click()
                    page.locator('.ant-select-item-option:visible').filter(has_text=position).first.click()
                    editor.locator('form').get_by_role('button',name='Transfer',exact=True).click()
                    expect(page.locator('.ant-modal-confirm-body')).to_contain_text('Department access is recalculated')
                    with page.expect_response(lambda r:'/organization/members/' in r.url and r.request.method=='PATCH') as moved:
                        page.locator('.ant-modal-confirm .ant-btn-primary').click()
                    assert moved.value.status==204
                    expect(grid.locator('tbody')).to_contain_text(position)
                    expect(page.locator('.ant-modal-confirm')).to_have_count(0)
                transfer_position('Publishing / Newsroom','Editor')
                transfer_position('Publishing / Newsroom / Local / Desk','Reporter')
                page.locator('.ant-drawer-close').click()
                page.goto(base+'/admin?tab=page-U10')
                job_grid=page.locator('.assignments-grid')
                expect(job_grid.locator('tbody')).to_contain_text('Publishing / Newsroom / Local / Desk')
                job_grid.locator('.assignment-tree').click()
                page.locator('.ant-select-tree-title').filter(has_text='Publishing').click()
                with page.expect_response(lambda r:'/organization/users?' in r.url and 'assignment=companies' in r.url) as result:
                    job_grid.locator('form button.ant-btn-primary').click()
                assert result.value.json()['meta']['total']==1
                job_grid.locator('tbody tr').filter(has_text='Reader').get_by_role('button',name='Assign position').click()
                editor.get_by_role('button',name='Make primary').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(job_grid.locator('.primary-job')).to_have_text('Primary')
                page.reload()
                expect(job_grid.locator('.primary-job')).to_have_text('Primary')
                page.goto(base+'/admin?tab=page-U01')
                expect(grid.locator('.primary-job')).to_have_text('Primary')
                old_size = page.viewport_size
                page.set_viewport_size({'width': 1440, 'height': 900})
                org_tree = page.locator('.member-tree')
                expect(org_tree).to_be_visible()
                search_org = org_tree.get_by_role('textbox')
                search_org.fill('Local')
                expect(org_tree).to_contain_text('Newsroom')
                expect(org_tree).to_contain_text('Local')
                with page.expect_response(lambda r:'/roles/members?' in r.url and 'assignment=departments' in r.url):
                    org_tree.get_by_text('Local',exact=True).click()
                page.reload()
                expect(org_tree.locator('.ant-tree-node-selected')).to_contain_text('Local')
                with page.expect_response(lambda r:'/roles/members?' in r.url and 'assignment=companies' in r.url) as filtered:
                    org_tree.get_by_text('Publishing',exact=True).click()
                assert [row['name'] for row in filtered.value.json()['data']['items']]==['Reader']
                expect(grid.locator('tbody')).to_contain_text('Publishing / Newsroom / Local / Desk')
                page.reload()
                expect(org_tree.locator('.ant-tree-node-selected')).to_contain_text('Publishing')
                page.set_viewport_size({'width':390,'height':810})
                expect(org_tree).to_be_hidden()
                page.locator('.member-expand').click()
                expect(page.locator('.member-org-filter')).to_contain_text('Publishing')
                page.locator('.member-org-filter').click()
                expect(page.locator('.ant-select-tree-title').filter(has_text='Publishing')).to_be_visible()
                page.keyboard.press('Escape')
                page.set_viewport_size(old_size)
                expect(grid.locator('tbody')).to_contain_text('Publishing / Newsroom / Local / Desk')
                print('Member organization tree PASS', flush=True)
                page.goto(base+'/admin?tab=page-U02')
                page.locator('.user-groups tbody tr').filter(has_text='Review team').get_by_role('button').first.click()
                roster=page.locator('.ant-drawer')
                roster.locator('.group-org-filter').click()
                with page.expect_response(lambda r:'/members?' in r.url and 'assignment=companies' in r.url) as filtered_members:
                    page.locator('.ant-select-tree-title').filter(has_text='Publishing').click()
                assert filtered_members.value.json()['data']==[{'id':2,'name':'Reader'}]
                with closing(sqlite3.connect(db)) as connection,connection:
                    connection.executemany("INSERT INTO users(name,email,password) VALUES (?,?,'disabled')",[(f'Batch {n:02}',f'batch-{n}@example.test') for n in range(21)])
                roster.locator('.ant-segmented-item').filter(has_text='Add members').click()
                expect(roster.locator('.ant-empty')).to_be_visible()
                roster.locator('.group-org-filter').hover()
                roster.locator('.group-org-filter .ant-select-clear').click()
                find=roster.get_by_placeholder('Name or ID',exact=True)
                find.fill('Batch ')
                find.press('Enter')
                expect(roster.locator('tbody')).to_contain_text('Batch 00')
                roster.locator('tbody tr').filter(has_text='Batch 00').locator('input[type=checkbox]').check()
                roster.locator('.ant-pagination-item-2').click()
                roster.locator('tbody tr').filter(has_text='Batch 20').locator('input[type=checkbox]').check()
                roster.get_by_role('button',name='Add members (2)',exact=True).click()
                with page.expect_response(lambda r:r.url.endswith(review_path+'/members') and r.request.method=='PUT') as attached:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert attached.value.status==204
                batch=json.loads(request(review_path+'/members?search=Batch'))['data']
                assert [u['name'] for u in batch]==['Batch 00','Batch 20']
                request(review_path+'/members',204,{'ids':[u['id'] for u in batch]},csrf,'DELETE')
                with closing(sqlite3.connect(db)) as connection,connection:
                    connection.execute("DELETE FROM users WHERE email LIKE 'batch-%@example.test'")
                page.goto(base+'/admin?tab=page-U07')
                publishing=page.locator('tr.ant-table-row').filter(has_text='Publishing')
                expect(publishing.locator('.org-roster-count')).to_have_text('1')
                publishing.locator('.company-leader').click()
                expect(page.locator('.ant-drawer-title')).to_have_text('Publishing · Organization members')
                page.locator('.org-roster').get_by_role('button',name='Make lead').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(publishing.locator('.company-leader')).to_have_text('Reader #2')
                page.reload()
                expect(publishing.locator('.company-leader')).to_have_text('Reader #2')
                publishing.get_by_role('button',name='Remove lead').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(publishing.locator('.company-leader')).to_have_text('Make lead')
                page.goto(base+'/admin?tab=page-U08')
                search_department=page.locator('.org-filters input.ant-input').first
                def child_form(parent):
                    search_department.fill(parent)
                    page.get_by_role('button',name='Add subdepartment',exact=True).click()
                    expect(page.locator('.ant-drawer .ant-form-item-extra')).to_contain_text('unique under the same parent')
                    page.locator('.ant-drawer #name').fill('Desk')
                def submit_child(expected):
                    with page.expect_response(lambda r:r.url.endswith(org+'/departments') and r.request.method=='POST') as created_child:
                        page.locator('.ant-drawer button.ant-btn-primary').click()
                    assert created_child.value.status==expected
                    return created_child.value.json()
                child_form('Local')
                submit_child(409)
                expect(page.locator('.ant-message')).to_contain_text('Check for a duplicate name')
                expect(page.locator('.ant-drawer #name')).to_have_value('Desk')
                page.locator('.ant-drawer-close').click()
                expect(page.locator('.ant-drawer #name')).to_have_count(0)
                child_form('Newsroom')
                extra=submit_child(201)['data']['id']
                search_department.fill('desk')
                expect(page.locator('tbody')).to_contain_text('Publishing / Newsroom / Desk')
                expect(page.locator('.org-roster-count')).to_have_count(2)
                page.get_by_text('Publishing / Newsroom / Desk',exact=True).locator('..').locator('.org-roster-count').click()
                expect(page.locator('.ant-drawer-title')).to_have_text('Publishing / Newsroom / Desk · Direct members')
                request(f'{org}/departments/{extra}',204,{},csrf,'DELETE')
                page.reload()
                search_department.fill('desk')
                expect(page.locator('tbody')).to_contain_text('Publishing / Newsroom / Local / Desk')
                expect(page.locator('.org-roster-count')).to_have_text('1')
                page.locator('.org-roster-count').click()
                expect(page.locator('.org-roster tbody')).to_contain_text('Reader')
                page.locator('.org-roster').get_by_role('button',name='Make lead').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(page.locator('.department-leader')).to_have_text('Reader #2')
                page.reload()
                page.locator('.org-filters input.ant-input').first.fill('desk')
                expect(page.locator('.department-leader')).to_have_text('Reader #2')
                page.get_by_role('button',name='Remove lead').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(page.locator('.department-leader')).to_have_text('Make lead')
                page.locator('tr.ant-table-row').filter(has_text='Desk').get_by_role('button',name='Edit',exact=True).click()
                page.get_by_label('Sort order',exact=True).fill('12')
                with page.expect_response(lambda r:r.url.endswith(leaf_path) and r.request.method=='PUT') as sorted_department:
                    page.locator('.ant-drawer button.ant-btn-primary').click()
                assert sorted_department.value.status==200
                expect(page.locator('tr.ant-table-row').filter(has_text='Desk').get_by_text('12',exact=True)).to_be_visible()
                page.goto(base+'/admin?tab=page-U09')
                reporter=page.locator('tr.ant-table-row').filter(has_text='Reporter')
                expect(reporter).to_contain_text(f'pos-{reporter_position}')
                reporter.get_by_role('button',name='Edit',exact=True).click()
                code_input=page.get_by_label('Position code',exact=True)
                code_input.fill('POS-other')
                expect(page.locator('.ant-form-item-explain-error')).to_contain_text('prefix is reserved')
                code_input.fill('Desk_Reporter')
                with page.expect_response(lambda r:r.url.endswith(f'/organization/positions/{reporter_position}') and r.request.method=='PUT') as updated_position:
                    page.locator('.ant-drawer button.ant-btn-primary').click()
                assert updated_position.value.status==200
                expect(reporter).to_contain_text('desk_reporter')
                page.reload()
                page.locator('.org-filters input.ant-input').first.fill('DESK_REPORTER')
                expect(page.locator('.org-roster-count')).to_have_count(1)
                reporter.locator('.org-roster-count').click()
                expect(page.locator('.org-roster tbody')).to_contain_text('Reader')
                request(jobs,204,{},csrf,'DELETE')
                assert any(e['status']==204 for e in json.loads(request(api+'audit?event=admin.api.organization.assign'))['data']['items'])
                with closing(sqlite3.connect(db)) as connection,connection:
                    retired_role=connection.execute("INSERT INTO admin_roles(name) VALUES ('Retired role')").lastrowid
                    connection.execute("INSERT INTO admin_data_scopes(role_id,resource,operation,mode) VALUES(?,'old-reports','write','own')",(retired_role,))
                page.goto(base+'/admin?tab=page-U06')
                expect(page.locator('.data-scopes')).to_be_visible()
                retired=page.locator('.retired-scopes')
                retired.locator('summary').click()
                expect(retired).to_contain_text('old-reports')
                retired.get_by_role('button',name='Release reference').click()
                with page.expect_response(lambda r:r.url.endswith('/scopes/retired')) as released:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert released.value.status==204
                expect(retired).to_have_count(0)
                request(api+f'roles/{retired_role}',204,{},csrf,'DELETE')
                page.reload()
                if args.module:
                    page.get_by_role('button',name='Choose user to check').click()
                    actor_input=page.get_by_placeholder('Name or user ID',exact=True)
                    actor_input.fill('Reader')
                    with page.expect_response(lambda r:'/roles/scopes/users?' in r.url and 'search=Reader' in r.url):
                        actor_input.press('Enter')
                    page.locator('.scope-actors').get_by_role('button',name='Reader #2').click()
                    expect(page.get_by_label('User ID',exact=True)).to_have_value('2')
                    page.get_by_role('button',name='Preview saved scope').click()
                    with page.expect_response(lambda r:r.url.endswith('/roles/scopes/effective/2')) as checked:
                        page.get_by_role('button',name='Check record counts').click()
                    assert checked.value.status==200
                    page.get_by_label('User ID',exact=True).fill('1')
                    expect(page.get_by_role('button',name='Check record counts')).not_to_be_visible()
                    page.get_by_role('button',name='Preview saved scope').click()
                    expect(page.locator('.data-scopes tbody')).to_contain_text('Reader')
                    page.get_by_role('button',name='Check record counts').click()
                    expect(page.locator('.scope-counts')).to_contain_text('List: 0')
                    page.locator('.scope-organization').click()
                    page.locator('.ant-select-item-option').filter(has_text='Publishing').click()
                    page.get_by_label('Owner name',exact=True).fill('Reader')
                    with page.expect_response(lambda r:'/scopes/preview/' in r.url and 'organization_id=' in r.url and 'search=Reader' in r.url) as listed:
                        page.get_by_role('button',name='Preview saved scope').click()
                    assert listed.value.json()['meta']['total']==0
                    expect(page.locator('.data-scopes tbody')).not_to_contain_text('Reader')
                    request(jobs,204,{},csrf,'PUT')
                    page.locator('.scope-department').click()
                    page.locator('.ant-select-tree-title').filter(has_text=f'Desk #{leaf}').click()
                    with page.expect_response(lambda r:'/scopes/preview/' in r.url and f'department_id={leaf}' in r.url) as scoped:
                        page.get_by_role('button',name='Preview saved scope').click()
                    assert scoped.value.json()['data']==[dict(id=2,name='Reader')]
                    page.get_by_role('button',name='Owner group').click()
                    page.locator('.scope-groups').get_by_role('button',name='Review team',exact=False).click()
                    page.get_by_label('Primary positions only',exact=True).check()
                    expect(page.locator('.scope-counts')).not_to_be_visible()
                    with page.expect_response(lambda r:'/scopes/preview/' in r.url and 'group_id=' in r.url and 'primary=1' in r.url) as filtered:
                        page.get_by_role('button',name='Preview saved scope').click()
                    assert filtered.value.json()['meta']['total']==0
                    request(primary,204,select_post,csrf,'PUT')
                    page.get_by_role('button',name='Preview saved scope').click()
                    expect(page.locator('.data-scopes tbody')).to_contain_text('Reader')
                    request(jobs,204,{},csrf,'DELETE')
                    for choice in ['Custom · Shared active group','Inherit resource rules']:
                        page.locator('.data-scopes .ant-form-item .ant-select').first.click()
                        page.locator('.ant-select-item-option').filter(has_text=choice).click()
                        page.locator('.data-scopes').get_by_role('button',name='Save',exact=True).click()
                        with page.expect_response(lambda r:r.request.method=='PUT' and r.url.endswith('/scopes')) as applied:
                            page.locator('.ant-popconfirm .ant-btn-primary').click()
                        assert applied.value.status==204,applied.value.text()
                        page.reload()
                        expect(page.locator('.data-scopes .ant-form-item').first).to_contain_text(choice)
                page.goto(base+'/admin?tab=page-S07')
                expect(page.locator('.dictionary-page')).to_be_visible()
                page.get_by_role('button',name='todo_priority',exact=True).click()
                page.locator('#dictionary-form input#en').fill('Task priority')
                page.locator('.ant-modal-footer .ant-btn-primary').click()
                expect(page.locator('.dictionary-page tbody')).to_contain_text('Task priority')
                if 'forum' in args.module:
                    page.locator('.dictionary-page tbody button').first.click()
                    expect(page.locator('.dictionary-page tbody')).to_contain_text('Questions')
                    page.reload()
                    expect(page.locator('.dictionary-page tbody tr.ant-table-row').first).to_contain_text('discussion')
                    page.goto(base+'/admin/forum-topics?edit=new')
                    page.locator('.ant-form-item:has(#kind) .ant-select').click()
                    expect(page.locator('.ant-select-item-option-disabled')).to_contain_text('Questions')
                page.goto(base+'/admin?tab=page-S10')
                expect(page.locator('.announcements')).to_be_visible()
                page.goto(base+'/admin?tab=page-S11')
                expect(page.locator('.message-templates')).to_be_visible()
                page.goto(base+'/admin?tab=page-S12')
                expect(page.locator('.send-message')).to_be_visible()
                page.goto(base+'/admin?tab=page-S13')
                expect(page.locator('.deliveries')).to_be_visible()
                page.goto(base+'/admin?tab=page-Z99')
                expect(page.locator('.ant-alert-warning')).to_contain_text('Access denied')
                expect(page.locator('[data-frame], .catalog-planned, a[href*="page-Z99"]')).to_have_count(0)
                page.goto(base+'/admin?tab=page-S01')
                expect(page.locator('.website-settings input#name')).to_have_value('Editorial <demo>')
                with page.expect_response(lambda r:'/media?type=image' in r.url,timeout=5000) as media_list:
                    page.get_by_role('button',name='Choose image',exact=True).first.click()
                assert media_list.value.status==200,media_list.value.text()
                page.get_by_role('button',name='brand-test.png').click(timeout=5000)
                expect(page.locator('.website-settings input#logo')).to_have_value(image)
                page.locator('.website-settings button[type=submit]').click()
                expect(page.locator('.ant-message-success')).to_be_visible()
                page.reload()
                expect(page.locator('.brand-image').first).to_have_attribute('src',public)
                page.locator('.website-settings input#name').fill('Unsaved')
                page.get_by_role('button',name='Discard changes').click()
                expect(page.locator('.website-settings input#name')).to_have_value('Editorial <demo>')
                page.get_by_role('button',name='Restore defaults').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(page.locator('.website-settings input#name')).to_have_value(initial['name'])
                page.reload()
                expect(page.locator('.website-settings input#name')).to_have_value(initial['name'])
                assert json.loads(request(website))['data']['values']==initial
                request(public,404)
                if not args.fortify:
                    for width in [390,1440]:
                        page.set_viewport_size({'width':width,'height':900})
                        with page.expect_response(lambda r:'/me/activity?' in r.url and r.status==200) as result:
                            page.goto(base+'/admin?tab=recent')
                        assert 'actor=' not in result.value.url
                        recent=page.locator('.ant-card[aria-label="Recent activity"]')
                        expect(recent.locator('input#actor')).to_have_count(0)
                        expect(recent.get_by_role('combobox',name='Module')).to_be_attached()
                        recent.get_by_role('button',name='View',exact=True).first.click(timeout=8000)
                        details=page.get_by_role('dialog')
                        expect(details).to_contain_text('Device platform')
                        expect(details).to_contain_text('Linux' if sys.platform.startswith('linux') else 'Macintosh' if sys.platform=='darwin' else 'Windows')
                        page.keyboard.press('Escape')
                        expect(details).to_be_hidden()
                        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
                    page.goto(base+'/admin?tab=profile')
                    editor=page.locator('.avatar-editor')
                    editor.get_by_role('button',name='Change avatar').click()
                    page.get_by_role('button',name='brand-test.png').click()
                    editor.get_by_role('button',name='Crop',exact=True).click()
                    cropper=page.locator('.media-crop')
                    with page.expect_response(lambda r:r.url.endswith(f'/media/{image_id}/crop')) as cropped:
                        cropper.locator('button.ant-btn-primary').click()
                    avatar=cropped.value.json()['data']['id']
                    with page.expect_response(lambda r:r.url.endswith('/me/avatar')) as saved:
                        editor.get_by_role('button',name='Save',exact=True).click()
                    assert saved.value.status==204
                    url=api+f'avatars/1/{avatar}'
                    expect(page.locator('button.personal img')).to_have_attribute('src',url)
                    page.reload()
                    expect(page.locator('.account-header img')).to_have_attribute('src',url)
                    assert request(url).startswith(b'\x89PNG')
                    request(api+f'branding/{avatar}',404)
                    editor.get_by_role('button',name='Remove avatar').click()
                    with page.expect_response(lambda r:r.url.endswith('/me/avatar')) as cleared:
                        page.locator('.ant-popconfirm .ant-btn-primary').click()
                    assert cleared.value.status==204
                    expect(page.locator('button.personal img')).to_have_count(0)
                    request(url,404)
                    request(api+f'media/{avatar}',204,{},login['csrf_token'],'DELETE')
                request(private,204,{},login['csrf_token'],'DELETE')
                page.goto(base+'/admin?tab=page-S09')
                drop=page.get_by_role('button',name='Click or drop files to upload')
                expect(drop).to_be_enabled()
                dropped=page.evaluate_handle('''() => {
                    const dt = new DataTransfer();
                    dt.items.add(new File(['%PDF-1.4\\n%%EOF\\n'], 'library-check.pdf', {type:'application/pdf'}));
                    return dt;
                }''')
                with page.expect_response(lambda r:r.request.method=='POST' and r.url.endswith('/media')) as uploaded:
                    drop.dispatch_event('drop',{'dataTransfer':dropped})
                assert uploaded.value.status==201,uploaded.value.text()
                pdf=uploaded.value.json()['data']['id']
                assert library('usage=unused&type=pdf&user_id=1&search=library')==1
                pdf_meta=json.loads(request(api+'media?type=pdf'))['data'][0]
                assert pdf_meta['width'] is None and pdf_meta['height'] is None and pdf_meta['disk']=='local'
                request(api+'media?disk=public',422)
                files=page.locator('.media-library')
                expect(files.locator('tbody')).to_contain_text('library-check.pdf')
                filters=page.locator('.page-body form')
                disk=filters.locator('.ant-form-item').filter(has_text='Disk').locator('.ant-select')
                disk.click()
                page.locator('.ant-select-item-option').filter(has_text='S3').click()
                with page.expect_response(lambda r:'/media?' in r.url and 'disk=s3' in r.url) as remote:
                    filters.locator('button.ant-btn-primary').click()
                assert not remote.value.json()['data']
                disk.click()
                page.locator('.ant-select-item-option').filter(has_text='local').click()
                filename=filters.locator('input.ant-input').first
                filename.fill('absent-file',timeout=5000)
                filters.locator('button.ant-btn-primary').click(timeout=5000)
                expect(files.locator('tbody')).not_to_contain_text('library-check.pdf')
                filename.fill('library-check')
                filters.locator('.ant-select').first.click(timeout=5000)
                page.locator('.ant-select-item-option').filter(has_text='PDF').click()
                filters.locator('button.ant-btn-primary').click()
                expect(files.locator('tbody')).to_contain_text('library-check.pdf')
                page.get_by_role('button',name='New folder').click()
                page.locator('.ant-modal input').fill('Proofs')
                page.locator('.ant-modal-footer .ant-btn-primary').click()
                expect(page.locator('.media-folders')).to_contain_text('Proofs')
                expect(files.locator('tbody')).not_to_contain_text('library-check.pdf')
                page.locator('.media-folders .ant-select').click()
                page.locator('.ant-select-item-option').filter(has_text='Unfiled').click()
                files.locator('tbody tr').filter(has_text='library-check.pdf').locator('input[type=checkbox]').check()
                page.get_by_role('button',name='Move to (1)').click()
                page.locator('.ant-modal .ant-select').click()
                page.locator('.ant-select-item-option-active:visible').filter(has_text='Proofs').click()
                with page.expect_response(lambda r:r.url.endswith('/move')) as moved:
                    page.locator('.ant-modal-footer .ant-btn-primary:visible').click()
                assert moved.value.status==204,moved.value.text()
                expect(files.locator('tbody')).not_to_contain_text('library-check.pdf')
                page.reload()
                expect(files.locator('tbody')).to_contain_text('Proofs')
                files.get_by_role('button',name='Temporary link').click()
                page.get_by_role('button',name='Generate link').click()
                generated=page.locator('.media-link a[download]')
                expect(generated).to_be_visible()
                pdf_link=generated.get_attribute('href')
                assert pdf_link.startswith(base+api+f'media/{pdf}/temporary?')
                assert page.request.get(pdf_link).body().startswith(b'%PDF')
                page.locator('.media-link .ant-modal-close').click()
                page.route('**/api/admin/v1/media',lambda r:r.fulfill(status=503,json={'message':'Retry fixture'}),times=1)
                files.locator('input[type=file]').set_input_files([dict(name=f'batch-{i}.png',mimeType='image/png',buffer=wide if i==1 else png) for i in (1,2)])
                report=page.locator('.upload-report')
                expect(report).to_contain_text('Service temporarily unavailable')
                expect(report).not_to_contain_text('Retry fixture')
                expect(report).to_contain_text('Uploaded #')
                report.get_by_role('button',name='Retry failed files').click()
                expect(report).not_to_be_visible()
                expect(files.locator('tbody tr.ant-table-row')).to_have_count(3)
                assert library('search=batch-')==2
                expect(files.locator('tbody')).to_contain_text('1 × 1 px')
                start=filters.get_by_label('Uploaded from',exact=True)
                end=filters.get_by_label('Uploaded through',exact=True)
                end.fill('2001-01-01')
                filters.locator('button.ant-btn-primary').click()
                expect(files.locator('tbody tr.ant-table-row')).to_have_count(0)
                today=page.evaluate('''() => {const d=new Date();return [d.getFullYear(),String(d.getMonth()+1).padStart(2,'0'),String(d.getDate()).padStart(2,'0')].join('-')}''')
                start.fill(today)
                end.fill(today)
                with page.expect_response(lambda r:'uploaded_from=' in r.url and 'uploaded_before=' in r.url) as filtered:
                    filters.locator('button.ant-btn-primary').click()
                assert filtered.value.json()['meta']['total']==3
                expect(files.locator('tbody tr.ant-table-row')).to_have_count(3)
                row=files.locator('tbody tr').filter(has_text='batch-1.png')
                expect(row.locator('img').first).to_have_js_property('naturalWidth',192)
                row.get_by_role('button',name='Crop',exact=True).click()
                modal=page.locator('.media-crop')
                expect(modal.get_by_label('Width',exact=True)).to_have_value('384')
                modal.get_by_label('Width',exact=True).fill('192')
                modal.get_by_label('X',exact=True).fill('192')
                modal.get_by_role('button',name='Save PNG copy').click()
                expect(files.locator('tbody')).to_contain_text('192 × 128 px')
                files.locator('thead input[type=checkbox]').first.check()
                page.get_by_role('button',name='Delete selected (4)').click()
                expect(page.locator('.delete-media')).to_contain_text('library-check.pdf')
                with page.expect_response(lambda r:r.url.endswith('/media') and r.request.method=='DELETE') as deleted:
                    page.locator('.delete-media .ant-modal-footer .ant-btn-primary').click()
                assert deleted.value.status==204,deleted.value.text()
                expect(files.locator('tbody tr.ant-table-row')).to_have_count(0)
                assert page.request.get(pdf_link).status==404
                page.goto(base+'/admin?tab=page-S02')
                expect(page.locator('.brand-preview')).to_contain_text('Sidebar')
                page.locator('form:has(.brand-preview) input#primary').fill('#ffffff')
                expect(page.locator('.contrast-sample').first).to_contain_text('1.00:1 →')
                page.locator('form:has(.brand-preview) input#primary').fill('#192435')
                expect(page.locator('.contrast-sample').last).to_contain_text('1.00:1 →')
                page.get_by_role('button',name='Discard changes').click()
                layout = page.locator('#layout').get_by_role('radio',name='Top menu')
                layout.check()
                expect(layout).to_be_checked()
                watermark = page.locator('#watermark')
                expect(watermark).to_have_attribute('type','checkbox')
                expect(watermark).not_to_be_checked()
                watermark.press('Space')
                expect(watermark).to_be_checked()
                expect(page.locator('.brand-preview')).to_contain_text('Top menu')
                expect(page.locator('.account-watermark')).to_have_count(0)
                with page.expect_response(lambda r:r.url.endswith('/settings/ui_brand') and r.request.method=='PATCH') as published:
                    page.locator('form:has(.brand-preview) button[type=submit]').click()
                assert published.value.status==204,published.value.text()
                page.goto(base+'/admin?tab=preferences')
                expect(page.locator('.top-layout .personal-layout')).to_contain_text('Site default (Top menu)')
                expect(page.locator('.account-watermark')).to_be_visible()
                page.locator('.personal-layout').get_by_text('Sidebar',exact=True).click()
                page.reload()
                expect(page.locator('.rail')).to_be_visible()
                page.locator('.personal-layout').get_by_text('Site default',exact=False).click()
                expect(page.locator('.top-layout')).to_be_visible()
                page.goto(base+'/admin?tab=page-S02')
                page.get_by_role('button',name='Restore defaults').click()
                with page.expect_response(lambda r:r.url.endswith('/ui_brand/reset')) as restored:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert restored.value.status==204
                page.reload()
                expect(page.locator('.rail')).to_be_visible()
                expect(page.locator('.account-watermark')).to_have_count(0)
                page.goto(base+'/admin?tab=page-U08')
                for name in ('Newsroom','Local'):
                    page.locator('tr.ant-table-row').filter(has_text=name).first.locator('button.ant-table-row-expand-icon').first.click()
                expect(page.get_by_text('Desk',exact=True).first).to_be_visible()
                page.locator('.org-filters input.ant-input').first.fill('desk')
                page.locator('.dept-status').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(page.locator('.dept-status')).to_have_text('Enable')
                page.reload()
                page.locator('.dept-status-filter').click()
                page.locator('.ant-select-item-option:visible').filter(has_text='Disabled').click()
                expect(page.locator('tbody')).to_contain_text('Publishing / Newsroom / Local / Desk')
                page.locator('.dept-status').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(page.locator('.dept-status')).to_have_count(0)
                for tab,name in [('U07','External'),('U09','Reporter')]:
                    page.goto(base+'/admin?tab=page-'+tab)
                    page.locator('.org-filters input.ant-input').first.fill(name)
                    page.locator('.org-status').click()
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                    expect(page.locator('.org-status')).to_have_text('Enable')
                    page.reload()
                    page.locator('.org-status-filter').click()
                    page.locator('.ant-select-item-option:visible').filter(has_text='Disabled').click()
                    expect(page.locator('tbody')).to_contain_text(name)
                    page.locator('.org-status').click()
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                    expect(page.locator('.org-status')).to_have_count(0)
                page.goto(base+'/admin?tab=page-U07')
                for name in ('Publishing','Head office'):
                    row=page.locator('tr.ant-table-row').filter(has_text=name)
                    row.locator('.make-default').click()
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                    expect(row.locator('.default-company')).to_be_visible()
                    page.reload()
                    expect(row.locator('.default-company')).to_be_visible()
                    expect(row.locator('.org-status')).to_be_disabled()
                page.goto(base+'/admin?tab=page-S05')
                expect(page.get_by_role('tab',name='SMS',exact=True)).to_be_visible()
                expect(page.locator('.mail-settings #from_address')).to_have_value('team@example.test')
                expect(page.locator('.mail-settings #from_address')).to_have_attribute('type','email')
                page.locator('.mail-settings #from_name').fill('Draft')
                expect(page.get_by_role('button',name='Send test email')).to_be_disabled()
                page.get_by_role('button',name='Discard changes').click()
                page.get_by_role('button',name='Send test email').click()
                with page.expect_response(lambda r:r.url.endswith('/send-test')) as sent:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert sent.value.status==204,sent.value.text()
                expect(page.locator('.ant-message-success')).to_contain_text('SMTP accepted')
                page.goto(base+'/admin?tab=page-S06')
                page.locator('.parameters .ant-select').first.click()
                page.locator('.ant-select-item-option').filter(has_text='ui_security').click()
                page.get_by_placeholder('Search name or key').fill('password_min')
                param=page.locator('.parameters tbody tr').filter(has_text='ui_security.password_min')
                param.get_by_role('button').first.click()
                page.locator('.ant-drawer #password_min').fill('18')
                with page.expect_response(lambda r:r.url.endswith('/settings/ui_security') and r.request.method=='PATCH') as changed:
                    page.locator('.ant-drawer button[type=submit]').click()
                assert changed.value.status==204 and json.loads(request(api+'me'))['data']['password_min']==18
                page.locator('.parameters .ant-segmented').get_by_text('Overridden').click()
                param.get_by_role('button',name='Reset field').click()
                with page.expect_response(lambda r:r.url.endswith('/reset/password_min')) as restored:
                    page.locator('.ant-popconfirm .ant-btn-primary').click()
                assert restored.value.status==204 and json.loads(request(api+'me'))['data']['password_min']==6
                expect(param).to_have_count(0)
                page.goto(base+'/admin?tab=page-S04')
                storage=page.locator('.upload-settings')
                storage.locator('.ant-select').click()
                page.get_by_text('Private S3-compatible bucket',exact=True).last.click()
                expect(storage).to_contain_text('s3 · admin/media/')
                expect(storage).to_contain_text('Keep previous disks available')
                storage.locator('.ant-select').click()
                page.locator('.ant-select-item-option').filter(has_text='Private local disk').click()
                page.locator('.upload-settings #directory').fill('reports')
                page.get_by_role('button',name='Test storage').click()
                expect(page.locator('.ant-message-success')).to_contain_text('Draft not saved')
                assert json.loads(request(uploads))['data']['values']==baseline
                with page.expect_response(lambda r:r.url.endswith('/settings/ui_uploads') and r.request.method=='PATCH') as updated:
                    page.locator('.upload-settings button[type=submit]').click()
                assert updated.value.status==204
                page.reload()
                expect(page.locator('.upload-settings #directory')).to_have_value('reports')
                page.goto(base+'/admin?tab=page-S03')
                maintenance=page.locator('.maintenance')
                expect(maintenance).to_contain_text('Site online')
                expect(maintenance).to_contain_text('./artisan up')
                maintenance.get_by_role('button',name='Start maintenance').click()
                confirm=page.locator('.ant-modal:visible')
                confirm.locator('input[type=password]').fill(credentials['password'])
                confirm.get_by_role('button',name='Start maintenance').click()
                expect(maintenance).to_contain_text('Under maintenance')
                request(api+'me',503)
                page.reload()
                maintenance.get_by_role('button',name='End maintenance').click()
                page.locator('.ant-popconfirm .ant-btn-primary').click()
                expect(maintenance).to_contain_text('Site online')
                request(api+'me')
                registration=page.locator('.security-settings #allow_registration')
                expect(registration).to_be_checked()
                registration.click()
                expect(page.locator('.registration-impact')).to_contain_text('Public registration is closed' if args.fortify else 'No public registration routes')
                if not args.fortify:
                    methods=page.locator('.security-settings .login-methods')
                    expect(methods.get_by_label('Username',exact=True)).to_be_disabled()
                    email_method=methods.get_by_label('Email',exact=True)
                    email_method.uncheck()
                    expect(page.locator('.security-settings .ant-form-item-explain-error')).to_contain_text('Select at least one sign-in method')
                    email_method.check()
                    expect(page.locator('.login-impact')).to_contain_text('After saving: Email')
                expect(page.locator('.security-settings #password_min')).to_have_value('6')
                expect(page.locator('.security-settings').get_by_role('button',name='Refresh',exact=True)).to_have_count(0)
                page.locator('.security-settings #password_min').fill('16')
                if not args.fortify:
                    page.locator('.security-settings #session_minutes').fill('60')
                    expect(page.locator('.session-impact')).to_contain_text('After 60 minutes')
                page.locator('.security-settings .ant-select:has(#password_composition)').click()
                composition='Uppercase, lowercase, numbers and symbols'
                page.locator('.ant-select-item-option:visible').filter(has_text=composition).click()
                expect(page.locator('.security-settings .ant-alert')).to_contain_text(composition)
                expect(page.locator('.security-settings .ant-alert')).to_contain_text('16 characters')
                with page.expect_response(lambda r:r.url.endswith('/settings/ui_security') and r.request.method=='PATCH') as saved:
                    page.locator('.security-settings button[type=submit]').click()
                assert saved.value.status==204,saved.value.text()
                page.reload()
                expect(page.locator('.security-settings #password_min')).to_have_value('16')
                expect(registration).not_to_be_checked()
                if not args.fortify:
                    expect(page.locator('.security-settings #session_minutes')).to_have_value('60')
                expect(page.locator('.security-settings .ant-alert')).to_contain_text(composition)
                assert json.loads(request(api+'me'))['data']['password_composition']=='strong'
                if not args.fortify:
                    expect(email_method).to_be_checked()
                    expect(methods.get_by_role('switch')).not_to_be_checked()
                    assert json.loads(request(security))['data']['values']['login_mode']=='email'
                assert json.loads(request(api+'me'))['data']['password_min']==16
                if not args.fortify:
                    page.locator('.security-settings #email_code').click()
                    with page.expect_response(lambda r:r.url.endswith('/settings/ui_security') and r.request.method=='PATCH') as updated:
                        page.locator('.security-settings button[type=submit]').click()
                    assert updated.value.status==204,updated.value.text()
                    request(mail+'/reset',409,snapshot(saved_mail),token)
                    guest_page=browser.new_page(locale='en-US',viewport={'width':390,'height':810},user_agent='Deadline browser')
                    guest_page.goto(base+'/admin')
                    guest_page.get_by_role('tab',name='Email code').click()
                    guest_page.locator('[autocomplete=email]').fill('admin@example.test')
                    with guest_page.expect_response(lambda r:r.url.endswith('/login/code')) as issued:
                        guest_page.get_by_role('button',name='Send code').click()
                    assert issued.value.status==204,issued.value.text()
                    letter=message_from_bytes(smtp.messages.pop(),policy=email_policy.default)
                    assert letter['Subject']=='OpenRust Admin Login'
                    code=re.search(r'\d{6}',letter.get_body().get_content()).group()
                    guest_page.locator('[autocomplete=one-time-code]').fill(code)
                    guest_page.get_by_role('button',name='Sign in').click()
                    expect(guest_page.locator('.workspace')).to_be_visible()
                    if args.database_sessions:
                        guest_page.goto(base+'/admin?tab=queue',wait_until='networkidle')
                        with closing(sqlite3.connect(db)) as conn, conn:
                            sid,body=conn.execute("SELECT id,payload FROM sessions WHERE user_id=1 AND user_agent='Deadline browser'").fetchone()
                            attrs=json.loads(base64.b64decode(body))
                            attrs['admin']['session_start']['at']-=3601
                            conn.execute('UPDATE sessions SET payload=? WHERE id=?',(base64.b64encode(json.dumps(attrs).encode()).decode(),sid))
                        with guest_page.expect_response(lambda r:'/dashboard/queue' in r.url and r.status==401):
                            guest_page.get_by_role('button',name='Refresh',exact=True).click()
                        expect(guest_page.locator('.login .ant-alert')).to_contain_text('Your session ended')
                        expect(guest_page.locator('.workspace')).to_have_count(0)
                        guest_page.locator('[autocomplete=username]').fill(credentials['email'])
                        guest_page.locator('[autocomplete=current-password]').fill(credentials['password'])
                        guest_page.get_by_role('button',name='Sign in').click()
                        expect(guest_page.locator('.workspace')).to_be_visible()
                    guest_page.close()
                    events=json.loads(request(api+'audit?event=admin.api.login'))['data']['items']
                    assert any(e.get('action')=='email_code' and e['actor']=='1' for e in events)
                    assert code not in json.dumps(events[0].get('action'))
                    page.locator('.security-settings #password_login').click()
                    expect(page.locator('.security-settings .ant-alert-warning')).to_contain_text('Before disabling passwords')
                    with page.expect_response(lambda r:r.url.endswith('/settings/ui_security') and r.request.method=='PATCH') as updated:
                        page.locator('.security-settings button[type=submit]').click()
                    assert updated.value.status==204,updated.value.text()
                    assert json.loads(request(api+'session'))['data']['login_methods']==['email_code']
                    policy=json.loads(request(security))['data']
                    request(security,204,dict(snapshot(policy),values={'email_code':False,'password_login':True}),token,'PATCH')
                page.goto(base+'/admin?tab=page-W02')
                expect(page.locator('.activity-widget')).to_contain_text('Latest records')
                page.goto(base+'/admin?tab=page-M02')
                expect(page).to_have_url(base+'/admin?tab=queue')
                if args.database_queue:
                    # 长浏览器流程可能超过心跳窗口，在展示前让真实调度器和 Worker 再运行一次。
                    artisan('schedule:run')
                    artisan('queue:work','database','--queue=default','--stop-when-empty','--tries=1','--memory=256')
                    page.clock.install()
                for kind in ['schedule','queue']:
                    page.goto(base+'/admin?tab='+kind)
                    if kind=='queue' and env['QUEUE_CONNECTION']=='sync':
                        expect(page.get_by_text('No individual worker controls on this connection',exact=True)).to_be_visible()
                        for label in ['Pause','Resume']:
                            expect(page.get_by_role('button',name=label,exact=True)).to_have_count(0)
                            request(api+'dashboard/queue/'+label.lower(),409,{},csrf)
                        continue
                    if args.database_queue:
                        expect(page.get_by_role('main').get_by_text('Recent activity', exact=True)).to_be_visible()
                        page.get_by_role('switch', name='Refresh every 15 seconds').click()
                        if kind == 'queue':
                            artisan('queue:pause', '--all')
                            with page.expect_response(lambda response: response.url.endswith('/dashboard/queue'), timeout=5000):
                                page.clock.fast_forward(16000)
                            expect(page.get_by_text('Globally paused', exact=True)).to_be_visible()
                            expect(page.get_by_role('button', name='Pause', exact=True)).to_be_enabled()
                            artisan('queue:resume', '--all')
                            page.clock.fast_forward(16000)
                            expect(page.get_by_text('Globally paused', exact=True)).to_be_hidden()
                    for label in ['Pause','Resume']:
                        page.get_by_role('button',name=label,exact=True).click(timeout=5000)
                        page.locator('.ant-popconfirm .ant-btn-primary').click(timeout=5000)
                        expect(page.get_by_text('Paused' if label=='Pause' else 'Not paused',exact=True)).to_be_visible()
                if args.database_queue:
                    for tab,label in [('failures','fixture.missing'),('batches','Fixture batch'),('system','Service health')]:
                        page.goto(base+'/admin?tab='+tab)
                        expect(page.get_by_text(label,exact=True).first).to_be_visible()
                for module in args.module:
                    resource = 'blog-articles' if module=='blog' else 'forum-topics'
                    if args.protected_summary and module=='blog':
                        read='blog.article.fields.summary.read'
                        write='blog.article.fields.summary.write'
                        with closing(sqlite3.connect(db)) as connection,connection:
                            connection.execute('DELETE FROM admin_role_permissions WHERE role_id=? AND ability IN (?,?)',(admin_role,read,write))
                        page.goto(base+'/admin/'+resource)
                        page.get_by_role('button',name='Create',exact=True).click()
                        expect(page.locator('input#title')).to_be_visible()
                        expect(page.locator('#summary')).to_have_count(0)
                        with closing(sqlite3.connect(db)) as connection,connection:
                            connection.executemany('INSERT INTO admin_role_permissions(role_id,ability) VALUES(?,?)',[(admin_role,read),(admin_role,write)])
                        page.goto(base+'/admin/roles?tab=permissions')
                        page.get_by_placeholder('Resource, action or permission key').fill('blog.article.fields.summary')
                        for ability in (read,write):expect(page.locator(f'thead span[title="{ability}"]').first).to_be_visible()
                    page.goto(base+'/admin/'+resource)
                    page.get_by_role('button',name='Create',exact=True).click(timeout=5000)
                    page.locator('input#title').fill('界面创建 '+module,timeout=5000)
                    if args.protected_summary and module=='blog':page.locator('#summary').fill('授权摘要')
                    page.locator('textarea:visible').first.fill('独立模块内容',timeout=5000)
                    if module=='forum':
                        page.locator('.ant-form-item').filter(has_text='Topic type').locator('.ant-select').last.click()
                        page.locator('.ant-select-item-option').filter(has_text='Community discussion').click()
                        # 关闭动画期间浮层仍锚定在选择时的视口，确认已经收起再测各宽度。
                        expect(page.locator('.ant-select-dropdown:visible')).to_have_count(0)
                        expect(page.locator('.ant-form-item:has(#kind) .ant-select')).to_contain_text('Community discussion')
                    expect(page.locator('label[for=title]')).to_have_text('Title')
                    screen = page.viewport_size
                    screenshots = Path(__file__).resolve().parents[2] / 'target/tmp/admin-layout'
                    screenshots.mkdir(parents=True, exist_ok=True)
                    for width in [1440, 1024, 768, 390]:
                        page.set_viewport_size(dict(width=width,height=900))
                        save = page.locator('.editor-actions button[type=submit]')
                        expect(save).to_be_in_viewport(ratio=1)
                        page.screenshot(path=screenshots / f'{module}-{width}.png',animations='disabled')
                        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), (module,width)
                        expect(page.locator('input#title')).to_have_value('界面创建 '+module)
                    page.set_viewport_size(screen)
                    page.get_by_role('button',name='Save',exact=True).click()
                    expect(page.get_by_text('界面创建 '+module,exact=True).first).to_be_visible()
                    export_button = page.get_by_role('button',name='Export Excel',exact=True)
                    csv_button = page.get_by_role('button', name='Export CSV', exact=True)
                    if 'admin.users.export' in json.loads(request(api+'me'))['data']['abilities']:
                        from zipfile import ZipFile
                        with page.expect_download() as download:
                            export_button.click()
                        assert download.value.suggested_filename == resource+'.xlsx'
                        with ZipFile(download.value.path()) as book:
                            strings = book.read('xl/sharedStrings.xml').decode()
                            assert '界面创建 '+module in strings and '独立模块内容' not in strings
                        with page.expect_download() as download:
                            csv_button.click()
                        assert download.value.suggested_filename == resource+'.csv'
                        content = download.value.path().read_bytes()
                        assert content.startswith(b'\xef\xbb\xbf')
                        assert '界面创建 '+module in content.decode('utf-8-sig') and '独立模块内容' not in content.decode('utf-8-sig')
                    else:
                        expect(export_button).to_have_count(0)
                        expect(csv_button).to_have_count(0)
                    result = json.loads(request(api+resource))['data']
                    assert result[0]['title']=='界面创建 '+module
                    if args.protected_summary and module=='blog':assert result[0]['summary']=='授权摘要'
                    assert result[0]['revision']==1
                    key = str(result[0]['id'])
                    item_url = api + resource + '/' + key
                    page.goto(base + '/admin/' + resource + '?edit=' + key)
                    editor = page.locator('input#title')
                    expect(editor).to_have_value('界面创建 ' + module)
                    editor.fill('本地未提交 ' + module)
                    request(item_url,200,{'title':'已保存 '+module,'versions':{key:1}},login['csrf_token'],'PATCH')
                    with page.expect_response(lambda r: r.url.endswith('/'+resource+'/'+key) and r.request.method=='PATCH') as stale:
                        page.get_by_role('button',name='Save',exact=True).click()
                    assert stale.value.status == 409
                    expect(editor).to_have_value('本地未提交 ' + module)
                    persisted = json.loads(request(item_url))['data']
                    assert persisted['title']=='已保存 '+module and persisted['revision']==2
                    request(item_url,409,{'versions':{key:1}},login['csrf_token'],'DELETE')
                    page.once('dialog', lambda dialog: dialog.accept())
                    page.get_by_role('button',name='Records',exact=True).click()
                    revision = 2
                    if module=='blog':
                        page.goto(base+'/admin/'+resource)
                        row=page.get_by_role('row').filter(has_text='已保存 '+module)
                        row.get_by_role('button',name='Restore draft',exact=True).click()
                        drawer=page.get_by_role('dialog')
                        drawer.locator('input#source_revision').fill('1')
                        with page.expect_response('**/actions/restore') as restored:
                            drawer.locator('button[type=submit]').click()
                        assert restored.value.status==200
                        row=page.get_by_role('row').filter(has_text='界面创建 '+module)
                        row.get_by_role('button',name='View',exact=True).click()
                        timeline=page.locator('[data-slot="record"]')
                        expect(timeline.get_by_role('region',name='Recent revisions').locator('.ant-timeline')).to_be_visible()
                        expect(timeline).to_contain_text('Recent revisions')
                        expect(timeline).to_contain_text('#3 ← #1')
                        revision=3
                        page.goto(base+'/admin/'+resource)
                        print('Blog draft restore and history PASS',flush=True)
                    request(item_url,200,{'versions':{key:revision}},login['csrf_token'],'DELETE')
                    request(item_url,404)
                    with closing(sqlite3.connect(db)) as connection:
                        table = resource.replace('-','_')
                        archived = connection.execute(
                            f'SELECT author_id,revision,deleted_at FROM {table} WHERE id=?',(int(key),)
                        ).fetchone()
                        assert archived[:2] == (1,revision+1) and archived[2] is not None, archived
                    expect(page.get_by_role('button',name='Create',exact=True)).to_be_visible()
                    print('Versioned editor PASS', resource, flush=True)
                    if module == 'blog' and 'blog.article.import' in json.loads(request(api+'me'))['data']['abilities']:
                        page.goto(base+'/admin/'+resource+'?locale=en')
                        label = 'Import Excel / CSV'
                        page.get_by_role('button', name=label, exact=True).click()
                        with page.expect_download() as template:
                            page.get_by_role('button', name='Template CSV').click()
                        assert template.value.suggested_filename == resource+'-template.csv'
                        assert template.value.path().read_text('utf-8-sig').strip() == '"title","summary","content"'
                        with page.expect_file_chooser() as choose:
                            page.get_by_role('button', name='Choose file').click()
                        with page.expect_response('**/import/preview') as parsed:
                            choose.value.set_files(dict(name='draft.csv',mimeType='text/csv',buffer=b'title,content\r\nDraft CSV,body\r\n'))
                        assert parsed.value.json()['data'] == dict(total=1,failures=[])
                        assert not json.loads(request(api+resource+'?search=Draft%20CSV'))['data']
                        with page.expect_response('**/blog-articles/import') as created:
                            page.get_by_role('dialog').get_by_role('button', name=label, exact=True).click()
                        assert created.value.status == 201, created.value.text()
                        imported, = created.value.json()['data']['ids']
                        url = api+resource+'/'+str(imported)
                        draft = json.loads(request(url+'?blocks=1'))
                        assert draft['data']['title']=='Draft CSV' and draft['data']['revision']==1
                        assert draft['blocks'][0]['items'][0][0]=='#1'
                        request(url,200,{'versions':{str(imported):1}},login['csrf_token'],'DELETE')
                        request(url+'/force',200,{'versions':{str(imported):2}},login['csrf_token'],'DELETE')
                        print('Resource CSV template, preview and Blog draft history PASS',flush=True)
                browser.close()
        for kind in ['schedule', 'queue']:
            endpoint = api + 'dashboard/' + kind
            state = json.loads(request(endpoint))['data']
            if kind == 'queue' and not (args.inbox or args.database_queue):
                assert state['connection']=='sync' and not state['controllable']
                request(endpoint + '/pause',409,{},login['csrf_token'])
                continue
            assert not state['paused']
            if kind == 'queue':
                assert state['sizes']['pending']==0 and state['connection']=='database'
            for action in ['pause','resume']:
                request(endpoint + '/' + action,204,{},login['csrf_token'])
                assert json.loads(request(endpoint))['data']['paused'] == (action=='pause')
                if kind == 'schedule':
                    cli = subprocess.check_output([binary,'artisan','schedule:list','--status-json'],cwd=root,env=env,timeout=15)
                    assert json.loads(cli)['paused'] == (action=='pause')
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('DELETE FROM admin_role_permissions WHERE ability=?',(f'admin.{kind}.control',))
            request(endpoint)
            request(endpoint + '/pause',403,{},login['csrf_token'])
        # 浏览器操作可能跨过上一个限流窗口。用不会投递邮件的无效请求消耗剩余名额。
        if args.browser:
            for _ in range(3):
                request(send,(422,429),dict(test_message,to='reader@example.test'),token)
        request(send,429,test_message,token)
        if args.api_only:
            assert not smtp.messages
        else:
            assert len(smtp.messages)==1
            letter=message_from_bytes(smtp.messages[0],policy=email_policy.default)
            assert letter['To'].addresses[0].addr_spec=='admin@example.test'
            assert letter['From'].addresses[0].addr_spec=='team@example.test'
            assert letter['From'].addresses[0].display_name=='Editorial'
            assert letter['Subject']=='OpenRust Admin SMTP'
        sent_log=json.loads(request(api+'audit?event=admin.api.settings.ui_mail.send_test'))['data']['items']
        assert any(r['status']==(502 if args.api_only else 204) for r in sent_log)
        assert 'example.test' not in json.dumps(sent_log)
        request(mail+'/reset',204,snapshot(saved_mail),token)
        assert json.loads(request(mail))['data']['values']==mail_data['values']
        menus = {entry['resource'] for entry in json.loads(request(api+'menus'))['data']}
        for module, resource, extra in [('blog','blog-articles',{'summary':'简述'}),('forum','forum-topics',{'kind':'discussion'})]:
            path = api + resource
            if module not in args.module:
                assert resource not in menus
                request(path,404)
                continue
            assert resource in menus
            payload = dict(title='模块示例',content='测试正文',**extra)
            request(path,422,dict(payload,author_id=2),login['csrf_token'])
            if module=='forum':
                request(path,422,dict(payload,kind='unknown'),login['csrf_token'])
            record = json.loads(request(path,201,payload,login['csrf_token']))['data']['id']
            item = path + f'/{record}'
            request(item,200,{'title':'更新标题','versions':{str(record):1}},login['csrf_token'],'PATCH')
            assert json.loads(request(item))['data']['title']=='更新标题'
            def policy(op,mode,ids=None,status=204):
                request(scope_path,status,dict(operation=op,resource=resource,mode=mode,departments=ids or []),login['csrf_token'],'PUT')
            assert scopes['custom'][resource]['custom:group']=='同一启用分组'
            def change_mode(op,old,new,status=204):
                request(scope_path,status,dict(operation=op,resource=resource,mode=new,departments=[],original=dict(mode=old,departments=[])),login['csrf_token'],'PUT')
            change_mode('read','inherit','custom:missing',422)
            policy('read','custom:group',status=422)
            for op in ['read','write']:
                change_mode(op,'inherit','custom:group')
            policy('read','all',status=409)
            change_mode('read','inherit','all',409)
            group_preview=api+f'roles/scopes/preview/1?operation=read&resource={resource}'
            def group_owners():
                return sorted(row['id'] for row in json.loads(request(group_preview))['data'])
            request(archive,200,dict(team,enabled=False),csrf,'PUT')
            assert group_owners()==[]
            assert not json.loads(request(group_preview+f'&group_id={dest}'))['data']
            request(item,404)
            request(item,404,{'title':'denied','versions':{str(record):2}},csrf,'PATCH')
            request(path,403,payload,csrf)
            request(archive,200,dict(team,enabled=True),csrf,'PUT')
            if args.browser:
                request(archive+'/members',204,dict(ids=[2]),csrf,'PUT')
            assert group_owners()==[1,2]
            assert json.loads(request(group_preview+f'&group_id={dest}&search=Reader'))['data']==[dict(id=2,name='Reader')]
            for invalid in ('group_id=0','group_id=bad','primary=2','primary=false'):
                request(group_preview+'&'+invalid,422)
            request(item,200,{'title':'更新标题','versions':{str(record):2}},csrf,'PATCH')
            assert json.loads(request(path))['meta']['total']==1
            request(archive+'/members',204,dict(ids=[1]),csrf,'DELETE')
            assert group_owners()==[]
            request(item,404)
            assert json.loads(request(api+'dashboard'))['data']['counts'][resource]==0
            request(archive+'/members',204,dict(ids=[1]),csrf,'PUT')
            if args.browser:
                request(archive+'/members',204,dict(ids=[2]),csrf,'DELETE')
            audit=json.loads(request(api+'audit?event=admin.api.scopes.save'))['data']['items']
            assert any(r.get('resource')==resource and r.get('mode')=='custom:group' and r.get('action')=='write.custom' for r in audit)
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute("UPDATE admin_data_scopes SET mode='custom:retired' WHERE role_id=? AND resource=? AND operation='read'",(role,resource))
            assert group_owners()==[]
            request(item,404)
            change_mode('read','custom:retired','inherit')
            change_mode('write','custom:group','inherit')
            policy('read','selected',[],422)
            policy('read','selected',[999999],404)
            request(dept_status,204,{'enabled':False},token,'PUT')
            policy('read','selected',[leaf],404)
            request(dept_status,204,{'enabled':True},token,'PUT')
            policy('read','selected',[leaf])
            request(dept_status,409,{'enabled':False},token,'PUT')
            policy('read','department')
            policy('write','selected',[department])
            request(item,404)
            request(item,404,{'title':'blocked','versions':{str(record):3}},login['csrf_token'],'PATCH')
            request(item,404,{'versions':{str(record):3}},login['csrf_token'],'DELETE')
            request(path,403,payload,login['csrf_token'])
            assert json.loads(request(path))['meta']['total']==0
            assert json.loads(request(api+'dashboard'))['data']['counts'][resource]==0
            preview=api+f'roles/scopes/preview/1?operation=read&resource={resource}'
            def counts(user=1,operation='read'):
                return json.loads(request(effective+str(user),200,dict(operation=operation,resource=resource),token))['data']
            assert counts()['counts']==dict(view_any=0,view=0)
            assert counts(operation='write')['counts']==dict(update=0,delete=0)
            assert not counts(2)['access']
            request(effective+'999999',404,dict(operation='read',resource=resource),token)
            assert not json.loads(request(preview))['data']
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.executemany('INSERT INTO admin_assignments(user_id,department_id,position_id) VALUES (?,?,?)',[(1,department,position),(2,department,position)])
            assert len(json.loads(request(preview))['data'])==2
            assert counts()['counts']==dict(view_any=1,view=1)
            assert counts(operation='write')['counts']==dict(update=1,delete=1)
            assert json.loads(request(item))['data']['title']=='更新标题'
            request(item,200,{'title':'Allowed','versions':{str(record):3}},login['csrf_token'],'PATCH')
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('DELETE FROM admin_assignments WHERE department_id=?',(department,))
            request(item,404)
            assert json.loads(request(path+'?search=Allowed'))['meta']['total']==0
            policy('read','department_tree',[newsroom],422)
            policy('read','department_tree')
            policy('write','department_tree')
            stale=dict(operation='read',resource=resource,mode='all',departments=[],original=dict(mode='department',departments=[]))
            request(scope_path,409,stale,login['csrf_token'],'PUT')
            request(item,404)
            request(path,403,payload,login['csrf_token'])
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('INSERT INTO admin_assignments(user_id,department_id,position_id) VALUES (1,?,?)',(newsroom,editor_position))
            assignment=org+f'/members/2/{leaf}/{reporter_position}'
            request(assignment,204,{},login['csrf_token'],'PUT')
            def owners():
                return sorted(r['id'] for r in json.loads(request(preview))['data'])
            assert owners()==[1,2]
            by_company=preview+f'&organization_id={company}'
            by_leaf=preview+f'&department_id={leaf}'
            by_newsroom=by_company+f'&department_id={newsroom}'
            for invalid in ('0','-1','bad'):
                request(preview+'&department_id='+invalid,422)
            assert json.loads(request(by_leaf))['data']==[dict(id=2,name='Reader')]
            assert json.loads(request(by_leaf+'&primary=1'))['meta']['total']==0
            assert json.loads(request(by_leaf+f'&organization_id={other_company}'))['meta']['total']==0
            assert json.loads(request(by_newsroom+'&search=Reader'))['meta']['total']==0
            request(preview+'&organization_id=0',422)
            request(preview+'&organization_id=Publishing',422)
            assert json.loads(request(preview+f'&organization_id={other_company}'))['meta']['total']==0
            assert json.loads(request(by_company+'&search=Reader'))['data']==[dict(id=2,name='Reader')]
            additional=org+f'/members/2/{newsroom}/{editor_position}'
            request(additional,204,{},login['csrf_token'],'PUT')
            request(primary,204,select_post,csrf,'PUT')
            assert json.loads(request(by_leaf+'&primary=1'))['data']==[dict(id=2,name='Reader')]
            assert not json.loads(request(by_newsroom+'&primary=1&search=Reader'))['data']
            assert json.loads(request(by_newsroom+'&search=Reader'))['meta']['total']==1
            assert json.loads(request(by_company))['meta']['total']==2
            request(additional,204,{},login['csrf_token'],'DELETE')
            request(item,200,{'title':'Tree','versions':{str(record):4}},login['csrf_token'],'PATCH')
            policy('read','department')
            assert owners()==[1]
            assert json.loads(request(by_leaf))['meta']['total']==0
            assert json.loads(request(by_company+'&search=Reader'))['meta']['total']==0
            policy('read','selected',[leaf])
            stale['original']=dict(mode='selected',departments=[newsroom])
            request(scope_path,409,stale,login['csrf_token'],'PUT')
            assert owners()==[2]
            request(assignment,204,new_job,token,'PATCH')
            assert owners()==[] and not json.loads(request(by_leaf))['data']
            assert not json.loads(request(by_newsroom+'&primary=1'))['data']
            request(additional,204,dict(organization=company,department=leaf,position=reporter_position),token,'PATCH')
            assert owners()==[2]
            assert json.loads(request(by_leaf+'&primary=1'))['meta']['total']==1
            policy('read','department_tree')
            with closing(sqlite3.connect(db)) as connection, connection:
                table=resource.replace('-','_')
                connection.execute(f'UPDATE {table} SET author_id=2 WHERE id=?',(record,))
            request(item,404)
            request(item,404,{'title':'Blocked','versions':{str(record):5}},login['csrf_token'],'PATCH')
            request(org+f'/departments/{branch}',200,dict(name='Local',parent_id=0),login['csrf_token'],'PUT')
            assert owners()==[1]
            policy('read','all')
            assert 2 in owners()
            assert counts()['counts']==dict(view_any=0,view=0)
            ability={'blog':'blog.article','forum':'forum.topic'}[module]+'.view_any'
            with closing(sqlite3.connect(db)) as connection, connection:
                probe_role=connection.execute('INSERT INTO admin_roles(name) VALUES (?)',('check-'+module,)).lastrowid
                connection.execute('INSERT INTO admin_role_users(role_id,user_id) VALUES (?,2)',(probe_role,))
                connection.executemany('INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,?)',[(probe_role,'admin.access'),(probe_role,ability)])
            assert counts(2)['counts']==dict(view_any=1,view=None)
            assert json.loads(request(api+'me'))['data']['id']==1
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('INSERT INTO admin_suspensions(user_id) VALUES (2)')
            assert not counts(2)['access'] and counts(2)['counts']==dict(view_any=None,view=None)
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('DELETE FROM admin_suspensions WHERE user_id=2')
                connection.execute('DELETE FROM admin_role_users WHERE role_id=?',(probe_role,))
                connection.execute('DELETE FROM admin_role_permissions WHERE role_id=?',(probe_role,))
                connection.execute('DELETE FROM admin_roles WHERE id=?',(probe_role,))
                connection.execute('DELETE FROM admin_role_permissions WHERE role_id=? AND ability=?',(admin_role,ability))
            request(effective+'1',403,dict(operation='read',resource=resource),token)
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute('INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,?)',(admin_role,ability))
            checks=json.loads(request(api+'audit?event=admin.api.scopes.effective'))['data']['items']
            assert any(r.get('action')==resource and r['user']==2 and r['actor']=='1' for r in checks)
            request(item,404)
            policy('read','department_tree')
            request(org+f'/departments/{branch}',200,dict(name='Local',parent_id=newsroom),login['csrf_token'],'PUT')
            assert owners()==[1,2]
            request(assignment,204,{},login['csrf_token'],'DELETE')
            assert owners()==[1]
            assert json.loads(request(by_company))['meta']['total']==1
            with closing(sqlite3.connect(db)) as connection, connection:
                connection.execute(f'UPDATE {table} SET author_id=1 WHERE id=?',(record,))
                connection.execute('DELETE FROM admin_assignments WHERE department_id=?',(newsroom,))
            request(item,404)
            assert any(r.get('action')=='read.department_tree' for r in json.loads(request(api+'audit?event=admin.api.scopes.save'))['data']['items'])
            policy('read','own')
            assert len(json.loads(request(preview))['data'])==1
            request(item)
            policy('read','inherit')
            policy('write','inherit')
            with closing(sqlite3.connect(db)) as connection, connection:
                table = resource.replace('-','_')
                # 编辑器的删除样本仍留在回收站，归属变更只针对当前唯一的正常记录。
                archived = f'SELECT id,author_id,revision,deleted_at FROM {table} WHERE deleted_at IS NOT NULL ORDER BY id'
                before = connection.execute(archived).fetchall()
                active = connection.execute(f'SELECT id FROM {table} WHERE author_id=1 AND deleted_at IS NULL').fetchall()
                assert active == [(record,)], (resource,active)
                assert connection.execute(
                    f'UPDATE {table} SET author_id=2 WHERE id=? AND author_id=1 AND deleted_at IS NULL',
                    (record,),
                ).rowcount == 1
                assert connection.execute(archived).fetchall() == before
            request(item,404)
            assert json.loads(request(path))['meta']['total']==0
        if args.site_settings:
            assert json.loads(request(api + 'settings'))['data'][0]['editable']
            path = api + 'settings/site'
            assert not json.loads(request(path))['data']['resettable']
            request(path+'/reset',404,{},login['csrf_token'])
            original = json.loads(request(path))['data']['values']
            assert set(original) == {'title', 'registration_enabled'}
            change = {'original': original, 'values': {'title': '示例网站', 'registration_enabled': True}}
            request(path, 204, change, login['csrf_token'], 'PATCH')
            request(path, 409, change, login['csrf_token'], 'PATCH')
            assert json.loads(request(path))['data']['values'] == change['values']
        tasks = [item for item in json.loads(request(api + 'menus'))['data'] if item['resource'] == 'todos']
        assert len(tasks) == 1 and tasks[0]['personal'] and tasks[0]['personal_tasks']
        assert json.loads(request(api + 'dashboard'))['data']['counts']['todos'] == 0
        todo = dict(title='检查首装', content='- [ ] 复核菜单', priority='urgent', status='pending')
        record = json.loads(request(api + 'todos', 201, todo, login['csrf_token']))['data']['id']
        path = api + f'todos/{record}'
        request(path, 200, {'status':'done'}, login['csrf_token'], 'PATCH')
        assert json.loads(request(path))['data']['content'] == todo['content']
        assert json.loads(request(api + 'todos?filter%5Bstatus%5D=done'))['meta']['total'] == 1
        request(path, 200, {'status':'pending'}, login['csrf_token'], 'PATCH')
        if args.preview:
            print(base + '/admin', flush=True)
            try:
                server.wait(timeout=180)
            except subprocess.TimeoutExpired:
                pass
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute("DELETE FROM admin_role_permissions WHERE ability IN ('admin.queue.view','admin.users.manage','admin.dictionaries.manage')")
        request(dictionaries,403)
        request(dictionaries,403,labels,login['csrf_token'])
        request(groups,403)
        assert not json.loads(request(api+'roles/scopes'))['data']['can_filter_groups']
        if args.module:
            request(group_preview+f'&group_id={dest}',403)
        request(groups,403,payload,csrf)
        request(move,403,{'ids':[1]},csrf)
        assert not json.loads(request(directory+'/U02'))['data']['connected']
        assert not json.loads(request(directory+'/M02'))['data']['connected']
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.menus.manage'")
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.settings.website.update'")
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_security.update'")
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_uploads.update'")
            connection.execute("DELETE FROM admin_role_permissions WHERE ability='admin.settings.ui_mail.update'")
            connection.execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.roles.manage'",(admin_role,))
        request(actors,403)
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,'admin.roles.manage')",(admin_role,))
            connection.execute("UPDATE admin_roles SET name='delegated-manager' WHERE id=?",(admin_role,))
        request(actors,403)
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute("UPDATE admin_roles SET name='administrator' WHERE id=?",(admin_role,))
        request(mail,403,dict(snapshot(saved_mail),values=sender),token,'PATCH')
        request(uploads+'/test',403,draft,login['csrf_token'])
        request(uploads,403,draft,login['csrf_token'],'PATCH')
        current_policy=json.loads(request(security))['data']['values']
        request(security,403,dict(original=current_policy,values={'login_mode':'configured'}),login['csrf_token'],'PATCH')
        assert json.loads(request(security))['data']['values']==current_policy
        request(security+'/reset/attempts',403,snapshot(same),login['csrf_token'])
        request(security+'/reset',403,dict(original=current_policy),login['csrf_token'])
        current_site=json.loads(request(website))['data']['values']
        request(website+'/reset',403,{'original':current_site},login['csrf_token'])
        request(directory,403)
        request(directory+'/M02',403)
        if not args.fortify:
            previous_client=client
            client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
            client.addheaders=[('User-Agent','Shared guard fixture')]
            guest=json.loads(request(api+'session'))['data']
            request(api+'login',200,credentials,guest['csrf_token'])
            second=client
            client=previous_client
            devices=api+'me/devices'
            data=json.loads(request(devices))['data']
            assert data['listed']==args.database_sessions and data['items'][0]['current']
            fields={'current','ip','agent','last_activity'}
            assert set(data['items'][0])==fields
            assert all(set(i)==fields|{'device'} and len(i['device'])==64 for i in data['items'][1:])
            assert sum(i['current'] for i in data['items'])==1
            if args.database_sessions:
                assert len(data['items'])>=2 and all(i['last_activity'] for i in data['items'][1:])
                selected=next(i['device'] for i in data['items'] if i['agent']=='Shared guard fixture')
                # 列表返回后另一守卫登录同一会话，旧选择也不能删除共用会话。
                with closing(sqlite3.connect(db)) as conn, conn:
                    raw,original=conn.execute("SELECT id,payload FROM sessions WHERE user_agent='Shared guard fixture' AND user_id=1").fetchone()
                    assert raw not in json.dumps(data)
                    attrs=json.loads(base64.b64decode(original))
                    mixed=base64.b64encode(json.dumps(dict(attrs, login_secondary=2)).encode()).decode()
                    conn.execute('UPDATE sessions SET payload=? WHERE id=?',(mixed,raw))
                request(devices,404,dict(device=selected,current_password=credentials['password']),login['csrf_token'],'DELETE')
                shared=next(i for i in json.loads(request(devices))['data']['items'] if i['agent']=='Shared guard fixture')
                assert 'device' not in shared
                with closing(sqlite3.connect(db)) as conn, conn:
                    assert conn.execute('UPDATE sessions SET payload=? WHERE id=? AND payload=?',(original,raw,mixed)).rowcount==1
            else:
                assert len(data['items'])==1
            proof={'current_password':credentials['password']}
            request(api+'me/other-sessions',422,{'current_password':'invalid'},login['csrf_token'],'DELETE')
            request(api+'me/other-sessions',204,proof,login['csrf_token'],'DELETE')
            assert len(json.loads(request(devices))['data']['items'])==1
            assert json.loads(request(api+'audit?event=admin.api.other-sessions.destroy'))['data']['items'][0]['status']==204
            client=second
            request(devices,401)
            client=previous_client
        with closing(sqlite3.connect(db)) as connection, connection:
            connection.execute('DELETE FROM admin_role_users')
        request(api + 'me', 403)
        request(api + 'me/devices', 403)
        request(api + 'me/devices',403,{},login['csrf_token'],'DELETE')
        request(roster_url,403)
        request(leader,403,dict(leader_id=0,original=0),login['csrf_token'],'PUT')
        request(company_leader,403,dict(leader_id=0,original=0),login['csrf_token'],'PUT')
        request(company_roster,403)
        request(primary,403,select_post,login['csrf_token'],'PUT')
        request(roster_users+f'companies:{company}',403)
        request(jobs,403,new_job,login['csrf_token'],'PATCH')
        request(dept_status,403,{'enabled':False},login['csrf_token'],'PUT')
        request(switch,403,{'original':first_company},login['csrf_token'],'PUT')
        for url in (company_status,position_status):
            request(url,403,{'enabled':False},login['csrf_token'],'PUT')
        request(api + 'todos', 403)
        request(api + 'audit', 403)
        request(api + 'settings/ui_brand', 403)
        request(website,403)
        request(api + 'dashboard/schedule/pause',403,{},login['csrf_token'])
        request(api + 'logout', 204, {}, login['csrf_token'])
        request(api + 'me', 401)
    finally:
        smtp.shutdown()
        smtp.server_close()
        if server.poll() is None:
            server.send_signal(signal.CTRL_BREAK_EVENT if os.name == 'nt' else signal.SIGINT)
            server.wait(timeout=15)
    print('Admin HTTP PASS')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--protected-summary',action='store_true',help='用于在博客 Articles 声明 PROTECTED_FIELDS 为 &["summary"] 的隔离应用')
    parser.add_argument('--api-only', action='store_true')
    parser.add_argument('--module',action='append',choices=['blog','forum'],default=[])
    parser.add_argument('--database-queue',action='store_true')
    parser.add_argument('--database-sessions',action='store_true')
    parser.add_argument('--browser',action='store_true',help='在数据库队列模式下验证监控界面')
    parser.add_argument('--page', action='store_true', help='验证指南页面与主题配置缓存')
    parser.add_argument('--inbox', action='store_true', help='验证独立 Worker 和消息中心')
    parser.add_argument('--site-settings', action='store_true', help='验证指南中的网站设置组')
    parser.add_argument('--create-admin', action='store_true', help='通过 POSIX 伪终端创建首位管理员')
    parser.add_argument('--fortify', action='store_true', help='验证安装 Fortify 后的两步登录')
    parser.add_argument('--passkey', action='store_true', help='配合 --fortify 验证 Chromium 虚拟认证器注册和登录')
    parser.add_argument('--preview', type=int)
    parser.add_argument('--inertia-build', type=Path, help='使用已构建的 Inertia public/build 目录验证首页')
    args = parser.parse_args()
    # 各自使用真实的宿主限流策略。管理和登录两组挑战使用独立账号库、会话与缓存。
    if args.fortify and args.passkey:
        with tempfile.TemporaryDirectory(prefix='admin-factor-') as directory:
            run(Path(directory), args, manage=True)
    with tempfile.TemporaryDirectory(prefix='admin-host-') as directory:
        run(Path(directory), args)
