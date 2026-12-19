"""对 tests/admin_generate.py 生成并定制的 ArticleResource 进行真实跨页操作。"""
import os
from pathlib import Path
import sys
import tempfile

from playwright.sync_api import expect, sync_playwright

from admin_databases import Client, race_updates, replica
from admin_modes import check, install


def select_across_pages(page, port, client):
    page.set_default_timeout(8000)
    base = f'http://localhost:{port}/admin'
    page.goto(base+'?locale=en')
    page.locator('[autocomplete=username]').fill('admin@example.test')
    page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    page.keyboard.press('Enter')
    expect(page.locator('.last-login a').first).to_be_visible()
    page.goto(base+'/articles?locale=en&per_page=10&sort=title')
    bulk = page.get_by_role('button', name='Selected records')
    def row(i):
        return page.get_by_role('row').filter(has_text=f'Item {i:02}')
    def choose(i):
        row(i).get_by_role('checkbox').check()
    choose(1)
    page.locator('.ant-pagination-item-2').click()
    choose(11)
    expect(bulk).to_contain_text('2 / 100')
    page.locator('.ant-pagination-item-1').click()
    expect(row(1).get_by_role('checkbox')).to_be_checked()
    # 改变查询条件后必须取消之前的跨页勾选。
    search=page.locator('.ant-pro-table-search input[id$="searchTerm"]')
    search.fill('Item 01')
    search.press('Enter')
    expect(row(2)).to_have_count(0)
    expect(bulk).to_be_disabled()
    presets=page.get_by_role('button',name='Saved filters',exact=True)
    presets.click()
    drawer=page.locator('.saved-filters:visible')
    name=drawer.get_by_role('textbox')
    name.fill('First item')
    drawer.get_by_role('button',name='Save',exact=True).click()
    expect(drawer.get_by_role('link',name='First item')).to_be_visible()
    presets.click()
    page.goto(base+'/articles?locale=en&per_page=10&sort=title')
    expect(row(2)).to_be_visible()
    presets.click()
    drawer.get_by_role('link',name='First item').click()
    expect(row(1)).to_be_visible()
    expect(row(2)).to_have_count(0)
    expect(search).to_have_value('Item 01')
    presets.click()
    drawer.get_by_role('button',name='Delete First item').click()
    expect(drawer.get_by_role('link',name='First item')).to_have_count(0)
    # 篡改本地保存值不能导航到编辑页或未经授权的筛选列。
    page.evaluate("""() => {
        const key=Object.keys(localStorage).find(k=>k.startsWith('openrust.admin.filters.'))
        if(!key)throw new Error('missing filter preference')
        localStorage.setItem(key,JSON.stringify([{name:'Forbidden',query:'filter[author_id]=7'},{name:'Edit',query:'edit=1'}]))
    }""")
    page.goto(base+'/articles?locale=en&per_page=10&sort=title')
    expect(row(2)).to_be_visible()
    presets.click()
    for preset in ('Forbidden','Edit'):
        expect(drawer.get_by_role('button',name=preset,exact=True)).to_be_disabled()
        drawer.get_by_role('button',name='Delete '+preset).click()
    presets.click()
    print('Saved filters, restore, removal and tampered parameters PASS')
    search.fill('Item')
    search.press('Enter')
    expect(row(2)).to_be_visible()
    choose(1)
    page.locator('.ant-pagination-item-2').click()
    choose(11)
    bulk.click()
    page.get_by_role('menuitem',name='发布').click()
    confirm=page.get_by_role('dialog').last
    expect(confirm).to_contain_text('(2)')
    with page.expect_response('**/articles/bulk/publish') as reply:
        confirm.locator('.ant-btn-primary').click()
    assert reply.value.status==200
    assert sorted(reply.value.json()['data']['ids'])==[1,11]
    expect(bulk).to_be_disabled()
    entries=client.call('articles?per_page=20')['data']
    assert sorted(row['id'] for row in entries if row['status']=='published')==[1,11]
    expect(row(11).get_by_role('button', name='发布')).to_have_count(0)
    expect(row(11).get_by_role('checkbox')).to_be_disabled()
    expect(row(12).get_by_role('button',name='发布')).to_be_visible()
    client.call('articles/11/actions/publish','POST',{},404)
    client.call('articles/bulk/publish','POST',{'ids':[2,11]},404)
    assert client.call('articles/2')['data']['status']=='draft'
    row(12).get_by_role('button',name='View',exact=True).click()
    detail=page.get_by_role('dialog')
    expect(detail).to_contain_text('Item 12')
    detail.get_by_role('button',name='发布').click()
    with page.expect_response('**/articles/12/actions/publish') as single:
        page.locator('.ant-popconfirm:visible .ant-btn-primary').click()
    assert single.value.status==200
    expect(detail).to_have_count(0)
    assert 'record=' not in page.url
    expect(row(12).get_by_role('checkbox')).to_be_disabled()
    assert client.call('articles/12')['data']['status']=='published'
    for index in (12,11):
        row(index).get_by_role('button',name='Delete',exact=True).click()
        with page.expect_response(f'**/articles/{index}') as deletion:
            page.locator('.ant-popconfirm:visible .ant-btn-primary').click()
        assert deletion.value.status in (200,204)
        expect(row(index)).to_have_count(0)
    expect(row(1)).to_be_visible()
    assert 'page=2' not in page.url
    print('Action conditions, detail publish and last-page deletion PASS')
    print('Cross-page selection, filter reset and authorized bulk publish PASS')


