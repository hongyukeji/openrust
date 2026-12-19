"""仅在隔离源码用 --prepare 增加测试列。构建后传入制品和数据库驱动验证完整联动。"""
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright, expect

from admin_modes import install, check
from admin_databases import replica, Client


def prepare():
    root = Path.cwd().resolve()
    if (root / '.git').exists() or not any(
        parent.name == 'tmp' and parent.parent.name == 'target'
        and (parent.parent.parent / 'tests/build_guard.py').is_file()
        for parent in root.parents
    ):
        raise SystemExit('仅支持 target/tmp 下的隔离应用副本')

    def sub(file, before, after):
        path = Path(file).resolve()
        text = path.read_text()
        if not path.is_relative_to(root) or text.count(before) != 1 or after in text:
            raise ValueError(f'无法在隔离夹具中唯一定位 {file}')
        path.write_text(text.replace(before, after))

    p='modules/blog/src/admin/resources/articles.rs'
    sub(p,'&["title", "summary"]).columns(2)','&["title", "priority", "pieces", "summary"]).columns(2)')
    sub(p,'Field::new("summary", "摘要").writable("nullable|string|max:500"),','''Field::new("priority", "加急").checkbox().writable("sometimes|boolean:strict"),
        Field::new("pieces", "件数").kind(FieldType::Integer).writable("sometimes|integer:strict"),
        Field::new("summary", "摘要").only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string|max:500"),''')
    sub(p,'Field::new("url",','''Field::new("verified","已核对").checkbox().writable("required|boolean:strict"),
            Field::new("proof","依据").only_when_required().writable("nullable|required_if:verified,true|string|max:60"),
            Field::new("url",''')
    p=next(Path('modules/blog/database/migrations').glob('*_create_blog_articles.rs'))
    sub(p,'table.string("title", 160);','''table.string("title", 160);
                    table.boolean("priority").default(false);
                    table.big_integer("pieces").default(1_i64);''')
    p=next(Path('modules/blog/database/migrations').glob('*_create_blog_references.rs'))
    sub(p,'table.id();','''table.id();
                    table.boolean("verified").default(false);
                    table.string("proof",60).nullable();''')


if sys.argv[1:] == ['--prepare']:
    prepare()
    sys.exit(0)

binary=Path(sys.argv[1])
with tempfile.TemporaryDirectory() as tmp:
    host=install(Path(tmp)/'site',sys.argv[2])
    check(binary,host,['admin','blog','forum'],{})
    root,env,sql,_=host
    with replica(binary,root,env) as port, sync_playwright() as pw:
        api=Client(port,'admin','/api')
        resource='blog-articles'
        ref=dict(kind='book',title='Intro',verified=True)
        data=dict(title='Typed',content='sample',priority=True,pieces=1)
        api.call(resource,'POST',data,422)
        api.call(resource,'POST',dict(data,priority=0),422)
        api.call(resource,'POST',dict(data,priority=False,pieces=20),422)
        api.call(resource,'POST',dict(data,summary='Expedite',references=[ref]),422)
        result=api.call(resource,'POST',dict(data,summary='Expedite',references=[dict(ref,proof='test')]),201)
        key=result['data']['id']
        path=f'{resource}/{key}'
        def item(): return api.call(path)['data']
        def update(status,**change):
            api.call(path,'PATCH',dict(versions={str(key):item()['revision']},**change),status)
        assert item()['priority'] is True and item()['references'][0]['verified'] is True
        update(422,priority=False)
        update(422,summary=None)
        update(200,pieces=10)
        update(200,priority=False)
        update(422,pieces=1)
        update(200,pieces=1,summary=None)
        assert item()['priority'] is False and item()['summary'] is None
        print('Parent and child typed validation and locked state PASS',flush=True)
        browser=pw.chromium.launch()
        page=browser.new_page(locale='en-US',viewport=dict(width=390,height=844))
        try:
            base=f'http://localhost:{port}/admin'
            page.goto(base+'?locale=en')
            page.locator('[autocomplete=username]').fill('admin@example.test')
            page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            page.keyboard.press('Enter')
            expect(page.locator('.last-login a').first).to_be_visible()
            page.goto(base+'/blog-articles?locale=en&edit=new')
            page.locator('#title').fill('Typed browser')
            page.locator('textarea:visible').first.fill('Content')
            note=page.locator('#summary')
            expect(note).not_to_be_visible()
            page.locator('#priority').check()
            note.fill('memo')
            page.locator('#priority').uncheck()
            expect(note).not_to_be_visible()
            page.locator('#pieces').fill('20')
            expect(note).to_have_value('memo')
            page.get_by_role('button',name='Add row').click()
            page.locator('#references_0_title').fill('Book')
            page.locator('#references_0_url').fill('https://example.org')
            page.locator('#references_0_verified').check()
            page.locator('#references_0_proof').fill('Review')
            with page.expect_response('**/blog-articles') as response:
                page.locator('.editor-actions button[type=submit]').click()
            assert response.value.status==201, response.value.status
            draft,=api.call('blog-articles?search=browser')['data']
            key=draft['id']
            path=f'{resource}/{key}'
            assert item()['references'][0]['proof']=='Review' and item()['summary']=='memo'
            page.wait_for_url(lambda url: 'edit=' not in url)
            page.goto(base+f'/blog-articles?locale=en&edit={key}')
            expect(page.locator('#references_0_verified')).to_be_checked()
            page.locator('#references_0_verified').uncheck()
            expect(page.locator('#references_0_proof')).not_to_be_visible()
            page.locator('#pieces').fill('0')
            expect(note).not_to_be_visible()
            with page.expect_response('**/'+path) as response:
                page.locator('.editor-actions button[type=submit]').click()
            assert response.value.status==200, response.value.status
            row=item()
            assert row['pieces']==0 and row['summary'] is None
            assert row['references'][0]['verified'] is False and row['references'][0]['proof'] is None
            print('Mobile UI typed form PASS',flush=True)
        except Exception:
            page.screenshot(path=Path.cwd()/'target/tmp/admin-typed-failure.png')
            raise
        finally:
            browser.close()
