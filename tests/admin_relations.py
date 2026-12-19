"""关系编辑器使用独立 SQLite、真实 Web 登录和 HTTP 读回。"""
from pathlib import Path
import os
import sys
import tempfile
from playwright.sync_api import expect, sync_playwright
from admin_modes import install, check
from admin_databases import replica, Client


def editor(page, port, api, out):
    base = f'http://localhost:{port}/admin'
    page.set_default_timeout(8000)
    page.goto(base + '?locale=en')
    page.locator('[autocomplete=username]').fill('admin@example.test')
    page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    page.keyboard.press('Enter')
    expect(page.locator('.last-login a').first).to_be_visible()
    page.goto(base + '/blog-articles?locale=en&edit=new')
    page.locator('input#title').fill('Research draft')
    page.locator('textarea:visible').first.fill('Example body')
    refs = page.locator('[data-child="references"]')
    add = refs.get_by_role('button', name='Add row')
    save = page.locator('.editor-actions button[type=submit]')
    add.click()
    page.locator('#references_0_title').fill('Research')
    refs.locator('.ant-select').first.click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Web').click()
    save.click()
    expect(refs.locator('.ant-form-item-explain-error').first).to_be_visible()
    url=page.locator('#references_0_url')
    url.fill('file:///tmp')
    with page.expect_response('**/blog-articles') as invalid:
        save.click()
    assert invalid.value.status==422
    expect(refs.locator('.ant-form-item-explain-error').first).to_be_visible()
    expect(page.locator('input#title')).to_have_value('Research draft')
    url.fill('https://example.test/')
    add.click()
    page.locator('#references_1_title').fill('Handbook')
    refs.locator('.ant-select').last.click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Book').click()
    refs.get_by_role('button',name='Move up').last.click()
    expect(page.locator('#references_0_title')).to_have_value('Handbook')
    for width in [1440,1024,768,390]:
        page.set_viewport_size(dict(width=width,height=900))
        refs.scroll_into_view_if_needed()
        expect(save).to_be_in_viewport(ratio=1)
        page.screenshot(path=out/f'children-{width}.png',animations='disabled')
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), width
    with page.expect_response('**/blog-articles') as create:
        save.click()
    assert create.value.status==201,create.value.text()
    draft,=api.call('blog-articles?search=Research')['data']
    key=str(draft['id'])
    path='blog-articles/'+key
    first=api.call(path)['data']['references']
    assert [r['title'] for r in first]==['Handbook','Research']
    page.wait_for_url(lambda url: '/blog-articles' in url and 'edit=' not in url)
    page.goto(base+'/blog-articles?locale=en&edit='+key)
    expect(page.locator('#references_1_title')).to_have_value('Research')
    refs.get_by_role('button',name='Move up').last.click()
    page.locator('#references_0_title').fill('Revised')
    with page.expect_response('**/'+path) as saved:
        save.click()
    assert saved.value.status==200
    actual = api.call(path)['data']['references']
    assert actual==[dict(first[1],title='Revised'),first[0]], (first,actual,saved.value.request.post_data)
    page.wait_for_url(lambda url: '/blog-articles' in url and 'edit=' not in url)
    page.get_by_role('row').filter(has_text='Research draft').get_by_role('button',name='View',exact=True).click()
    expect(page.get_by_role('dialog')).to_contain_text('Revised')
    print('Nested errors, create, reorder, stable IDs, four widths and detail PASS',flush=True)


def run(binary):
    out=Path.cwd()/'target/tmp/admin-relations'
    out.mkdir(exist_ok=True,parents=True)
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as tmp:
        host=install(Path(tmp)/'site')
        check(binary,host,['admin','blog','forum'],{})
        root,env,_,_=host
        with replica(binary,root,env) as port, sync_playwright() as playwright:
            browser=playwright.chromium.launch()
            page=browser.new_page(locale='en-US')
            try:
                editor(page,port,Client(port,'admin','/api'),out)
            except Exception:
                page.screenshot(path=out/'failure.png',animations='disabled')
                raise
            finally:
                browser.close()


if __name__=='__main__':
    run(Path(sys.argv[1]).resolve())
