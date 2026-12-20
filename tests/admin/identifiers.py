"""在隔离宿主上复验多标识建号、策略切换、重复冲突和跨实例登录。"""

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from playwright.sync_api import expect, sync_playwright

from articles import Client
from databases import database, replica


def prepare():
    config = Path('config/mod.rs')
    marker = '        ("app".to_owned(), app.config),'
    source = config.read_text()
    assert source.count(marker) == 1 and '"member_fields"' not in source
    config.write_text(source.replace(marker, marker + """
        ("admin".to_owned(), serde_json::json!({
            "login_fields":["email","username","phone"],"member_fields":["username","phone"]
        })),"""))


def run(binary, root, driver):
    params, sql, _ = database(driver, root)
    executable = root / binary.name
    shutil.copy2(binary, executable)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a'*32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1', DB_CONNECTION=driver,
               DB_URL='', DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file',
               CACHE_STORE='file', QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4', **params)

    def artisan(*args):
        subprocess.run([executable, 'artisan', *args], cwd=root, env=env, check=True, timeout=45)

    artisan('migrate', '--force')
    for field in ['username','phone']:
        sql(f'ALTER TABLE users ADD COLUMN {field} VARCHAR(64)')
        sql(f'CREATE UNIQUE INDEX users_{field}_index ON users ({field})')
    sql("INSERT INTO users(name,email,password,username,phone) VALUES"
        " ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2','root','13800000001')")
    artisan('admin:user', '1')
    with replica(executable,root,env) as first,replica(executable,root,env) as second:
        admin=Client(first,'admin','/api')
        peer=Client(second,'admin','/api')
        role=admin.call('roles','POST',dict(name='Desk editor',abilities=['admin.access']),201)['data']['id']
        directory='roles/members'
        security='settings/ui_security'
        password='New!Account7843'

        def policy(mode):
            current=admin.call(security)['data']
            admin.call(security,'PATCH',dict(original=current['values'],revision=current['revision'],values={'login_mode':mode}),204)

        assert peer.call(directory)['data']['initial_identifiers'] is None
        policy('username_phone')
        assert peer.call(directory)['data']['initial_identifiers']==['username','phone']
        email='new@example.test'
        data=dict(name='User',email=email,password=password,password_confirmation=password,role_id=role)
        assert 'username' in peer.call(directory,'POST',data,422)['errors']
        peer.call(directory,'POST',dict(data,username='root'),409)
        peer.call(directory,'POST',dict(data,phone='13800000001'),409)
        assert sql('SELECT COUNT(*) FROM users')==['1']
        with sync_playwright() as pw,pw.chromium.launch() as browser:
            base=f'http://localhost:{second}'
            page=browser.new_page(locale='en-US',viewport={'width':390,'height':890})
            page.goto(base+'/admin?locale=en')
            page.set_default_timeout(10000)
            page.locator('[autocomplete=username]').fill('root')
            page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            page.keyboard.press('Enter')
            expect(page.locator('.workspace')).to_be_visible()
            page.goto(base+'/admin/roles?tab=members&locale=en')
            page.locator('.member-buttons button.ant-btn-primary').click()
            form=page.locator('.ant-drawer form').filter(has=page.locator('#role_id'))
            expect(form.locator('.ant-alert')).to_contain_text('Enter at least one sign-in identifier')
            for key,value in data.items():
                if key!='role_id':
                    form.locator('#'+key).fill(value)
            form.locator('.ant-select').click()
            page.locator('.ant-select-item-option').filter(has_text='Desk editor').click()
            submit=form.locator('button[type=submit]')
            submit.click()
            expect(form.locator('.ant-form-item-explain-error').first).to_contain_text('sign-in identifier')
            assert sql('SELECT COUNT(*) FROM users')==['1']
            # 另一进程收紧条件，旧表单的用户名不能绕过服务端的新规则。
            policy('phone')
            assert peer.call(directory)['data']['initial_identifiers']==['phone']
            form.locator('#username').fill('author_2')
            def posted(response):
                return response.url.endswith('/roles/members') and response.request.method=='POST'
            with page.expect_response(posted) as stale:
                submit.click()
            assert stale.value.status==422 and 'phone' in stale.value.json()['errors']
            assert sql('SELECT COUNT(*) FROM users')==['1']
            form.locator('#phone').fill('+8613800000002')
            with page.expect_response(posted) as created:
                submit.click()
            assert created.value.status==201
            uid=created.value.json()['data']['id']
            expect(form).not_to_be_visible()
            assert not page.evaluate('document.documentElement.scrollWidth>innerWidth')

            def login(identifier,status):
                origin=f'http://localhost:{first}/api/admin/v1/'
                http=pw.request.new_context(extra_http_headers={'Accept':'application/json'})
                try:
                    csrf=http.get(origin+'session').json()['data']['csrf_token']
                    response=http.post(origin+'login',headers={'X-CSRF-TOKEN':csrf},data={'login':identifier,'password':password})
                    assert response.status==status,response.status
                    if status==200:
                        assert http.get(origin+'me').json()['data']['id']==uid
                    else:
                        assert http.get(origin+'me').status==401
                finally:
                    http.dispose()
            login(email,401)
            login('author_2',401)
            login('+8613800000002',200)
            policy('configured')
            for identifier in [email,'author_2','+8613800000002']:
                login(identifier,200)
            policy('username_phone')
            peer.call(directory,'POST',dict(data,email='phone@example.test',phone='13800000003'),201)
            peer.call(directory,'POST',dict(data,email='name@example.test',username='member_4'),201)
            assert sql('SELECT COUNT(*) FROM users')==['4']
            print('Multiple login identifiers, stale policy, mobile creation and two replicas PASS',driver)


if __name__=='__main__':
    if sys.argv[1:]==['--prepare']:
        prepare()
    else:
        with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
            run(Path(sys.argv[1]).resolve(),Path(directory),sys.argv[2])
