"""从真实管理员侧栏发现入口，逐项验证站内切换和窄屏直达。"""
from pathlib import Path
import os
import re
import sys
import tempfile
from urllib.parse import parse_qs, urlparse

from playwright.sync_api import expect, sync_playwright

from admin_databases import Client, replica
from admin_modes import install, check


def menu_links(page):
    rail = page.locator('.rail')
    expect(rail.locator('.ant-menu-submenu-title').first).to_be_visible()
    for item in rail.locator('.ant-menu-submenu-title').all():
        if item.get_attribute('aria-expanded') != 'true':
            item.click()
        expect(item).to_have_attribute('aria-expanded', 'true')
    links = rail.locator('.ant-menu-item a')
    entries = links.evaluate_all('links => links.map(a => [a.getAttribute("href"),a.textContent])')
    paths = [urlparse(url).path for url, _ in entries]
    assert all(url.startswith('/admin') and 'tab=page-' not in url and 'preview' not in url
               for url, _ in entries), entries
    assert {'/admin/blog-articles', '/admin/blog-tags', '/admin/blog-categories',
            '/admin/forum-topics', '/admin/roles', '/admin/organization', '/admin/audit',
            '/admin/settings', '/admin/menus', '/admin/media'} <= set(paths), paths
    assert len(set(url for url, _ in entries)) == len(entries), entries
    assert len(entries) >= 30, entries
    return entries


def unsaved_changes(page, entries):
    href=next(link for link,_ in entries if urlparse(link).path=='/admin/blog-tags')
    page.locator(f'.rail .ant-menu-item a[href="{href}"]').click()
    page.get_by_role('button',name='新增',exact=True).click()
    name=page.locator('input#name')
    name.fill('Keep this draft')
    page.wait_for_url('**/blog-tags?**per_page=20*')
    original=page.url
    page.keyboard.press('Escape')
    confirm=page.locator('.ant-modal-confirm:visible')
    expect(confirm).to_contain_text('放弃未保存的更改')
    confirm.locator('.ant-btn-default').click()
    expect(confirm).to_have_count(0)
    expect(name).to_have_value('Keep this draft')
    dialogs=[]
    def cancel(dialog):
        dialogs.append(dialog.message)
        dialog.dismiss()
    page.once('dialog',cancel)
    with page.expect_event('dialog'):
        page.evaluate('history.back()')
    expect(page).to_have_url(original)
    expect(name).to_have_value('Keep this draft')
    assert dialogs==['放弃未保存的更改？'],dialogs
    page.once('dialog',lambda dialog:dialog.accept())
    page.evaluate('history.back()')
    expect(page.locator('.metrics>a')).to_have_count(6)
    expect(name).to_have_count(0)
    print('Drawer dismissal, browser back cancellation and discard PASS',flush=True)