def form_flow(page, port, client):
    origin=f'http://localhost:{port}/admin/articles?locale=en'
    writes=[]
    def watch(req):
        if req.method in ('POST', 'PATCH') and '/articles' in req.url:
            writes.append(req.method)
    page.on('request',watch)
    page.set_viewport_size(dict(width=390,height=844))
    page.goto(origin+'&edit=new')
    title=page.locator('input#title')
    content=page.locator('textarea#content')
    save=page.get_by_role('button',name='Save',exact=True)
    expect(title).to_be_visible()
    expect(content).to_be_hidden()
    expect(save).to_have_count(0)
    next_step=page.locator('.editor-actions .ant-btn-primary')
    next_step.click()
    expect(page.locator('.ant-form-item-explain-error').first).to_be_visible()
    title.fill('Workflow')
    title.press('Enter')
    expect(content).to_be_visible()
    content.fill('Remember me')
    page.locator('.editor-actions button').first.click()
    expect(title).to_have_value('Workflow')
    next_step.click()
    expect(content).to_be_visible()
    expect(content).to_have_value('Remember me')
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    assert not writes,writes
    with page.expect_response('**/articles') as created:
        save.click()
    assert created.value.status==201
    page.wait_for_url(lambda url: 'edit=' not in url)
    record=client.call('articles?search=Workflow')['data']
    assert len(record)==1
    key=str(record[0]['id'])
    page.set_viewport_size(dict(width=1440,height=900))
    page.goto(origin+'&edit='+key)
    expect(title).to_have_value('Workflow')
    title.fill('X'*101)
    page.locator('.ant-tabs-tab').filter(has_text='正文').click()
    expect(content).to_have_value('Remember me')
    content.fill('Retained edit')
    with page.expect_response('**/articles/'+key) as invalid:
        save.click()
    assert invalid.value.status==422
    expect(title).to_be_visible()
    expect(page.locator('.ant-form-item-explain-error').first).to_be_visible()
    title.fill('Updated')
    page.locator('.ant-tabs-tab').filter(has_text='正文').click()
    expect(content).to_have_value('Retained edit')
    with page.expect_response('**/articles/'+key) as saved:
        save.click()
    assert saved.value.status==200
    page.wait_for_url(lambda url: 'edit=' not in url)
    result=client.call('articles/'+key)['data']
    assert (result['title'],result['content'])==('Updated','Retained edit')
    assert writes==['POST','PATCH','PATCH'],writes
    print('Mobile wizard, no intermediate writes, tabs and server validation redirect PASS',flush=True)


def run(binary,driver):
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as folder:
        host=install(Path(folder)/'site',driver)
        root,env,sql,_=host
        identity={'sqlite':'INTEGER PRIMARY KEY','mysql':'BIGINT PRIMARY KEY AUTO_INCREMENT',
                  'pgsql':'BIGSERIAL PRIMARY KEY'}[driver]
        sql(f'CREATE TABLE articles(id {identity},title VARCHAR(100),content TEXT,status VARCHAR(20),author_id BIGINT)')
        sql('CREATE TABLE products(id INTEGER PRIMARY KEY,title TEXT,content TEXT)')
        check(binary,host,['admin'],{})
        with replica(binary,root,env) as port, sync_playwright() as engine:
            client=Client(port,'admin','/api')
            for i in range(1,13):
                client.call('articles','POST',dict(title=f'Item {i:02}',content='Body'),201)
            # 第二条状态不合格时第一条仍为草稿。服务器不能依赖数据库排序规则忽略大小写。
            sql("UPDATE articles SET status='DRAFT' WHERE id=2")
            client.call('articles/bulk/publish','POST',{'ids':[1,2]},404)
            assert sql('SELECT status FROM articles WHERE id IN (1,2) ORDER BY id')==['draft','DRAFT']
            sql("UPDATE articles SET status='draft' WHERE id=2")
            browser=engine.chromium.launch()
            page=browser.new_page(locale='en-US')
            try:
                select_across_pages(page,port,client)
                form_flow(page,port,client)
            except Exception:
                out=Path.cwd()/'target/tmp/admin-bulk'
                out.mkdir(parents=True,exist_ok=True)
                page.screenshot(path=out/'failure.png')
                raise
            finally:
                browser.close()
            with replica(binary,root,env) as second:
                peer=Client(second,'admin','/api')
                race_updates(client,peer,'articles/bulk/publish',
                             [{'ids':[2,3]}, {'ids':[3,2]}],200,method='POST',rejected=404)
                assert sql('SELECT status FROM articles WHERE id IN (2,3)')==['published','published']
                print(driver,'concurrent publish with reversed ids PASS')


if __name__=='__main__':
    run(Path(sys.argv[1]).resolve(),sys.argv[2] if len(sys.argv)>2 else 'sqlite')
