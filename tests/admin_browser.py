"""在启用 Excel 的 browser_preview 上用 Playwright 验证后台语言、键盘与触屏布局。"""

import argparse
from admin_articles import Client
from playwright.sync_api import expect, sync_playwright


def check_navigation(page, mobile):
    """切换页面时不能重建后台框架或短暂挂载登录页。"""
    page.evaluate('''() => {
        window.adminHeader = document.querySelector('.workspace > header');
        window.loginFlashed = false;
        new MutationObserver(records => {
            for (const record of records) for (const node of record.addedNodes)
                if (node.matches?.('.login') || node.querySelector?.('.login')) window.loginFlashed = true;
        }).observe(document.body, {subtree:true, childList:true});
    }''')
    if mobile:
        page.locator('.crumbs button').click()
    menu = page.locator('.nav-drawer' if mobile else 'aside')
    menu.locator('a[href*="tab=members"]').click()
    expect(page.locator('.member-grid')).to_be_visible()
    expect(page.locator('main')).to_have_count(1)
    expect(page.locator('main h1')).to_have_count(0)
    expect(page.locator('.member-grid .ant-pro-table-list-toolbar-title')).to_have_count(0)
    if mobile:
        expect(menu).to_be_hidden()
    page.go_back()
    expect(page.get_by_text('Built-in administrator', exact=True)).to_be_visible()
    page.go_forward()
    expect(page.locator('.member-grid')).to_be_visible()
    page.keyboard.press('Control+k')
    dialog = page.get_by_role('dialog')
    expect(dialog).to_have_count(1)
    search = dialog.get_by_role('textbox')
    expect(search).to_be_focused()
    search.fill('roles')
    search.press('ArrowDown')
    search.press('Escape')
    expect(dialog).to_be_hidden()
    # 异步表单控件不能再次执行无版本参数的入口，导致重复的全局快捷键监听器。
    assert page.evaluate('''performance.getEntriesByType('resource')
        .filter(entry=>new URL(entry.name).pathname.endsWith('/admin/admin.js')).length''') == 1
    page.go_back()
    expect(page.get_by_text('Built-in administrator', exact=True)).to_be_visible()
    assert page.evaluate("window.adminHeader === document.querySelector('.workspace > header') && !window.loginFlashed")


def check_dashboard(page, base):
    page.goto(base + '?locale=en')
    widget = page.locator('[data-widget="briefing"]')
    expect(widget).to_contain_text("审核提示")
    expect(widget.locator('admin-editor')).to_have_text('编辑账号 1')
    # 工作台各组独立加载。刷新前等待图表请求结束，避免 WebKit 将中断的请求视为页面错误。
    expect(page.locator('.legend a').first).to_be_visible()
    page.route('**/schemas/briefing', lambda route: route.fulfill(status=503, json={'message': 'Widget unavailable'}))
    page.reload()
    expect(widget.locator('.ant-alert-error')).to_be_visible()
    page.unroute('**/schemas/briefing')
    legend = page.locator('.legend a').first
    expect(legend).to_be_visible()
    count = int(legend.locator('strong').inner_text())
    page.locator('.chart-tools label').last.click()
    expect(page.locator('.bars .ant-progress').first).to_be_visible()
    page.evaluate('window.adminHeader = document.querySelector(".workspace > header")')
    with page.expect_response('**/articles?*filter*') as filtered:
        legend.click()
    assert filtered.value.json()['meta']['total'] == count
    expect(page.locator('.resource-grid')).to_be_visible()
    assert page.evaluate('window.adminHeader.isConnected')
    page.go_back()
    expect(page.locator('.bars')).to_be_visible()
    with page.expect_response('**/articles?*') as all_rows:
        page.locator('.metrics a[href*="/articles"]').click()
    assert 'filter' not in all_rows.value.url
    expect(page.locator('.resource-grid')).to_be_visible()


