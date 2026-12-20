"""两个实际应用共享同一数据库，逐次验证版主归属和跨版操作。"""


import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'tests/admin'))
from articles import Client
from databases import database, exported_grid, replica


def version(key, value):
    return {'versions': {str(key): value}}


def moderation_browser(port,key):
    from playwright.sync_api import expect, sync_playwright
    with sync_playwright() as pw, pw.chromium.launch() as browser:
        page=browser.new_page(locale='en-US',viewport={'width':390,'height':860})
        page.set_default_timeout(10000)
        base=f'http://localhost:{port}/admin'
        page.goto(base+'?locale=en')
        page.locator('[autocomplete=username]').fill('alice@example.test')
        page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
        page.keyboard.press('Enter')
        expect(page.locator('.workspace')).to_be_visible()
        page.goto(f'{base}/forum-moderation?locale=en&record={key}')
        footer=page.locator('.ant-drawer-footer')
        expect(footer.get_by_text('Lock',exact=True)).to_be_visible()
        expect(footer.get_by_text('Unlock',exact=True)).to_have_count(0)
        expect(page.locator('.ant-drawer-body:visible').first).to_contain_text('Theme')
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
        print('Narrow moderation view, lock state and authorized actions PASS',flush=True)


def run(binary, root, driver):
    params, sql, tables = database(driver, root)
    assert not sql(tables)
    executable = root / binary.name
    shutil.copy2(binary, executable)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a'*32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1', DB_CONNECTION=driver,
               DB_URL='', DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file',
               CACHE_STORE='file', QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4', **params)

    def artisan(*command):
        return subprocess.check_output([executable, 'artisan', *command], cwd=root, env=env, timeout=60)

    artisan('migrate', '--force')

    artisan('module:migrate','Forum','--force')
    spec=json.loads(artisan('admin:openapi'))['paths']
    topics,boards,desk='forum-topics','forum-boards','forum-moderation'
    assert 'post' in spec['/forum-topics/{record}/actions/post']
    assert 'delete' not in spec['/forum-moderation/{record}']
    assert 'post' in spec['/forum-moderation/bulk/lock']
    sql("INSERT INTO users(name,email,password) VALUES "
        "('Admin','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    for name in ['alice', 'bob', 'editor']:
        sql(f"INSERT INTO users(name,email,password) SELECT '{name}','{name}@example.test',password FROM users WHERE id=1")
    artisan('admin:user','1')
    with replica(executable, root, env) as first, replica(executable, root, env) as second:
        admin = Client(first, 'admin', '/api')

        def grant(name, prefix, actions, ids):
            abilities = ['admin.access'] + [prefix + '.' + action for action in actions]
            role = admin.call('roles', 'POST', dict(name=name, abilities=abilities), 201)['data']['id']
            for uid in ids:
                admin.call(f'roles/{role}/users/{uid}', 'PUT', {}, 204)
            return role


        grant('Authors','forum.topic',['create','view','view_any','delete','update','post'],[4])
        grant('Moderators','forum.moderation',['view_any','view','lock','unlock','move','export'],[2,3])
        alice=Client(first,'alice','/api')
        bob=Client(second,'bob','/api')
        writer=Client(second,'editor','/api')
        def create(path,**data):
            actor=admin if path==boards else writer
            return actor.call(path,'POST',data,201)['data']['id']

        def act(client,path,key,n,action,status=200,**params):
            return client.call(f'{path}/{key}/actions/{action}','POST',dict(version(key,n),**params),status)

        source=create(boards,name='Design',visibility='public')
        target=create(boards,name='UX',parent_id=source,visibility='members')
        closed=create(boards,name='Archive',visibility='closed')
        act(admin,boards,source,1,'assign',403,user_id=1)
        act(admin,boards,source,1,'assign',404,user_id=9999)
        act(admin,boards,source,1,'assign',user_id=2)
        act(admin,boards,source,2,'assign',409,user_id=2)
        act(admin,boards,target,1,'assign',user_id=3)
        assert '#2' in json.dumps(admin.call(f'{boards}/{source}?blocks=1')['blocks'])
        alice.call(boards,expected=403)
        act(alice,boards,target,2,'assign',403,user_id=2)

        def draft(title):
            return create(topics,title=title,kind='discussion',content='Discussion')
        x,y,z=map(draft,['Theme','Detail','Draft'])
        act(writer,topics,x,1,'post',404,board_id=closed)
        act(writer,topics,x,1,'post',board_id=source)
        act(writer,topics,y,1,'post',board_id=target)
        act(writer,topics,x,1,'post',409,board_id=source)
        writer.call(f'{topics}/{x}','PATCH',dict(version(x,2),title='Bypass'),409)
        writer.call(f'{topics}/{x}','DELETE',version(x,2),409)
        for who,visible,hidden in [(alice,x,y),(bob,y,x)]:
            assert [row['id'] for row in who.call(desk)['data']]==[visible]
            who.call(f'{desk}/{hidden}',expected=404)
            who.call(f'{desk}/{z}',expected=404)
            act(who,desk,hidden,2,'lock',404)
            who.call(desk+'/bulk/lock','POST',dict(ids=[x,y],versions={str(x):2,str(y):2}),404)
        assert sql('SELECT state FROM forum_topics ORDER BY id')==['open','open','draft']
        exported=exported_grid(alice,desk)
        assert 'Theme' in exported and 'Detail' not in exported
        assert not alice.call(f'{desk}?filter[board_id]={target}')['data']
        if '--browser' in sys.argv:
            moderation_browser(first,x)
        act(alice,desk,x,2,'move',404,board_id=target)
        act(alice,desk,x,2,'lock')
        act(alice,desk,x,2,'lock',409)
        act(admin,boards,target,2,'assign',user_id=2)
        act(alice,desk,x,3,'move',board_id=target)
        assert bob.call(f'{desk}/{x}')['data']['state']=='locked'
        act(admin,boards,target,3,'remove',user_id=2)
        act(alice,desk,x,4,'unlock',404)
        assert not alice.call(desk)['data']
        act(bob,desk,x,4,'unlock')
        bob.call(desk+'/bulk/lock','POST',dict(ids=[x,y],versions={str(x):5,str(y):2}))
        assert sql('SELECT state FROM forum_topics ORDER BY id')==['locked','locked','draft']
        assert sql('SELECT revision FROM forum_topics ORDER BY id')==['6','3','1']
        admin.call(f'{boards}/{target}','DELETE',version(target,4),409)
        print('Board hierarchy, separate grants, no self-grant, move, revoke, lock and atomic scope PASS',driver)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        run(Path(sys.argv[1]).resolve(), Path(directory), sys.argv[2])
