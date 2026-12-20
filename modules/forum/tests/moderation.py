"""两个实际应用共享同一数据库，逐次验证版主归属和跨版操作。"""


from concurrent.futures import ThreadPoolExecutor
from urllib.request import Request, urlopen
from urllib.error import HTTPError
from threading import Barrier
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


def replies(client, port, topic, payload=None, expected=200, query='', csrf=True):
    url=f'http://localhost:{port}/forum/topics/{topic}/replies'+query
    headers={'Accept':'application/json','Content-Type':'application/json'}
    if client and csrf:
        headers['X-CSRF-TOKEN']=client.token
    req=Request(url,json.dumps(payload).encode() if payload is not None else None,headers)
    try:
        response=(client.http.open if client else urlopen)(req,timeout=10)
    except HTTPError as error:
        response=error
    with response:
        data=response.read()
        assert response.status in (expected if isinstance(expected,list) else [expected]),(response.status,expected,data[:200])
        if response.status in [200,201]:
            assert 'no-store' in response.headers['Cache-Control']
            return response.status,json.loads(data)['data']


def concurrent(first,second,topic,workers):
    gate=Barrier(2)
    def send(client,port,payload):
        gate.wait(timeout=6)
        return replies(client,port,topic,payload,[200,201])
    with ThreadPoolExecutor(max_workers=2) as pool:
        tasks=[pool.submit(send,client,port,payload) for (client,payload),port in zip(workers,[first,second])]
        return [task.result() for task in tasks]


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
        grant('Reply access','forum.reply',['view_any','view','hide','show_reply'],[2,3])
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
        payload=dict(content='First reply',request_id='0123456789abcdef')
        payload2=dict(content='Peer reply',request_id='fedcba9876543210')
        replies(None,first,z,expected=404)
        replies(None,first,y,expected=404)
        assert replies(None,first,x)[1]==[]
        replies(writer,second,x,payload,403,csrf=False)
        import http.cookiejar
        import urllib.request
        from types import SimpleNamespace
        guest=SimpleNamespace(http=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar())))
        with guest.http.open(f'http://localhost:{first}/api/admin/v1/session',timeout=6) as response:
            guest.token=json.load(response)['data']['csrf_token']
        replies(guest,first,x,payload,401)
        assert sql('SELECT COUNT(*) FROM forum_replies')==['0']
        if driver=='sqlite':
            sql("CREATE TRIGGER block_stats BEFORE UPDATE OF reply_count ON forum_topics BEGIN SELECT RAISE(ABORT,'stats fault'); END")
            replies(writer,second,x,payload,500)
            sql('DROP TRIGGER block_stats')
            assert sql('SELECT COUNT(*) FROM forum_replies')==['0']
            assert sql(f'SELECT reply_count FROM forum_topics WHERE id={x} AND last_reply_at IS NULL')==['0']
            print('Reply and topic stats roll back together PASS')
        replies(writer,second,x,dict(payload,author_id=1),422)
        replies(writer,second,x,dict(payload,quoted_floor=8),422)
        results=concurrent(first,second,x,[(alice,payload),(writer,payload2)])
        assert sorted(r['floor'] for status,r in results if status==201)==[1,2]
        assert replies(alice,first,x,payload)==(200,results[0][1])
        replies(alice,first,x,dict(payload,content='Changed'),409)
        duplicate=dict(request_id='duplicate-post-02',content='Quote',quoted_floor=1)
        other_session=Client(second,'alice','/api')
        pair=concurrent(first,second,x,[(alice,duplicate),(other_session,duplicate)])
        assert sorted(status for status,_ in pair)==[200,201]
        assert all(row=={'floor':3} for _,row in pair)
        items=replies(None,first,x)[1]
        assert [r['floor'] for r in items]==[1,2,3]
        assert all(set(r)=={'floor','quoted_floor','content','created_at'} for r in items)
        assert items[2]['quoted_floor']==1 and replies(None,first,x,query='?after=2')[1]==items[2:]
        assert sql(f'SELECT reply_count FROM forum_topics WHERE id={x} AND last_reply_at IS NOT NULL')==['3']
        row=next(r for r in alice.call('forum-replies')['data'] if r['floor']==1)
        rid=row['id']
        act(bob,'forum-replies',rid,1,'hide',404)
        act(alice,'forum-replies',rid,1,'hide')
        assert [r['floor'] for r in replies(None,second,x)[1]]==[2,3]
        replies(writer,second,x,dict(duplicate,request_id='invalid-quote-0001'),422)
        act(alice,'forum-replies',rid,2,'show_reply')
        act(alice,desk,x,2,'lock')
        replies(writer,second,x,dict(payload,request_id='locked-topic-0001'),409)
        assert replies(alice,first,x,payload)==(200,results[0][1])
        assert len(replies(None,second,x)[1])==3
        act(alice,desk,x,2,'lock',409)
        act(admin,boards,target,2,'assign',user_id=2)
        act(alice,desk,x,3,'move',board_id=target)
        assert bob.call(f'{desk}/{x}')['data']['state']=='locked'
        act(admin,boards,target,3,'remove',user_id=2)
        act(alice,desk,x,4,'unlock',404)
        assert not alice.call(desk)['data']
        replies(None,first,x,expected=404)
        assert len(replies(writer,second,x)[1])==3
        act(alice,'forum-replies',rid,3,'hide',404)
        act(bob,'forum-replies',rid,3,'hide')
        assert len(replies(writer,second,x)[1])==2
        print('Concurrent floors, idempotent retry, quotes, hidden replies, lock and moved ACL PASS',driver)
        act(bob,desk,x,4,'unlock')
        bob.call(desk+'/bulk/lock','POST',dict(ids=[x,y],versions={str(x):5,str(y):2}))
        assert sql('SELECT state FROM forum_topics ORDER BY id')==['locked','locked','draft']
        assert sql('SELECT revision FROM forum_topics ORDER BY id')==['6','3','1']
        admin.call(f'{boards}/{target}','DELETE',version(target,4),409)
        print('Board hierarchy, separate grants, no self-grant, move, revoke, lock and atomic scope PASS',driver)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        run(Path(sys.argv[1]).resolve(), Path(directory), sys.argv[2])
