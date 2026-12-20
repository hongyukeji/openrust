"""在独占数据库、两个实际应用进程中验证作者提交和编辑退回。"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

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
        author.locator('.ant-drawer-footer').get_by_text('Submit for review', exact=True).click()
        with author.expect_response(lambda r:r.url.endswith('/actions/submit')) as response:
            author.locator('.ant-popconfirm:visible .ant-btn-primary').click()
        assert response.value.status == 200
        assert author.evaluate('document.documentElement.scrollWidth <= innerWidth')
        entry, = editor.call('blog-reviews?search=Mobile')['data']
        reviewer.goto(f"{desk}/blog-reviews?locale=en&record={entry['id']}")
        expect(reviewer.locator('.ant-drawer-body:visible').first).to_contain_text('Text for peer')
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
        editor.call(action, 'POST', dict(version(key,1), reason='  Rewrite intro  '))
        editor.call(reviews + '/bulk/reject', 'POST', bulk, 409)
        assert editor.call(f"{reviews}/{other['id']}")['data']['review_state'] == 'pending'
        result = editor.call(detail)['data']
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
        editor.call('dashboard/pages',expected=403)
        pages = {item['id']:item for item in admin.call('dashboard/pages')['data']}
        assert pages['B02']['connected'] and pages['B02']['target'] == 'blog-reviews'
        if '--browser' in sys.argv:
            review_browser(first, second, alice, editor)
        print('Review snapshots, self-review denial, role revocation, batch rollback and resubmission PASS', driver)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as directory:
        run(Path(sys.argv[1]).resolve(), Path(directory), sys.argv[2])
