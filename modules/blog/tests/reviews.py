"""在独占数据库、两个实际应用进程中验证作者提交和编辑退回。"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from urllib.error import HTTPError
from urllib.request import Request, urlopen

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'tests/admin'))
from articles import Client
from databases import database, replica


def version(key, value):
    return {'versions': {str(key): value}}


def review_browser(first, second, alice, editor):
    from playwright.sync_api import expect, sync_playwright

    with sync_playwright() as pw, pw.chromium.launch() as browser:
        def login(port, name, width):
            page = browser.new_page(locale='en-US', viewport={'width':width, 'height':860})
            page.set_default_timeout(9000)
            base = f'http://localhost:{port}/admin'
            page.goto(base + '?locale=en')
            page.locator('[autocomplete=username]').fill(name + '@example.test')
            page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            page.keyboard.press('Enter')
            expect(page.locator('.workspace')).to_be_visible()
            return page, base

        author, site = login(first, 'alice', 390)
        reviewer, desk = login(second, 'editor', 1440)
        draft = alice.call('blog-articles', 'POST', dict(title='Mobile review',content='Text for peer'), 201)['data']['id']
        path = f'{site}/blog-articles?locale=en&record={draft}'
        author.goto(path)
        submit_action = author.locator('.ant-drawer-footer').get_by_text('Submit for review', exact=True)
        expect(submit_action).to_be_visible()
        assert author.evaluate('document.documentElement.scrollWidth <= innerWidth')
        submit_action.click()
        with author.expect_response(lambda r:r.url.endswith('/actions/submit')) as response:
            author.locator('.ant-popconfirm:visible .ant-btn-primary').click()
        assert response.value.status == 200
        # 此处作者也有审核列表权限。等动作跳转并装入新列表后再检查移动端布局。
        author.wait_for_url('**/admin/blog-reviews*')
        expect(author.locator('.workspace')).to_be_visible()
        assert author.evaluate('document.documentElement.scrollWidth <= innerWidth')
        entry, = editor.call('blog-reviews?search=Mobile')['data']
        reviewer.goto(f"{desk}/blog-reviews?locale=en&record={entry['id']}")
        expect(reviewer.locator('.ant-drawer-body:visible').first).to_contain_text('Text for peer')
        # 编辑器中以 UTC 传递精确时间，改期沿用上次成功提交后的审核版本。
        for instant in ['2092-07-01T12:03:00', '2092-07-02T13:45:30']:
            reviewer.locator('.ant-drawer-footer').get_by_text('Schedule or reschedule',exact=True).click()
            form=reviewer.locator('.ant-drawer form').filter(has=reviewer.locator('#publish_at'))
            form.locator('#publish_at').fill(instant.removesuffix(':00'))
            with reviewer.expect_response(lambda r:r.url.endswith('/actions/schedule')) as scheduled:
                form.locator('button[type=submit]').click()
            assert scheduled.value.status==200
            assert scheduled.value.request.post_data_json['publish_at']==instant+'Z'
            reviewer.goto(f"{desk}/blog-reviews?locale=en&record={entry['id']}")
            expect(reviewer.locator('.ant-drawer-footer').get_by_text('Cancel schedule',exact=True)).to_be_visible()
        reviewer.locator('.ant-drawer-footer').get_by_text('Cancel schedule',exact=True).click()
        with reviewer.expect_response(lambda r:r.url.endswith('/actions/cancel')) as cancelled:
            reviewer.locator('.ant-popconfirm:visible .ant-btn-primary').click()
        assert cancelled.value.status==200
        reviewer.goto(f"{desk}/blog-reviews?locale=en&record={entry['id']}")
        print('Browser published UTC payload, reschedule and cancel PASS',flush=True)
        reviewer.locator('.ant-drawer-footer').get_by_text('Return for changes',exact=True).click()
        form = reviewer.locator('.ant-drawer form').filter(has=reviewer.locator('#reason'))
        submit = form.locator('button[type=submit]')
        submit.click()
        expect(form.locator('.ant-form-item-explain-error')).to_be_visible()
        form.locator('#reason').fill('Review from desktop')
        with reviewer.expect_response(lambda r:r.url.endswith('/actions/reject')) as rejected:
            submit.click()
        assert rejected.value.status == 200
        author.goto(path)
        expect(author.get_by_text('Review from desktop',exact=True).first).to_be_visible()
        print('Mobile submission, desktop review and author feedback PASS', flush=True)


def guest(port, path, status=200, method="GET"):
    api = path.startswith('/api/')
    req = Request(f'http://localhost:{port}{path}',method=method,headers={'Accept':'application/json' if api else 'text/html'})
    try:
        response = urlopen(req, timeout=5)
    except HTTPError as error:
        response = error
    with response:
        data = response.read()
        assert response.status == status, (path,response.status,status,data[:200])
        if status==200:
            assert 'no-store' in response.headers.get('Cache-Control','')
            return json.loads(data) if api else data.decode()


def notices(client):
    records=client.call('notifications?type=blog.review')['data']
    assert all(item['type']=='blog.review' and item['resource']=='blog-articles' for item in records)
    return records


def publications(first, second, admin, alice, editor, sql, artisan):
    reviews, drafts = 'blog-reviews', 'blog-articles'
    api = '/api/v1/articles'
    guest(first,api,405,'POST')
    guest(second,api+'/1',405,'DELETE')
    guest(first,'/api/blog/articles',404)
    assert guest(first,api)['data'] == []
    guest(first,api + '?page=0',422)
    guest(second,'/blog/700',404)
    taxonomy = admin.call('roles','POST',dict(name='Taxonomy editor',abilities=['admin.access']+[
        'blog.'+resource+'.'+action for resource in ('category','tag') for action in ('view_any','view','create','update')
    ]),201)['data']['id']
    admin.call(f'roles/{taxonomy}/users/2','PUT',{},204)
    category=alice.call('blog-categories','POST',dict(name='Columns'),201)['data']['id']
    tag=alice.call('blog-tags','POST',dict(name='Art & design'),201)['data']['id']
    item = dict(title='A & B',content='<i>For readers</i>',summary='Public introduction')
    key = alice.call(drafts,'POST',dict(item,category_id=category,tag_ids=[tag]),201)['data']['id']
    path = f'{drafts}/{key}'
    href = f'/blog/{key}'
    read = f'{api}/{key}'
    submit = path + '/actions/submit'

    def pending():
        row, = [r for r in editor.call(reviews)['data'] if r['article_id']==key and r['review_state']=='pending']
        return row['id']

    def act(client,rid,action,v,expected=200):
        client.call(f'{reviews}/{rid}/actions/{action}','POST',version(rid,v),expected)

    alice.call(submit,'POST',version(key,1))
    initial = pending()
    alice.call(f'blog-tags/{tag}','PATCH',dict(version(tag,1),name='Future tag'))
    alice.call(f'blog-categories/{category}','PATCH',dict(version(category,1),name='Future category'))
    blocks = json.dumps(editor.call(f'{reviews}/{initial}?blocks=1')['blocks'])
    assert 'Columns' in blocks and 'Art & design' in blocks and 'Future' not in blocks, blocks
    act(editor,initial,'publish',1,403)
    grant = admin.call('roles','POST',dict(name='Publishers',abilities=['admin.access','blog.review.view_any','blog.review.view','blog.review.publish','blog.review.withdraw']),201)['data']['id']
    for uid in [2,4]:
        admin.call(f'roles/{grant}/users/{uid}','PUT',{},204)
    act(alice,initial,'publish',1,404)
    guest(first,read,404)
    guest(second,href,404)
    act(editor,initial,'publish',1)
    act(editor,initial,'publish',1,409)
    assert len(notices(alice))==3
    for port in [first,second]:
        result = guest(port,read)['data']
        assert set(result)=={'id','title','content','summary','published_at','category','tags'}
        assert all(result[k]==v for k,v in item.items())
        assert result['category']=='Columns' and result['tags']==['Art & design']
        line, = guest(port,api)['data']
        assert line=={k:v for k,v in result.items() if k!='content'}
        assert guest(port,api+'?page=2')['data']==[]
        html = guest(port,href)
        assert 'A &amp; B' in html and '&lt;i&gt;For readers&lt;/i&gt;' in html and '<i>For readers' not in html
        assert href in guest(port,'/blog')
        for html in (html,guest(port,'/blog')):
            assert 'Columns' in html and 'Art &amp; design' in html and 'Future' not in html
    alice.call(path,'DELETE',version(key,2),409)
    alice.call(path,'PATCH',dict(version(key,2),title='Revised',content='New unpublished text'))
    assert 'Revised' not in guest(first,href)
    alice.call(submit,'POST',version(key,3))
    latest = pending()
    assert guest(second,read)['data']['title']==item['title']
    admin.call(f'roles/{grant}/users/4','DELETE',expected=204)
    act(editor,latest,'publish',1,403)
    admin.call(f'roles/{grant}/users/4','PUT',{},204)
    def plan(v, at, status=200):
        editor.call(f'{reviews}/{latest}/actions/schedule','POST',dict(version(latest,v),publish_at=at),status)

    def tick():
        return artisan('schedule:run')

    assert b'blog.publish' in artisan('schedule:list')
    at = '2090-08-17T16:30:00Z'
    plan(1,at,403)
    permissions=['admin.access','blog.review.view_any','blog.review.schedule','blog.review.cancel']
    scheduler = admin.call('roles','POST',dict(name='Scheduler',abilities=permissions),201)['data']['id']
    admin.call(f'roles/{scheduler}/users/4','PUT',{},204)
    plan(1,'2000-01-01T00:00:00Z',422)
    plan(1,'2090-02-30T01:00:00Z',422)
    plan(1,at)
    plan(1,at,409)
    alice.call(path,'PATCH',dict(version(key,4),title='Too soon'),409)
    act(editor,latest,'publish',2,409)
    plan(2,'2091-09-18T17:00:00Z')
    tick()
    assert guest(first,read)['data']['title']==item['title']
    row=editor.call(f'{reviews}/{latest}')['data']
    assert row['review_state']=='scheduled' and row['publish_at'].startswith('2091-09-18')
    assert 'publication_context' not in row
    act(editor,latest,'cancel',3)
    act(editor,latest,'cancel',3,409)
    assert pending()==latest and len(notices(alice))==3
    admin.call(f'roles/{grant}/users/4','DELETE',expected=204)
    plan(4,at,403)
    admin.call(f'roles/{grant}/users/4','PUT',{},204)
    plan(4,at)
    admin.call(f'roles/{grant}/users/4','DELETE',expected=204)
    sql(f"UPDATE blog_article_revisions SET publish_at='2001-01-01T00:00:00Z' WHERE id={latest}")
    try:
        output = tick()
    except subprocess.CalledProcessError as error:
        assert error.returncode==1,error
    else:
        assert b'FAIL' in output or '失败' in output.decode(),output
    assert guest(second,read)['data']['title']==item['title']
    assert sql(f"SELECT review_version FROM blog_article_revisions WHERE id={latest}")==['5']
    admin.call(f'roles/{grant}/users/4','PUT',{},204)
    from concurrent.futures import ThreadPoolExecutor
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = [pool.submit(tick) for _ in range(2)]
        for result in results:
            result.result()
    tick()
    assert sql(f"SELECT review_version FROM blog_article_revisions WHERE id={latest} AND publication_context IS NULL")==['6']
    assert len(notices(alice))==4
    print('Blog UTC schedule, reschedule, cancel, revoked publisher and concurrent scheduler PASS',flush=True)
    assert sql(f"SELECT review_state FROM blog_article_revisions WHERE article_id={key} AND review_state IS NOT NULL ORDER BY revision")==['archived','published']
    result = guest(first,read)['data']
    assert result['title']=='Revised' and result['tags']==['Future tag'] and result['category']=='Future category'
    assert guest(second,api)['meta']['total']==1
    act(editor,initial,'withdraw',2,409)
    act(editor,latest,'withdraw',6)
    act(editor,latest,'withdraw',6,409)
    assert len(notices(alice))==5 and not notices(editor)
    guest(first,read,404)
    guest(second,href,404)
    assert guest(first,api)['data']==[] and 'Revised' not in guest(second,'/blog')
    assert alice.call(path)['data']['revision']==4
    print('Publication, replacement, private drafts, visitor HTML/JSON and withdrawal PASS',flush=True)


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
    schedule = '2026_12_20_010011_schedule_blog_reviews'
    steps, = sql(f"SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{schedule}')")
    assert int(steps)>0
    artisan('migrate:rollback','--force',f'--step={steps}',f'--path=modules/blog/database/migrations/{schedule}.rs')
    assert not sql(f"SELECT migration FROM migrations WHERE migration='{schedule}'")
    migration = '2026_12_20_010009_add_blog_article_review'
    steps, = sql(f"SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')")
    assert int(steps) > 0
    artisan('migrate:rollback', '--force', f'--step={steps}', f'--path=modules/blog/database/migrations/{migration}.rs')
    assert not sql(f"SELECT migration FROM migrations WHERE migration='{migration}'")
    sql("INSERT INTO blog_article_revisions(article_id,editor_id,saved_at,revision,title,content) VALUES (700,12,'1000',1,'Archived draft','Unpublished')")
    artisan('module:migrate','Blog','--force')
    artisan('migrate','--force')
    assert sql("SELECT title FROM blog_article_revisions WHERE article_id=700 AND review_version=1 AND review_state IS NULL")==['Archived draft']
    assert sql(f"SELECT migration FROM migrations WHERE migration='{migration}'")==[migration]
    print('Review upgrade, rollback and rerun PASS',driver,flush=True)
    spec = json.loads(artisan('admin:openapi'))['paths']
    detail_spec = spec['/blog-reviews/{record}']
    assert set(detail_spec) == {'get','parameters'},list(detail_spec)
    parameter, = detail_spec['parameters']
    assert parameter['in']=='path' and parameter['name']=='record' and parameter['required']
    assert 'post' in spec['/blog-reviews/bulk/reject']
    assert 'post' in spec['/blog-articles/{record}/actions/submit']
    sql("INSERT INTO users(name,email,password) VALUES "
        "('Admin','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    for name in ['alice', 'bob', 'editor']:
        sql(f"INSERT INTO users(name,email,password) SELECT '{name}','{name}@example.test',password FROM users WHERE id=1")
    artisan('admin:user','1')
    env.pop('BLOG_PUBLIC_API',None)
    with replica(executable, root, env) as off:
        guest(off,'/api/v1/articles',404)
        guest(off,'/api/v1/articles/1',404)
        guest(off,'/blog')
        assert 'blog-reviews' in artisan('admin:openapi').decode()
    invalid=subprocess.run([executable,'artisan','route:list'],env=dict(env,BLOG_PUBLIC_API='wrong'),
                           cwd=root,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=30)
    assert invalid.returncode!=0 and b'BLOG_PUBLIC_API' in invalid.stdout,invalid.stdout[:200]
    env['BLOG_PUBLIC_API']='true'
    with replica(executable,root,env,cache_config=True) as cached:
        guest(cached,'/api/v1/articles')
    artisan('config:clear')
    print('Explicit Blog public API, invalid value and cached configuration PASS',flush=True)
    with replica(executable, root, env) as first, replica(executable, root, env) as second:
        admin = Client(first, 'admin', '/api')

        def grant(name, prefix, actions, ids):
            abilities = ['admin.access'] + [prefix + '.' + action for action in actions]
            role = admin.call('roles', 'POST', dict(name=name, abilities=abilities), 201)['data']['id']
            for uid in ids:
                admin.call(f'roles/{role}/users/{uid}', 'PUT', {}, 204)
            return role

        grant('Authors', 'blog.article', ['create','update','delete','view','view_any','restore','submit'], [2,3])
        editors = grant('Editors', 'blog.review', ['view','view_any','reject'], [4])
        alice = Client(first, 'alice', '/api')
        bob = Client(second, 'bob', '/api')
        editor = Client(second, 'editor', '/api')
        drafts, reviews = 'blog-articles', 'blog-reviews'
        assert 'blog.review.delete' not in admin.call('me')['data']['abilities']
        assert 'delete' not in admin.call('schemas/' + reviews)['data']['actions']
        draft = dict(title='First draft', content='Private body')
        aid = alice.call(drafts, 'POST', draft, 201)['data']['id']
        bid = bob.call(drafts, 'POST', dict(draft,title='Second draft'), 201)['data']['id']
        path = f'{drafts}/{aid}'
        submit = path + '/actions/submit'
        bob.call(path, expected=404)
        editor.call(path, expected=403)
        alice.call(reviews, expected=403)
        assert not editor.call(reviews)['data']
        alice.call(submit, 'POST', version(aid,1), 403)
        alice.call(path + '/actions/restore', 'POST', dict(version(aid,1),source_revision=1), 403)
        assert alice.call(path)['data']['revision']==1 and not editor.call(reviews)['data']
        access = admin.call('roles','POST',dict(name='Article fields',abilities=['admin.access','blog.tag.view_any','blog.category.view_any','admin.media.view','admin.media.upload']),201)['data']['id']
        admin.call(f'roles/{access}/users/2','PUT',{},204)
        admin.call(f'roles/{access}/users/3','PUT',{},204)
        alice.call(submit, 'POST', version(aid,1))
        alice.call(submit, 'POST', version(aid,1), 409)
        alice.call(submit, 'POST', version(aid,2), 409)
        alice.call(path, 'PATCH', dict(version(aid,2),title='Bypass'), 409)
        restore = path + '/actions/restore'
        alice.call(restore, 'POST', dict(version(aid,2),source_revision=1), 409)
        alice.call(path, 'DELETE', version(aid,2), 409)
        assert alice.call(path)['data']['revision'] == 2
        only, = editor.call(reviews)['data']
        key = only['id']
        detail = f'{reviews}/{key}'
        action = detail + '/actions/reject'
        assert only['article_id'] == aid and only['revision'] == 2 and only['review_version'] == 1
        assert 'content' not in only and editor.call(detail)['data']['content'] == draft['content']
        admin.call(detail, 'DELETE', version(key,1), 405)
        editor.call(action, 'POST', version(key,1), 422)
        editor.call(action, 'POST', dict(version(key,1),reason='   '), 422)
        editor.call(action, 'POST', dict(version(key,1),reason='x'*501), 422)
        admin.call(f'roles/{editors}/users/2', 'PUT', {}, 204)
        alice.call(detail, expected=404)
        alice.call(action, 'POST', dict(version(key,1),reason='Self review'), 404)
        bob.call(f'{drafts}/{bid}/actions/submit', 'POST', version(bid,1))
        other, = alice.call(reviews)['data']
        assert other['article_id'] == bid
        pair = [key, other['id']]
        bulk = dict(ids=pair, versions={str(i):1 for i in pair}, reason='Batch')
        alice.call(reviews + '/bulk/reject', 'POST', bulk, 404)
        assert [r['review_state'] for r in editor.call(reviews)['data']] == ['pending','pending']
        admin.call(f'roles/{editors}/users/4', 'DELETE', expected=204)
        editor.call(action, 'POST', dict(version(key,1),reason='Stale'), 403)
        admin.call(f'roles/{editors}/users/4', 'PUT', {}, 204)
        assert not notices(alice) and not notices(bob)
        if driver=='sqlite':
            sql("CREATE TRIGGER block_notice BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT,'notification fault'); END")
            editor.call(action, 'POST', dict(version(key,1),reason='Rollback'),500)
            sql("DROP TRIGGER block_notice")
            assert editor.call(detail)['data']['review_version']==1
            assert not notices(alice)
        editor.call(action, 'POST', dict(version(key,1), reason='  Rewrite intro  '))
        editor.call(reviews + '/bulk/reject', 'POST', bulk, 409)
        assert editor.call(f"{reviews}/{other['id']}")['data']['review_state'] == 'pending'
        result = editor.call(detail)['data']
        assert len(notices(alice))==1 and not notices(bob)
        assert 'Rewrite intro' not in json.dumps(notices(alice))
        assert result['reviewer_id'] == 4 and result['review_version'] == 2 and result['review_reason'] == 'Rewrite intro'
        assert 'Rewrite intro' in json.dumps(alice.call(path + '?blocks=1')['blocks'])
        alice.call(submit, 'POST', version(aid,2), 409)
        alice.call(path, 'PATCH', dict(version(aid,2),content='Rewritten'))
        assert editor.call(detail)['data']['content'] == draft['content']
        assert editor.call(reviews)['meta']['total'] == 2
        alice.call(submit, 'POST', version(aid,3))
        submitted = editor.call(reviews)['data']
        pending = [r for r in submitted if r['review_state'] == 'pending']
        assert len(pending) == 2 and len(submitted) == 3
        ids = [r['id'] for r in pending]
        editor.call(reviews + '/bulk/reject','POST',dict(ids=ids,versions={str(i):1 for i in ids},reason='Batch'))
        assert all(r['review_state'] == 'rejected' for r in editor.call(reviews)['data'])
        assert sql(f'SELECT revision FROM blog_article_revisions WHERE article_id={aid} ORDER BY revision') == ['1','2','3','4']
        assert sql(f'SELECT review_reason FROM blog_article_revisions WHERE article_id={aid} AND revision=4') == ['Batch']
        assert len(notices(alice))==2 and len(notices(bob))==1
        editor.call('dashboard/pages',expected=403)
        pages = {item['id']:item for item in admin.call('dashboard/pages')['data']}
        assert pages['B02']['connected'] and pages['B02']['target'] == 'blog-reviews'
        publications(first,second,admin,alice,editor,sql,artisan)
        if '--typescript' in sys.argv:
            from typescript import verify

            client = Path(os.environ['ADMIN_CLIENT_DIR']).resolve()
            assert client.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']).resolve().parents[1])
            before = [len(notices(author)) for author in (alice, bob)]
            for author, title in [(alice, 'Contract A'), (bob, 'Contract B')]:
                record = author.call(drafts, 'POST', dict(title=title, content='Draft'), 201)['data']['id']
                author.call(f'{drafts}/{record}/actions/submit', 'POST', version(record, 1))
            verify(client, second, artisan('admin:openapi'), Path(__file__).resolve().with_name('review_client.mts'))
            records = admin.call('blog-reviews?search=Contract')['data']
            assert len(records) == 2
            for row in records:
                detail = admin.call(f"{reviews}/{row['id']}")['data']
                assert detail['review_version'] == 2 and detail['review_reason'] == 'Revise'
                assert detail['review_state'] == 'rejected' and detail['reviewer_id'] == 1
            assert [len(notices(author)) for author in (alice, bob)] == [count + 1 for count in before]
            print('Peer verified exactly one new notification per author PASS', driver)
        if '--browser' in sys.argv:
            review_browser(first, second, alice, editor)
        print('Review snapshots, self-review denial, role revocation, batch rollback and resubmission PASS', driver)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        run(Path(sys.argv[1]).resolve(), Path(directory), sys.argv[2])