def check(browser, base, device):
    page = browser.new_page(**device)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.set_default_timeout(8000)
    page.goto(base + '/roles?locale=en', wait_until='networkidle')
    email = page.locator('[autocomplete=username]')
    email.click()
    email.press_sequentially('admin@example.test')
    page.keyboard.press('Tab')
    password = page.locator('[autocomplete=current-password]')
    expect(password).to_be_focused()
    expect(email).to_have_value('admin@example.test')
    password.fill('admin-session-fixture')
    page.keyboard.press('Enter')
    expect(page.get_by_text('Built-in administrator', exact=True)).to_be_visible()
    check_navigation(page, bool(device))
    if not device:
        expect(page.locator('aside')).to_have_css('width', '220px')
        expect(page.locator('.workspace > header')).to_have_css('height', '56px')
        expect(page.locator('.page-tabs')).to_have_css('height', '40px')
        page.locator('.crumbs button').click()
        expect(page.locator('aside')).to_have_css('width', '64px')
        page.locator('.crumbs button').click()
    page.get_by_role('button', name='Find a page').click()
    search = page.get_by_role('dialog').get_by_role('textbox')
    expect(search).to_be_focused()
    search.fill('articles')
    expect(page.get_by_role('dialog').get_by_role('link')).to_have_count(1)
    page.keyboard.press('Escape')
    expect(page.get_by_role('dialog')).to_be_hidden()
    create = page.get_by_role('button', name='Create · Role')
    if device:
        create.tap()
    else:
        create.focus()
        page.keyboard.press('Enter')
    drawer = page.get_by_role('dialog')
    expect(drawer.get_by_text('Permissions', exact=True)).to_be_visible()
    drawer.get_by_role('button', name='Save').click()
    expect(drawer.locator('.ant-form-item-explain-error').first).to_be_visible()
    page.keyboard.press('Escape')
    expect(drawer).to_be_hidden()
    check_dashboard(page, base)
    page.goto(base + '/shelves?locale=en')
    shelf = page.locator('tr[data-row-key="1"]')
    expect(shelf).to_contain_text('展示柜')
    expect(page.locator('[data-slot="header"] admin-editor')).to_have_text('编辑账号 1')
    expect(page.locator('[data-slot="toolbar"]')).to_contain_text('可批量改名')
    shelf.get_by_role('button', name='View', exact=True).click()
    detail = page.locator('[data-slot="detail"]')
    expect(detail).to_contain_text('<em>只读</em>')
    expect(detail.locator('em')).to_have_count(0)
    expect(page.locator('[data-slot="record"]')).to_contain_text("展示柜 · 版本 1")
    page.keyboard.press('Escape')
    expect(detail).to_be_hidden()
    shelf.get_by_role('button', name='Add subcategory').click()
    drawer = page.get_by_role('dialog')
    expect(drawer).to_contain_text('展示柜')
    expect(drawer.locator('[data-slot="create"]')).to_contain_text('请确认上级目录')
    title = '子类-' + browser.browser_type.name
    drawer.locator('input#title').fill(title)
    with page.expect_response('**/service/admin/v1/shelves') as created:
        drawer.get_by_role('button', name='Save').click()
    assert created.value.status == 201
    child = page.locator('tr.ant-table-row-level-1').filter(has_text=title)
    expect(child.get_by_text(title, exact=True)).to_be_visible()
    child.get_by_role('button', name='修改名称').click()
    action = page.get_by_role('dialog')
    with page.expect_response('**/actions/rename') as rejected:
        action.locator('button[type=submit]').click()
    assert rejected.value.status == 422
    expect(action.locator('.ant-form-item-explain-error')).to_be_visible()
    action.locator('input#new_title').fill('改名-' + title)
    with page.expect_response('**/actions/rename') as renamed:
        action.locator('button[type=submit]').click()
    assert renamed.value.status == 200
    expect(child.get_by_text('改名-' + title, exact=True)).to_be_visible()
    shelf.get_by_role('button', name='Add subcategory').click()
    second = '另一项-' + browser.browser_type.name
    drawer.locator('input#title').fill(second)
    drawer.get_by_role('button', name='Save').click()
    sibling = page.locator('tr.ant-table-row-level-1').filter(has_text=second)
    for row in [child, sibling]:
        row.get_by_role('checkbox').check()
    page.get_by_role('button', name='Selected records').click()
    page.get_by_role('menuitem', name='修改名称').click()
    common = '批量-' + browser.browser_type.name
    action.locator('input#new_title').fill(common)
    with page.expect_response('**/bulk/rename') as changed:
        action.locator('button[type=submit]').click()
    assert changed.value.status == 200 and len(changed.value.json()['data']['ids']) == 2
    expect(page.locator('tr.ant-table-row-level-1').get_by_text(common, exact=True)).to_have_count(2)
    record = changed.value.json()['data']['ids'][0]
    page.locator(f'tr[data-row-key="{record}"]').get_by_role('button', name='Edit', exact=True).click()
    pending = drawer.locator('input#title')
    expect(drawer.locator('[data-slot="edit"]')).to_contain_text('修改仅对当前目录生效')
    pending.fill('尚未提交')
    api = page.evaluate('location.origin') + '/service/admin/v1'
    url = f'{api}/shelves/{record}'
    current = page.request.get(url).json()['data']
    token = page.request.get(api + '/session').json()['data']['csrf_token']
    other = page.request.patch(url, data={'title': '另一位编辑', 'versions': {str(record): current['revision']}},
                               headers={'X-CSRF-TOKEN': token, 'X-OpenRust-Admin': '1', 'Accept':'application/json'})
    assert other.status == 200, other.text()
    with page.expect_response(f'**/shelves/{record}') as stale:
        drawer.get_by_role('button', name='Save').click()
    assert stale.value.status == 409
    expect(pending).to_have_value('尚未提交')
    assert page.request.get(url).json()['data']['title'] == '另一位编辑'
    page.once('dialog', lambda dialog: dialog.accept())
    for path, label in [('organization', 'التعيينات'), ('media', 'رفع ملف'), ('menus', 'المجموعة')]:
        with page.expect_response(f'**/service/admin/v1/{path}*') as response:
            page.goto(f'{base}/{path}?locale=ar')
        assert response.value.status == 200, response.value.url
        assert 'data' in response.value.json()
        expect(page.get_by_text(label, exact=True).first).to_be_visible()
        expect(page.locator('html')).to_have_attribute('dir', 'rtl')
        if device:
            expect(page.locator('aside')).to_have_css('width', '0px')
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), path
    with page.expect_response('**/service/admin/v1/articles?*') as listing:
        page.goto(base + '/articles?locale=ar')
    assert listing.value.status == 200
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), 'articles RTL'
    page.get_by_role('button', name='استيراد من Excel').click()
    dialog = page.get_by_role('dialog')
    expect(dialog).to_contain_text('الحد الأقصى لحجم الملف 2 MiB')
    expect(dialog.get_by_text('title, content', exact=True)).to_have_attribute('dir', 'ltr')
    with page.expect_response('**/service/admin/v1/articles?*') as listing:
        page.goto(base + '/articles?locale=en')
    assert listing.value.status == 200
    if not device:
        query = page.locator('.ant-pro-table-search').get_by_role('textbox')
        query.fill('absent-wireframe-test')
        query.press('Enter')
        page.wait_for_url('**/*search=absent-wireframe-test*')
        page.reload(wait_until='networkidle')
        expect(query).to_have_value('absent-wireframe-test')
        expect(page.locator('.ant-table-placeholder')).to_be_visible()
    button = page.get_by_role('button', name='Create', exact=True)
    if device:
        button.tap()
    else:
        button.click()
    body = page.get_by_role('textbox', name='正文')
    expect(body).to_be_visible()
    body.fill('## 编辑预览\n\n**内容**')
    expect(body).to_have_value('## 编辑预览\n\n**内容**')
    page.get_by_text('Preview', exact=True).click()
    expect(page.get_by_role('heading', name='编辑预览')).to_be_visible()
    page.get_by_text('Write', exact=True).click()
    expect(body).to_have_value('## 编辑预览\n\n**内容**')
    assert 'edit=new' in page.url
    page.once('dialog', lambda dialog: dialog.accept())
    page.get_by_role('button', name='Records', exact=True).click()
    expect(button).to_be_visible()
    assert 'edit=' not in page.url
    assert not errors, errors
    page.close()


