"""对 tests/admin_generate.py 生成并定制的 ArticleResource 进行真实跨页操作。"""
import os
from pathlib import Path
import sys
import tempfile

from playwright.sync_api import expect, sync_playwright

from admin_databases import Client, replica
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
    print('Cross-page selection, filter reset and authorized bulk publish PASS')


def run(binary):
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as folder:
        host=install(Path(folder)/'site')
        root,env,sql,_=host
        sql('CREATE TABLE articles(id INTEGER PRIMARY KEY,title TEXT,content TEXT,status TEXT,author_id INTEGER)')
        sql('CREATE TABLE products(id INTEGER PRIMARY KEY,title TEXT,content TEXT)')
        check(binary,host,['admin'],{})
        with replica(binary,root,env) as port, sync_playwright() as engine:
            client=Client(port,'admin','/api')
            for i in range(1,13):
                client.call('articles','POST',dict(title=f'Item {i:02}',content='Body'),201)
            browser=engine.chromium.launch()
            page=browser.new_page(locale='en-US')
            try:
                select_across_pages(page,port,client)
            except Exception:
                out=Path.cwd()/'target/tmp/admin-bulk'
                out.mkdir(parents=True,exist_ok=True)
                page.screenshot(path=out/'failure.png')
                raise
            finally:
                browser.close()


if __name__=='__main__':
    run(Path(sys.argv[1]).resolve())