def restore_tabs(page, port, entries):
    api=Client(port,'admin','/api')
    for n in range(16):
        api.call('blog-articles','POST',dict(title=f'Tab state {n}',content='Body'),201)
    href,label=next(pair for pair in entries if urlparse(pair[0]).path=='/admin/blog-articles')
    topics,_=next(pair for pair in entries if urlparse(pair[0]).path=='/admin/forum-topics')
    page.goto(f'http://localhost:{port}'+href+'&search=Tab+state&min[id]=1&sort=-id')
    rows=page.locator('.resource-grid tr[data-row-key]')
    expect(rows).to_have_count(16)
    page.wait_for_load_state('networkidle')
    menu_links(page)
    page.evaluate("""() => {
        history.replaceState(history.state, '', location.href+'&unknown=private&record=123')
        scrollTo(0,140)
    }""")
    page.wait_for_function('scrollY===140')
    page.locator(f'.rail a[href="{topics}"]').click()
    page.wait_for_url('**/forum-topics?**per_page=20*')
    state=page.evaluate("""() => {
        const key=Object.keys(sessionStorage).find(k=>k.startsWith('openrust.admin.grids.'))
        const saved=JSON.parse(sessionStorage[key])
        const grid=saved.find(p=>p.key==='blog-articles')
        const original={...grid}
        grid.query+='&unknown=private&edit=new&tab=members'
        saved.push({key:'removed-resource',query:'search=hidden',scroll:10})
        sessionStorage[key]=JSON.stringify(saved)
        return [key,original]
    }""")
    storage,article=state
    assert article['scroll']==140 and 'private' not in article['query'] and 'record' not in article['query'],article
    page.reload()
    tab=page.locator('.page-tabs').get_by_role('tab',name=label,exact=True)
    tab.click()
    expect(rows).to_have_count(16)
    page.wait_for_function('scrollY===140')
    query=parse_qs(urlparse(page.url).query)
    assert query['search']==['Tab state'] and query['min[id]']==['1'] and query['sort']==['-id'],query
    assert not {'unknown','edit','tab','record'}.intersection(query),query
    assert 'removed-resource' not in page.evaluate('k=>sessionStorage[k]',storage)
    tab.locator('..').locator('.ant-tabs-tab-remove').click()
    expect(tab).to_have_count(0)
    assert 'blog-articles' not in page.evaluate("k=>sessionStorage[k]||''",storage)
    page.reload()
    page.wait_for_url('**/forum-topics?**per_page=20*')
    expect(page.locator('.resource-grid')).to_be_visible()
    menu_links(page)
    page.locator(f'.rail a[href="{href}"]').click()
    total=api.call('blog-articles?per_page=20')['meta']['total']
    assert total>16,total
    expect(rows).to_have_count(min(total,20))
    assert 'search=' not in page.url
    print('Tab restore, allowed filters, scroll, invalid keys and close PASS',flush=True)


def sweep(browser, port):
    origin = f'http://localhost:{port}'
    page = browser.new_page(viewport={'width':1440, 'height':900}, locale='zh-CN')
    page.set_default_timeout(10000)
    errors = []
    page.on('pageerror', lambda exc: errors.append(str(exc)))
    page.on('response', lambda res: errors.append((res.status, res.url)) if res.status >= 400 else None)
    page.goto(origin + '/admin?locale=zh-Hans')
    page.locator('[autocomplete=username]').fill('admin@example.test')
    page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    page.keyboard.press('Enter')
    expect(page.locator('.metrics>a')).to_have_count(6)
    entries = menu_links(page)
    unsaved_changes(page, entries)
    restore_tabs(page,port,entries)
    page.goto(origin+'/admin?locale=zh-Hans')
    expect(page.locator('.metrics>a')).to_have_count(6)
    menu_links(page)
    print('Visible sidebar', len(entries), entries, flush=True)
    for width in [1440, 390]:
        page.set_viewport_size({'width':width,'height':900})
        for href, label in entries:
            if width == 1440:
                page.locator(f'.rail .ant-menu-item a[href="{href}"]').click()
            else:
                response = page.goto(origin + href)
                assert response.status == 200, (href, response.status)
            body = page.locator('main.page-body')
            expect(body).to_have_attribute('aria-label', label)
            page.wait_for_load_state('networkidle')
            expect(body.locator('.ant-skeleton:visible,.ant-spin-spinning:visible')).to_have_count(0)
            expect(body).to_have_text(re.compile(r'\S'),use_inner_text=True)
            assert not body.locator('.ant-alert-error,.ant-result-error,.ant-result-403').count(), (href, body.inner_text()[:200])
            assert not errors, (href, errors)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), (href, width)
            print(width, href, label, 'PASS', flush=True)
    page.close()


def run(binary):
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as tmp:
        site = install(Path(tmp)/'navigation')
        check(binary, site, ['admin','blog','forum'], {})
        root, env, _, _ = site
        with replica(binary, root, env) as port, sync_playwright() as engine:
            browser = engine.chromium.launch()
            try:
                sweep(browser, port)
            except Exception:
                folder = Path('target/tmp/admin-navigation')
                folder.mkdir(parents=True,exist_ok=True)
                browser.contexts[0].pages[0].screenshot(path=folder/'failure.png')
                raise
            finally:
                browser.close()


if __name__ == '__main__':
    run(Path(sys.argv[1]).resolve())