def check_members(browser, port):
    """在全新 browser_preview 中用独立会话验证按人授权和旧页面撤权。"""
    api = Client(port, 'admin')
    role = api.call('roles', 'POST', {'name': '发布复验', 'abilities': [
        'admin.access', 'article.view_any', 'article.view', 'article.publish',
    ]}, 201)['data']['id']
    path = f'roles/{role}/users/10'
    base = f'http://localhost:{port}/admin'

    def login(name, target):
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        page.set_default_timeout(8000)
        page.goto(f'{base}/{target}', wait_until='networkidle')
        page.locator('[autocomplete=username]').fill(f'{name}@example.test')
        page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
        page.keyboard.press('Enter')
        return page

    try:
        admin = login('admin', 'roles?locale=en&tab=members')
        search = admin.get_by_role('searchbox')
        search.fill('no-such-account')
        search.press('Enter')
        expect(admin.locator('.ant-empty')).to_be_visible()
        search.fill('10')
        search.press('Enter')
        expect(admin.locator('tbody tr')).to_have_count(1)
        expect(admin.locator('tbody')).to_contain_text('editor')
        assert admin.evaluate('document.documentElement.scrollWidth <= innerWidth')
        admin.get_by_role('button', name='Edit', exact=True).click()
        grant = admin.get_by_role('dialog').locator('.member-role').filter(has_text='发布复验')

        def change(action):
            grant.get_by_role('button', name=action, exact=True).click()
            with admin.expect_response(f'**/admin/v1/{path}') as response:
                admin.locator('.ant-popconfirm .ant-btn-primary').click()
            assert response.value.status == 204

        change('Add')
        editor = login('editor', 'articles?locale=en')
        publish = editor.get_by_role('button', name='发布', exact=True).first
        expect(publish).to_be_visible()
        change('Remove')
        expect(grant.get_by_role('button', name='Add', exact=True)).to_be_visible()
        publish.click()
        with editor.expect_response('**/articles/1/actions/publish') as response:
            editor.locator('.ant-popconfirm .ant-btn-primary').click()
        assert response.value.status == 403
        # 夹具中管理员也受作者范围限制，恢复编辑角色后从有权访问的账号核对原文。
        change('Add')
        assert Client(port, 'editor').call('articles/1')['data']['status'] == 'draft'
        editor.close()
        admin.close()
    finally:
        api.call(path, 'DELETE', {}, 204)
        api.call(f'roles/{role}', 'DELETE', expected=204)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--port', type=int, required=True)
    parser.add_argument('--members', action='store_true', help='在全新文章预览夹具中复验按用户撤权')
    args = parser.parse_args()
    with sync_playwright() as playwright:
        for engine, model in [(playwright.webkit, 'iPhone 13'), (playwright.chromium, 'Pixel 5'),
                              (playwright.firefox, None)]:
            with engine.launch() as browser:
                check(browser, f'http://localhost:{args.port}/admin', playwright.devices[model] if model else {})
                if args.members and engine.name == 'chromium':
                    check_members(browser, args.port)
                print(engine.name, browser.version, model or 'desktop', 'PASS', flush=True)
