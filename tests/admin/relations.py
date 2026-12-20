"""用隔离数据库、真实 Web 登录和可选的纯 API 进程验证关系编辑器。"""
from pathlib import Path
import argparse
import base64
import json
from functools import partial
import os
import urllib.parse
import subprocess
import urllib.error
import urllib.request
import tempfile
from playwright.sync_api import expect, sync_playwright
from modes import install, check
from databases import replica, Client


def exchange(binary,root,env,client,article,topic):
    # 生成的代码只写入调用者为本次测试准备的客户端临时目录。
    with replica(binary,root,env) as port:
        for asset in ('admin','vendor/admin/admin.js'):
            try:
                with urllib.request.urlopen(f'http://localhost:{port}/{asset}',timeout=10):
                    raise AssertionError(asset)
            except urllib.error.HTTPError as error:
                assert error.code==404,(asset,error.code)
        spec=subprocess.check_output([binary,'artisan','admin:openapi'],cwd=root,env=env)
        paths=json.loads(spec)['paths']
        for endpoint in ['/blog-articles','/blog-articles/trash']:
            listing=paths[endpoint]['get']['responses']['200']['content']['application/json']['schema']
            fields=listing['properties']['data']['items']['properties']
            assert fields['cover_id']['x-admin-media']=='image'
            assert fields['cover_id']['x-related-ability']=='admin.media.view'
            assert 'attachment_ids' not in fields
        from typescript import verify
        verify(client,port,spec,'relations_client.mts',article,topic)


def conditional_summary(page,api):
    # 隔离应用声明摘要只在标题为 Special、Priority 或正文为 Express 时出现，其他博客不附加这条业务约束。
    resource='blog-articles'
    item=api.call(resource,'POST',dict(title='Normal',content='Original'),201)['data']
    key=str(item['id'])
    path=resource+'/'+key
    def patch(version,status=200,**values):
        return api.call(path,'PATCH',dict(versions={key:version},**values),status)
    assert 'summary' in patch(1,422,summary='Hidden')['errors']
    assert 'summary' in patch(1,422,title='Special')['errors']
    assert 'summary' in patch(1,422,title='Priority')['errors']
    patch(1,title='Special',summary='First')
    patch(2,summary='Second')
    patch(3,title='Priority')
    assert 'summary' in patch(4,422,title='Ordinary')['errors']
    assert api.call(path)['data']['summary']=='Second'
    patch(4,title='Ordinary',summary=None)
    assert api.call(path)['data']['summary'] is None
    assert 'summary' in patch(5,422,content='Express')['errors']
    patch(5,content='Express',summary='Rush')
    patch(6,title='Special')
    patch(7,title='Ordinary')
    assert 'summary' in patch(8,422,summary=None)['errors']
    assert 'summary' in patch(8,422,content='Other')['errors']
    patch(8,content='Other',summary=None)
    assert api.call(path)['data']['summary'] is None
    title=page.locator('#title')
    summary=page.locator('#summary')
    title.fill('Ordinary')
    expect(summary).not_to_be_visible()
    title.fill('Special')
    summary.fill('Draft')
    title.fill('Priority')
    expect(summary).to_be_visible()
    expect(summary).to_have_value('Draft')
    title.fill('Ordinary')
    expect(summary).not_to_be_visible()
    title.fill('Special')
    expect(summary).to_have_value('Draft')
    body=page.locator('textarea:visible').first
    body.fill('Express')
    title.fill('Ordinary')
    expect(summary).to_be_visible()
    expect(summary).to_have_value('Draft')
    body.fill('Saved')
    expect(summary).not_to_be_visible()
    with page.expect_response('**/blog-articles') as created:
        page.locator('.editor-actions button[type=submit]').click()
    assert created.value.status==201
    assert created.value.request.post_data_json['summary'] is None
    assert all(a['summary'] is None for a in api.call(resource+'?search=Ordinary')['data'])
    print('Conditional PATCH, locked values, temporary draft and explicit clear PASS',flush=True)


def widths(page):
    handle=page.get_by_role('separator',name='Title',exact=True)
    header=handle.locator('..')
    expect(handle).to_be_visible()
    def size():
        return header.evaluate('el=>el.offsetWidth')
    before=size()
    initial_url=page.url
    box=handle.bounding_box()
    x=box['x']+box['width']/2
    y=box['y']+box['height']/2
    page.mouse.move(x,y)
    page.mouse.down()
    page.mouse.move(x+100,y,steps=6)
    page.mouse.up()
    expect(handle).to_have_attribute('aria-valuenow',str(before+100))
    assert page.url==initial_url
    assert abs(size()-before-100)<=2
    stored=page.evaluate("() => Object.keys(localStorage).find(k=>k.startsWith('openrust.admin.widths.')&&k.endsWith('.blog-articles'))")
    assert stored
    page.reload()
    expect(handle).to_be_visible()
    assert abs(size()-before-100)<=2
    handle.press('ArrowLeft')
    expect(handle).to_have_attribute('aria-valuenow',str(before+84))
    handle.press('Delete')
    expect(handle).to_have_attribute('aria-valuenow',str(before))
    handle.press('ArrowRight')
    expect(handle).to_have_attribute('aria-valuenow',str(before+16))
    handle.dblclick()
    expect(handle).to_have_attribute('aria-valuenow',str(before))
    assert initial_url==page.url
    page.evaluate("(k)=>localStorage.setItem(k,JSON.stringify({title:1000000}))",stored)
    page.reload()
    expect(handle).to_have_attribute('aria-valuenow',str(before))
    page.evaluate("(k)=>localStorage.removeItem(k)",stored)
    print('Width after drag, reload, keyboard and reset PASS',flush=True)


def drag_child(page,refs):
    refs.evaluate("el=>el.scrollIntoView({block:'center',behavior:'instant'})")
    handles=refs.locator('.child-handle')
    expect(handles).to_have_count(2)
    # 切换屏宽会重排侧栏。等手柄可命中且位置稳定后再按下鼠标。
    handles.first.hover()
    start,end=(h.bounding_box() for h in handles.all())
    x=start['x']+start['width']/2
    assert handles.first.evaluate('el=>el.matches(":hover")')
    page.mouse.down()
    page.mouse.move(x,start['y']+start['height']+8,steps=4)
    expect(handles.first).to_have_attribute('aria-pressed','true')
    page.mouse.move(x,end['y']+end['height'],steps=12)
    page.mouse.up()


def preview_row(page,key,path):
    row=page.locator(f'tr[data-row-key="{key}"]')
    expand=row.locator('button.ant-table-row-expand-icon')
    preview=page.locator('.row-preview')
    requests=[]
    def detail(url):
        target = urllib.parse.urlsplit(url)
        return target.path.endswith('/'+path) and urllib.parse.parse_qs(target.query)=={'locale':['en']}

    def observe(request):
        if detail(request.url):
            requests.append(request.method)
    page.on('request',observe)
    page.reload()
    expect(expand).to_be_visible()
    assert not requests,requests
    # 失败停留在本行，不替换列表或泄漏上次详情。
    page.route(detail,lambda route:route.fulfill(status=503,json={'message':'Retry the record'}),times=1)
    expand.click()
    error=page.locator('.ant-table-expanded-row .ant-alert')
    expect(error).to_contain_text('Service temporarily unavailable')
    expect(error).not_to_contain_text('Retry the record')
    expect(preview).to_have_count(0)
    error.get_by_role('button').click()
    expect(preview).to_contain_text('Reading')
    expect(preview).to_contain_text('Label 20')
    expect(preview.locator('.child-records tbody tr')).to_have_count(2)
    expect(preview.locator('.child-records tbody tr').first).to_contain_text('Revised')
    assert 'record=' not in page.url
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    expand.click()
    expect(preview).to_have_count(0)
    expand.click()
    expect(preview).to_contain_text('Revised')
    assert requests==['GET']*3,requests
    expand.click()
    expect(preview).to_have_count(0)
    page.remove_listener('request',observe)
    print('Lazy row expansion, relation labels, ordered children, retry and refetch PASS',flush=True)


def child_pages(page, base, api, out):
    address='https://example.test/'+'a'*200
    refs=[dict(title=f'Book {i}',kind='book') for i in range(1,11)]
    refs.append(dict(title='Last source',kind='web',url=address))
    key=api.call('blog-articles','POST',dict(title='References',content='Text',references=refs),201)['data']['id']
    path=f'/blog-articles/{key}'
    requests=[]
    def observe(request):
        if request.url.partition('?')[0].endswith(path):
            requests.append(request.method)
    page.on('request',observe)
    page.goto(base+f'/blog-articles?locale=en&record={key}')
    section=page.get_by_role('dialog').locator('.child-table')
    grid=section.locator('table.child-records')
    rows=grid.locator('tbody tr')
    expect(rows).to_have_count(10)
    expect(grid.locator('thead th[scope=col]')).to_have_count(4)
    expect(rows.last.locator('th[scope=row]')).to_have_text('10')
    expect(rows.last).to_contain_text('Book 10')
    section.locator('.ant-pagination-next button').click()
    expect(rows).to_have_count(1)
    expect(rows.locator('th[scope=row]')).to_have_text('11')
    expect(rows.get_by_role('link')).to_have_attribute('href',address)
    for width in [1440,1024,768,390]:
        page.set_viewport_size(dict(width=width,height=900))
        page.wait_for_timeout(300)
        assert grid.evaluate('el=>el.scrollWidth<=el.clientWidth+1'),width
        assert page.evaluate('document.documentElement.scrollWidth<=innerWidth'),width
        if width==1440:
            expect(rows.locator('td>span').first).to_be_hidden()
        if width in (1440,390):
            section.screenshot(path=out/f'child-details-{width}.png',animations='disabled')
    expect(rows.locator('td>span').first).to_be_visible()
    section.locator('.ant-pagination-prev button').press('Enter')
    expect(rows).to_have_count(10)
    expect(rows.first.locator('th')).to_have_text('1')
    expect(rows.first).to_contain_text('Book 1')
    assert requests==['GET'],requests
    page.remove_listener('request',observe)
    print('Child detail table, local paging, long URL and narrow labels PASS',flush=True)


def inline_edit(page,base,api):
    # 两种资源复用各自的 PATCH 和版本检查，不能覆盖别人刚提交的值。
    title='Inline draft'
    resource='blog-articles'
    created=api.call(resource,'POST',dict(title=title,content='Untouched',
        references=[dict(title='Keep',kind='book')]),201)['data']
    key=str(created['id'])
    path=resource+'/'+key
    source=api.call(path)['data']
    other=api.call(resource,'POST',dict(title='Another draft',content='Body'),201)['data']['id']
    page.goto(base+'/'+resource+'?locale=en')
    row=page.locator(f'tr[data-row-key="{key}"]')
    change=row.get_by_role('button',name='Edit · Title',exact=True)
    change.click()
    quick=page.locator('.inline-editor:visible')
    value=quick.get_by_role('textbox')
    expect(value).to_have_value(title)
    value.fill('Discard')
    page.locator(f'tr[data-row-key="{other}"]').get_by_role('button',name='Edit · Title',exact=True).click()
    expect(quick).to_have_count(1)
    expect(value).to_have_value('Another draft')
    change.press('Enter')
    expect(quick).to_have_count(1)
    expect(value).to_have_value(title)
    compose(page,value,'行内草稿')
    assert api.call(path)['data']['title'] == title
    value.fill('Cancelled')
    value.press('Escape')
    expect(quick).not_to_be_visible()
    change.click()
    expect(value).to_have_value(title)
    value.fill('   ')
    with page.expect_response('**/'+path) as invalid:
        value.press('Enter')
    assert invalid.value.status==422
    expect(quick.locator('.ant-form-item-explain-error').first).to_be_visible()
    value.fill('Updated inline')
    with page.expect_response('**/'+path) as saved:
        quick.get_by_role('button',name='Save',exact=True).click()
    assert saved.value.status==200
    assert saved.value.request.post_data_json==dict(title='Updated inline',versions={key:1})
    expect(quick).not_to_be_visible()
    expect(row).to_contain_text('Updated inline')
    assert api.call(path)['data']==dict(source,title='Updated inline',revision=2)
    change.click()
    value.fill('Keep unsaved text')
    api.call(path,'PATCH',dict(versions={key:2},title='Updated by peer'))
    with page.expect_response('**/'+path) as stale:
        value.press('Enter')
    assert stale.value.status==409
    expect(value).to_have_value('Keep unsaved text')
    assert api.call(path)['data']['title']=='Updated by peer'
    value.press('Escape')
    page.set_viewport_size(dict(width=390,height=900))
    topic=api.call('forum-topics','POST',dict(title='Inline topic',kind='question',content='Question body'),201)['data']['id']
    page.goto(base+'/forum-topics?locale=en')
    record=page.locator(f'tr[data-row-key="{topic}"]')
    record.get_by_role('button',name='Edit · Topic type',exact=True).click()
    quick.locator('.ant-select').click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Discussion').click()
    expect(quick).to_be_in_viewport(ratio=0.95)
    with page.expect_response('**/forum-topics/'+str(topic)) as posted:
        quick.get_by_role('button',name='Save',exact=True).click()
    assert posted.value.status==200
    expect(record).to_contain_text('Discussion')
    record.locator('button.ant-table-row-expand-icon').click()
    expect(page.locator('.row-preview')).to_contain_text('Question body')
    expect(page.locator('.row-preview')).to_contain_text('Discussion')
    endpoint='forum-topics/'+str(topic)
    updated=api.call(endpoint)['data']
    assert updated['kind']=='discussion'
    record.locator('button.ant-table-row-expand-icon').click()
    expect(page.locator('.row-preview')).to_have_count(0)
    api.call(endpoint,'PATCH',dict(versions={str(topic):updated['revision']},content='New from peer'))
    record.locator('button.ant-table-row-expand-icon').click()
    expect(page.locator('.row-preview')).to_contain_text('New from peer')
    print('Inline text and dictionary updates, cancellation, validation, stale draft and narrow screen PASS',flush=True)


def pick_table(page, tags, out):
    field = page.locator('.relation-lookup:has(#tag_ids)')
    launch = field.get_by_role('button',name='Choose from table',exact=False)
    modal = page.locator('.relation-picker:visible')
    picked = modal.locator('.relation-picked')
    def choice(i):
        return modal.get_by_role('checkbox',name=f'Label {i:02} · {tags[i]}',exact=True)
    def press(name):
        modal.get_by_role('button',name=name,exact=True).click()
        expect(modal).not_to_be_visible()
    page.route('**/blog-articles/options/tag_ids?*',lambda route:route.fulfill(
        status=503,json={'message':'Retry options'}),times=1)
    launch.click()
    expect(modal.get_by_role('button',name='OK',exact=True)).to_be_disabled()
    modal.get_by_role('button',name='Retry',exact=True).click()
    expect(choice(3)).to_be_checked()
    for index in range(10):
        if index!=3:
            choice(index).check()
    modal.locator('.ant-pagination-next').click()
    choice(10).check()
    expect(choice(11)).to_be_disabled()
    expect(picked).to_contain_text('12 / 12')
    choice(10).uncheck()
    expect(choice(11)).to_be_enabled()
    press('Cancel')
    expect(field).to_contain_text('Label 03')
    launch.click()
    expect(choice(3)).to_be_checked()
    choice(3).uncheck()
    modal.locator('.ant-pagination-next').click()
    choice(11).check()
    modal.locator('.ant-pagination-next').click()
    expect(choice(20)).to_be_checked()
    expect(picked).to_contain_text('Label 11')
    modal.locator('input.ant-input').first.fill('Label 02')
    expect(choice(2)).to_be_visible()
    with page.expect_response(lambda r:'options/tag_ids?' in r.url and 'search=Label+02' in r.url):
        modal.locator('input.ant-input').first.press('Enter')
    choice(2).check()
    expect(picked).to_contain_text('3 / 12')
    page.set_viewport_size(dict(width=390,height=844))
    expect(picked).to_contain_text('Label 20')
    page.screenshot(path=out/'picker-390.png',animations='disabled')
    assert modal.evaluate('el=>el.scrollWidth<=el.clientWidth && el.getBoundingClientRect().right<=innerWidth')
    press('OK')
    expect(field).to_contain_text('Label 11')
    expect(field).not_to_contain_text('Label 03')
    expect(field).to_contain_text('Label 02')
    field.locator('.ant-select-selection-item').filter(has_text='Label 11').locator('.ant-select-selection-item-remove').click()
    page.set_viewport_size(dict(width=1440,height=900))
    page.locator('.relation-lookup:has(#category_id) button[aria-label^="Choose from table"]').click()
    expect(modal.get_by_role('radio',name='Reading · ',exact=False)).to_be_checked()
    modal.get_by_role('radio',name='Library · ',exact=False).check()
    expect(picked).to_contain_text('Library')
    press('Cancel')
    expect(page.locator('.relation-lookup:has(#category_id)')).to_contain_text('Reading')
    print('Table picker selection across pages and search, narrow screen and cancel PASS',flush=True)


def compose(page, field, prefix):
    # 通过 Chromium 输入法协议生成组合事件，并确认选词按键没有进入表单提交。
    field.fill(prefix)
    field.evaluate("""element => {
        element.probe = {keys:[], submits:0}
        const inspect=event=>{
            if (event.target===element && event.isComposing) element.probe.keys.push(event.key)
            if (element.probe.keys.length===2) document.removeEventListener('keydown',inspect,true)
        }
        document.addEventListener('keydown',inspect,true)
        element.form.addEventListener('submit',()=>element.probe.submits++,{once:true})
    }""")
    cdp = page.context.new_cdp_session(page)
    try:
        cdp.send('Input.imeSetComposition',dict(text='候选',selectionStart=2,selectionEnd=2))
        expect(field).to_have_value(prefix+'候选')
        page.keyboard.press('Escape')
        expect(field).to_be_focused()
        cdp.send('Input.imeSetComposition',dict(text='编辑',selectionStart=2,selectionEnd=2))
        page.keyboard.press('Enter')
        expect(field).to_be_focused()
        cdp.send('Input.insertText',dict(text='编辑完成'))
        expect(field).to_have_value(prefix+'编辑完成')
        assert field.evaluate('element=>element.probe') == dict(keys=['Escape','Enter'],submits=0)
    finally:
        cdp.detach()


def editor(page, port, api, out, linked_summary, external, conditional):
    base = f'http://localhost:{port}/admin'
    page.set_default_timeout(8000)
    page.goto(base + '?locale=en')
    page.locator('[autocomplete=username]').fill('admin@example.test')
    page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
    page.keyboard.press('Enter')
    expect(page.locator('.last-login a').first).to_be_visible()
    # 页面查询参数优先于浏览器语言，菜单及 Schema 应使用同一语言。
    for code, resource, label, field in [
        ('zh-Hant', 'forum-topics', '論壇主題', '標題'),
        ('en', 'blog-articles', 'Blog drafts', 'Title'),
    ]:
        with page.expect_response(f'**/schemas/{resource}?locale={code}') as schema:
            page.goto(f'{base}/{resource}?locale={code}')
        assert schema.value.status == 200
        expect(page.locator('body')).to_contain_text(label)
        expect(page.get_by_role('columnheader').filter(has_text=field).first).to_be_visible()
    catalog={entry['id']:entry for entry in api.call('dashboard/pages')['data']}
    for key,resource in [('B04','blog-categories'),('B05','blog-tags')]:
        assert catalog[key]['target']==resource and catalog[key]['connected'],catalog[key]
    def section(label,parent=0):
        return api.call('blog-categories','POST',dict(name=label,parent_id=parent),201)['data']['id']
    root=section('Library')
    middle=section('Guides',root)
    category=section('Reading',middle)
    second=section('Study',middle)
    page.goto(base+'/blog-categories?locale=en')
    def order_handles():
        row=page.locator(f'tr[data-row-key="{category}"]')
        row.get_by_role('button',name='Reorder row',exact=True).click()
        area=page.locator('[data-sort=siblings]')
        expect(area.locator('.child-row')).to_have_count(2)
        # 对话框的缩放会改变拖动起止坐标，等待进场动画结束后再测量。
        area.evaluate("""async el=>{
            const modal=el.closest('.ant-modal')
            await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))
            await Promise.allSettled(modal.getAnimations().map(a=>a.finished))
        }""")
        return area
    area=order_handles()
    drag_child(page,area)
    expect(area.locator('.child-row').first).to_contain_text('Study')
    # 拖动结束时组件短暂拦截合成点击。模拟指针从手柄移向确认按钮。
    confirm=page.locator('.ant-modal-footer .ant-btn-primary')
    box=confirm.bounding_box()
    page.mouse.move(box['x']+box['width']/2,box['y']+box['height']/2,steps=12)
    with page.expect_response('**/blog-categories/reorder') as move:
        confirm.click()
    assert move.value.status==200,move.value.text()
    assert move.value.request.post_data_json['ids']==[second,category]
    page.reload()
    area=order_handles()
    expect(area.locator('.child-row').first).to_contain_text('Study')
    area.get_by_role('button',name='Move up').last.click()
    expect(area.locator('.child-row').first).to_contain_text('Reading')
    page.keyboard.press('Escape')
    expect(area).not_to_be_visible()
    assert [row['id'] for row in api.call('blog-categories?tree=1')['data'] if row['parent_id']==middle]==[second,category]
    print('Tree drag ordering, saved reload, button reorder and cancelled draft PASS',flush=True)
    tags=[api.call('blog-tags','POST',dict(name=f'Label {i:02}'),201)['data']['id'] for i in range(21)]
    page.goto(base + '/blog-articles?locale=en&edit=new')
    if conditional:
        conditional_summary(page,api)
        return
    if linked_summary:
        page.locator('input#title').fill('Special')
        page.locator('textarea:visible').first.fill('Example body')
        page.locator('.editor-actions button[type=submit]').click()
        expect(page.locator('.ant-form-item:has(#summary) .ant-form-item-explain-error')).to_be_visible()
        page.locator('input#title').fill('Ordinary')
        expect(page.locator('label[for=summary].ant-form-item-required')).to_have_count(0)
        print('Required summary follows title changes PASS',flush=True)
    basics=page.locator('[data-section=basics]')
    expect(basics.get_by_text('Article details',exact=True)).to_be_visible()
    expect(basics.locator('input#title')).to_have_count(1)
    expect(basics.locator('#summary')).to_have_count(1)
    compose(page,page.locator('input#title'),'主表标题')
    page.locator('input#title').fill('Research draft')
    maximize=page.locator('.page-body button[aria-label="Full screen"]')
    maximize.click()
    expect(page.locator('.workspace>header')).not_to_be_visible()
    expect(page.locator('input#title')).to_have_value('Research draft')
    maximize.click()
    expect(page.locator('.workspace>header')).to_be_visible()
    expect(page.locator('input#title')).to_have_value('Research draft')
    page.locator('textarea:visible').first.fill('Example body')
    category_input=page.locator('#category_id')
    category_input.click()
    def expand(label):
        page.get_by_role('button',name=label+' ›',exact=True).click()
    expand('Library')
    expand('Guides')
    trail=page.locator('.relation-trail:visible')
    expect(trail).to_contain_text('Guides')
    trail.get_by_role('button',name='Library').click()
    expect(page.get_by_role('button',name='Guides ›',exact=True)).to_be_visible()
    category_input.fill('Reading')
    expect(page.locator('.ant-select-item-option:visible').filter(has_text='Reading')).to_be_visible()
    category_input.fill('')
    expand('Guides')
    page.locator('.ant-select-item-option:visible').filter(has_text='Reading').click()
    page.locator('#tag_ids').click()
    page.get_by_role('button', name='Load more').click()
    page.locator('#tag_ids').fill('Label 20')
    page.locator('.ant-select-item-option:visible').filter(has_text='Label 20').click()
    page.locator('#tag_ids').fill('Label 03')
    page.locator('.ant-select-item-option:visible').filter(has_text='Label 03').click()
    page.keyboard.press('Escape')
    pick_table(page,tags,out)
    organize=page.locator('details[data-section=organize]')
    toggle=organize.locator('summary')
    expect(toggle).to_have_text('Categories and tags')
    toggle.press('Enter')
    expect(organize.locator('#category_id')).not_to_be_visible()
    toggle.press('Enter')
    expect(organize).to_contain_text('Reading')
    image=base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=')
    files=page.locator('details[data-section=files]')
    with page.expect_response(lambda r:r.url.endswith('/media') and r.request.method=='POST') as upload:
        files.locator('#cover_id-upload').set_input_files(dict(name='Private.png',mimeType='image/png',buffer=image))
    assert upload.value.status==201,upload.value.text()
    media_id=upload.value.json()['data']['id']
    def check_cover(section):
        img=section.get_by_role('img',name='Private.png',exact=True)
        expect(img).to_be_visible()
        img.evaluate('async node=>await node.decode()')
        assert img.evaluate('node=>node.naturalWidth>0')
    check_cover(files)
    files.locator('#attachment_ids').click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Private.png').click()
    page.keyboard.press('Escape')
    expect(files.locator('a[download]')).to_have_text('Private.png')
    refs = page.locator('[data-child="references"]')
    add = refs.get_by_role('button', name='Add row')
    save = page.locator('.editor-actions button[type=submit]')
    add.click()
    expect(page.locator('#references_0_title')).to_be_focused()
    compose(page,page.locator('#references_0_title'),'子项')
    page.locator('#references_0_title').fill('Research')
    expect(refs.get_by_role('radio',name='Web').first).to_be_checked()
    save.click()
    expect(refs.locator('.ant-form-item-explain-error').first).to_be_visible()
    url=page.locator('#references_0_url')
    expect(url).to_have_attribute('type','url')
    url.fill('file:///tmp')
    with page.expect_response('**/blog-articles') as invalid:
        save.click()
    assert invalid.value.status==422
    expect(refs.locator('.ant-form-item-explain-error').first).to_be_visible()
    expect(page.locator('input#title')).to_have_value('Research draft')
    url.fill('https://example.test/')
    add.click()
    expect(page.locator('#references_1_title')).to_be_focused()
    page.locator('#references_1_title').fill('Handbook')
    extra=page.locator('#references_1_url')
    extra.fill('https://example.test/unsaved')
    def switch_kind(label):
        radio = refs.locator('.child-row').last.get_by_role('radio',name=label)
        radio.check()
        expect(radio).to_be_checked()
    switch_kind('Book')
    expect(extra).not_to_be_visible()
    expect(url).to_be_visible()
    switch_kind('Web')
    expect(extra).to_have_value('https://example.test/unsaved')
    refs.get_by_role('radio',name='Web').last.press('ArrowRight')
    expect(refs.get_by_role('radio',name='Book').last).to_be_checked()
    expect(extra).not_to_be_visible()
    drag_child(page,refs)
    expect(page.locator('#references_0_title')).to_have_value('Handbook')
    expect(url).not_to_be_visible()
    expect(extra).to_have_value('https://example.test/')
    handle=refs.locator('.child-handle').first
    handle.press('Space')
    expect(handle).to_have_attribute('aria-pressed','true')
    # 等待排序传感器完成首帧测量，再按目标行的位置确认放置。
    page.wait_for_function('''() => {
        const el=document.querySelector('.child-row:has(.child-handle[aria-pressed=true])')
        return el?.style.transform && !el.getAnimations().length
    }''')
    page.keyboard.press('ArrowDown')
    page.wait_for_function('''() => {
        const [a,b]=document.querySelectorAll('.child-row')
        return a.getBoundingClientRect().top>b.getBoundingClientRect().top
    }''')
    page.keyboard.press('Space')
    expect(page.locator('#references_0_title')).to_have_value('Research')
    expect(extra).not_to_be_visible()
    switch_kind('Web')
    expect(extra).to_have_value('https://example.test/unsaved')
    switch_kind('Book')
    refs.get_by_role('button',name='Move up').last.click()
    expect(page.locator('#references_0_title')).to_have_value('Handbook')
    expect(url).not_to_be_visible()
    expect(extra).to_have_value('https://example.test/')
    for width in [1440,1024,768,390]:
        page.set_viewport_size(dict(width=width,height=900))
        refs.scroll_into_view_if_needed()
        expect(save).to_be_in_viewport(ratio=1)
        page.screenshot(path=out/f'children-{width}.png',animations='disabled')
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'), width
    pending=[]
    page.route('**/blog-articles',lambda route:pending.append(route),times=1)
    with page.expect_response('**/blog-articles') as create:
        with page.expect_request('**/blog-articles'):
            save.click()
        expect(add).to_be_disabled()
        expect(refs.get_by_role('radio',name='Web').first).to_be_disabled()
        expect(refs.locator('.child-handle').first).to_be_disabled()
        expect(refs.get_by_role('button',name='Move down').first).to_be_disabled()
        expect(page.locator('input#title')).to_be_disabled()
        assert len(pending)==1
        pending[0].continue_()
    assert create.value.status==201,create.value.text()
    draft,=api.call('blog-articles?search=Research')['data']
    key=str(draft['id'])
    path='blog-articles/'+key
    created=api.call(path)['data']
    assert created['cover_id']==media_id and created['attachment_ids']==[media_id],created
    assert created['author']=='Fixture' and 'author_id' not in created
    assert created['category_id']==category and created['tag_ids']==[tags[2],tags[20]], created
    first=created['references']
    assert first[0]['url'] is None and first[1]['url']=='https://example.test/'
    assert [r['title'] for r in first]==['Handbook','Research']
    page.wait_for_url(lambda url: '/blog-articles' in url and 'edit=' not in url)
    page.goto(base+'/blog-articles?locale=en&search=Research')
    cover=page.get_by_role('row').filter(has_text='Research draft').locator(f'img[src$="/media/{media_id}/thumbnail"]')
    cover.scroll_into_view_if_needed()
    expect(cover).to_be_visible()
    expect(cover).to_have_js_property('complete',True)
    assert cover.evaluate('image=>image.naturalWidth>0')
    print('Private image in article list PASS',flush=True)
    ids=[api.call('blog-articles','POST',dict(title='SelectedDraft'+n,content='Draft'),201)['data']['id'] for n in ('A','B')]
    page.goto(base+'/blog-articles?locale=en&search=SelectedDraft')
    for suffix in ('A','B'):
        page.get_by_role('row').filter(has_text='SelectedDraft'+suffix).get_by_role('checkbox').check()
    def choose_delete():
        page.get_by_role('button',name='Selected records').click()
        page.get_by_role('menuitem',name='Move to trash').click()
        modal=page.locator('.ant-modal-confirm:visible')
        expect(modal).to_contain_text('Move to trash (2)')
        return modal
    choose_delete().locator('.ant-btn-default').click()
    assert api.call('blog-articles?search=SelectedDraft')['meta']['total']==2
    with page.expect_response('**/blog-articles/bulk/delete') as moved:
        choose_delete().locator('.ant-btn-primary').click()
    assert moved.value.status==200 and moved.value.json()['data']['ids']==ids
    expect(page.get_by_role('row').filter(has_text='SelectedDraft')).to_have_count(0)
    for removed in ids:
        api.call(f'blog-articles/{removed}/force','DELETE',dict(versions={str(removed):2}))
    print('Bulk trash confirmation, cancellation and deletion PASS',flush=True)
    page.goto(base+'/blog-articles?locale=en&search=Research')
    def move():
        row=page.get_by_role('row').filter(has_text='Research draft')
        expect(row.get_by_role('cell',name='Fixture',exact=True)).to_be_visible()
        row.get_by_role('button',name='Move to trash').click()
        with page.expect_response('**/'+path) as result:
            page.locator('.ant-popconfirm:visible .ant-btn-primary').click()
        assert result.value.status==200
        expect(row).to_have_count(0)
        page.get_by_role('button',name='Trash',exact=True).click()
        expect(row).to_be_visible()
        assert 'trash=1' in page.url
        expect(row.get_by_role('button',name='Edit')).to_have_count(0)
        expect(page.get_by_role('button',name='Create',exact=True)).to_have_count(0)
        return row
    row=move()
    page.reload()
    row.get_by_role('button',name='Restore record').click()
    expect(row).to_have_count(0)
    page.get_by_role('button',name='Records',exact=True).click()
    expect(row).to_be_visible()
    assert api.call(path)['data']['references']==first
    print('Trash, refresh, restore including child rows PASS',flush=True)
    page.goto(base+'/blog-articles?locale=en&edit='+key)
    expect(page.locator('#references_1_title')).to_have_value('Research')
    readonly=page.locator('.resource-readonly')
    expect(readonly).to_contain_text('Fixture')
    expect(readonly.locator('input,select,textarea')).to_have_count(0)
    expect(readonly).not_to_contain_text('Research draft')
    expect(refs.locator('.child-row').first.get_by_role('radio',name='Book')).to_be_checked()
    for label in ['Reading','Label 20','Label 02']:
        expect(page.get_by_text(label,exact=True)).to_be_visible()
    for width in [1440,1024,768,390]:
        page.set_viewport_size(dict(width=width,height=900))
        page.locator('#tag_ids').scroll_into_view_if_needed()
        columns=basics.locator('.resource-form-grid').evaluate("e => getComputedStyle(e).gridTemplateColumns.split(' ').length")
        if width in (390,1440):
            assert columns == (1 if width==390 else 2), (width,columns)
        expect(organize.get_by_text('Label 20',exact=True)).to_be_visible()
        page.screenshot(path=out/f'selects-{width}.png',animations='disabled')
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth'),width
    page.locator('.ant-select-selection-item').filter(has_text='Label 02').locator('.ant-select-selection-item-remove').click()
    refs.get_by_role('button',name='Move up').last.click()
    expect(page.locator('#references_0_title')).to_have_value('Research')
    refs.get_by_role('button',name='Move down').first.click()
    expect(page.locator('#references_0_title')).to_have_value('Handbook')
    page.set_viewport_size(dict(width=1440,height=900))
    drag_child(page,refs)
    expect(page.locator('#references_0_title')).to_have_value('Research')
    page.set_viewport_size(dict(width=390,height=900))
    page.locator('#references_0_title').fill('Revised')
    with page.expect_response('**/'+path) as saved:
        save.click()
    assert saved.value.status==200
    assert not {'id','revision','author','author_id'} & saved.value.request.post_data_json.keys()
    assert 'versions' in saved.value.request.post_data_json
    print('Read-only edit summary includes author but no server fields in PATCH PASS',flush=True)
    assert api.call(path)['data']['tag_ids']==[tags[20]]
    actual = api.call(path)['data']['references']
    assert actual==[dict(first[1],title='Revised'),first[0]], (first,actual,saved.value.request.post_data)
    page.wait_for_url(lambda url: '/blog-articles' in url and 'edit=' not in url)
    print("Child pointer drag, keyboard and buttons retain conditional drafts and saved IDs PASS",flush=True)
    preview_row(page,key,path)
    page.get_by_role('row').filter(has_text='Research draft').get_by_role('button',name='View',exact=True).click()
    expect(page.get_by_role('dialog')).to_contain_text('Revised')
    expect(page.get_by_role('dialog')).to_contain_text('Label 20')
    expect(page.get_by_role('dialog')).to_contain_text('Reading')
    assert 'record='+key in page.url,page.url
    page.reload()
    dialog=page.get_by_role('dialog')
    expect(dialog).to_contain_text('Revised')
    detail_files=dialog.locator('[data-section=files]')
    check_cover(detail_files)
    href=detail_files.locator('a[download]').get_attribute('href')
    assert href.endswith(f'/media/{media_id}')
    assert page.request.get(urllib.parse.urljoin(base,href)).body()==image
    assert page.request.get(api.base+f'branding/{media_id}').status==404
    assert detail_files.evaluate('node=>node.scrollWidth<=node.clientWidth+1')
    print('Private cover upload, picker, thumbnail, detail and download PASS',flush=True)
    detail_basics=dialog.locator('[data-section=basics]')
    expect(basics).to_contain_text('Research draft')
    expect(dialog.locator('[data-control=title]')).to_have_count(1)
    detail_organize=dialog.locator('details[data-section=organize]')
    expect(organize).to_contain_text('Label 20')
    detail_organize.locator('summary').press('Enter')
    expect(detail_organize.locator('[data-control=tag_ids]')).not_to_be_visible()
    detail_organize.locator('summary').press('Enter')
    expect(detail_organize.locator('[data-control=tag_ids]')).to_be_visible()
    assert detail_basics.evaluate('node=>node.scrollWidth<=node.clientWidth+1')
    print('Read-only detail sections, relation keyboard toggle and reload PASS',flush=True)
    history=dialog.get_by_role('region',name='Recent revisions').locator('.ant-timeline')
    expect(history).to_be_visible()
    expect(history).to_contain_text('#1')
    audit=dialog.locator('[data-slot=history]')
    expect(audit).to_be_visible()
    expect(audit).to_contain_text('201')
    expect(audit).to_contain_text('200')
    assert audit.evaluate('node=>node.scrollWidth<=node.clientWidth+1')
    print('Resource operation timeline, status and revision history PASS',flush=True)
    assert history.evaluate('node=>node.scrollWidth<=node.clientWidth+1')
    web=dialog.get_by_role('link',name='https://example.test/',exact=True)
    expect(web).to_have_attribute('target','_blank')
    expect(web).to_have_attribute('rel','noopener noreferrer')
    page.context.grant_permissions(['clipboard-read','clipboard-write'],origin=f'http://localhost:{port}')
    web.locator('..').locator('.ant-typography-copy').click()
    page.wait_for_function("navigator.clipboard.readText().then(s=>s==='https://example.test/')")
    page.keyboard.press('Escape')
    expect(dialog).not_to_be_visible()
    assert 'record=' not in page.url
    page.set_viewport_size(dict(width=1440,height=900))
    page.goto(base+'/blog-articles?locale=en&search=Research')
    row=page.get_by_role('row').filter(has_text='Research draft')
    row.locator('.ant-typography-copy').click()
    page.wait_for_function("navigator.clipboard.readText().then(s=>s==='Research draft')")
    expect(dialog).not_to_be_visible()
    row.get_by_text('Research draft',exact=True).dblclick()
    expect(dialog).to_contain_text('Revised')
    assert 'record='+key in page.url and 'search=Research' in page.url,page.url
    page.keyboard.press('Escape')
    expect(dialog).not_to_be_visible()
    assert 'record=' not in page.url and 'search=Research' in page.url
    row.get_by_role('button',name='Edit',exact=True).click()
    expect(page.locator('input#title')).to_have_value('Research draft')
    page.emulate_media(color_scheme='dark')
    page.set_viewport_size(dict(width=390,height=900))
    expect(page.locator('.ant-app.dark')).to_be_visible()
    page.locator('input#title').fill('Research saved')
    def save_as(label):
        page.locator('.editor-actions .ant-dropdown-trigger').click()
        page.get_by_text(label,exact=True).click()
    page.locator('#tag_ids').scroll_into_view_if_needed()
    page.screenshot(path=out/'editor-dark-390.png',animations='disabled')
    expect(save).to_be_in_viewport(ratio=1)
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    with page.expect_navigation():
        save_as('Save and keep editing')
    expect(page.locator('input#title')).to_have_value('Research saved')
    assert api.call(path)['data']['revision']==5
    expect(page.locator('#references_1_title')).to_have_value('Handbook')
    page.locator('input#title').fill('Research final')
    save_as('Save and add another')
    page.wait_for_url('**edit=new*')
    expect(page.locator('input#title')).to_have_value('')
    expect(page.locator('#references_1_title')).to_have_count(0)
    assert 'search=Research' in page.url
    assert api.call(path)['data']['revision']==6
    page.locator('input#title').fill('Research followup')
    page.locator('textarea:visible').first.fill('Second draft')
    save_as('Save and keep editing')
    page.wait_for_url(lambda url: 'edit=' in url and 'edit=new' not in url)
    expect(page.locator('input#title')).to_have_value('Research followup')
    page.locator('.editor-actions').get_by_text('Records',exact=True).click()
    expect(page.get_by_role('row').filter(has_text='Research followup')).to_be_visible()
    assert 'search=Research' in page.url and 'edit=' not in page.url
    page.set_viewport_size(dict(width=1280,height=900))
    row=page.get_by_role('row').filter(has_text='Research followup')
    row.get_by_role('button',name='Move to trash').click()
    page.locator('.ant-popconfirm:visible .ant-btn-primary').click()
    expect(row).to_have_count(0)
    page.get_by_role('button',name='Trash',exact=True).click()
    row.get_by_role('button',name='Delete permanently').click()
    expect(page.get_by_text('The record and its details cannot be recovered.')).to_be_visible()
    with page.expect_response('**/force') as result:
        page.locator('.ant-popconfirm:visible .ant-btn-primary').click()
    assert result.value.status==200
    expect(row).to_have_count(0)
    assert not api.call('blog-articles/trash?search=followup')['data']
    print('Permanent delete with explicit confirmation PASS',flush=True)
    page.goto(base+'/blog-tags?locale=en')
    page.get_by_role('button', name='Create', exact=True).click()
    name=dialog.locator('input#name')
    name.fill('Drawer tag')
    dialog.locator('.drawer-actions .ant-dropdown-trigger').click()
    page.get_by_text('Save and keep editing',exact=True).click()
    expect(dialog.get_by_text('Edit',exact=True)).to_be_visible()
    expect(name).to_have_value('Drawer tag')
    name.fill('Renamed tag')
    dialog.locator('.drawer-actions .ant-dropdown-trigger').click()
    page.get_by_text('Save and add another',exact=True).click()
    expect(dialog.get_by_text('Create',exact=True)).to_be_visible()
    expect(name).to_have_value('')
    renamed,=api.call('blog-tags?search=Renamed')['data']
    assert renamed['revision']==2
    page.keyboard.press('Escape')
    expect(dialog).not_to_be_visible()
    page.goto(base+'/blog-articles?locale=en&edit='+key)
    expect(page.locator('#references_1_title')).to_have_value('Handbook')
    restore=page.locator('.editor-actions').get_by_role('button',name='Restore draft',exact=True)
    expect(restore).to_be_enabled()
    expect(restore.locator('.anticon-history')).to_have_count(1)
    page.locator('#title').fill('Unsaved draft')
    expect(restore).to_be_disabled()
    api.call(path,'PATCH',dict(title='Published by peer',versions={key:6}))
    with page.expect_response('**/'+path) as stale:
        save_as('Save and add another')
    assert stale.value.status==409
    expect(page.locator('input#title')).to_have_value('Unsaved draft')
    expect(page.locator('#references_1_title')).to_have_value('Handbook')
    assert api.call(path)['data']['title']=='Published by peer'
    page.on('dialog',lambda dialog:dialog.accept())
    # 单独编辑另一条草稿，避免改变多客户端场景的版本。
    draft=api.call('blog-articles','POST',dict(title='First version',summary='Original',content='Body'),201)['data']['id']
    link='blog-articles/'+str(draft)
    api.call(link,'PATCH',dict(title='Next version',summary='Edited',versions={str(draft):1},
                               references=[dict(kind='book',title='Later addition')]))
    page.goto(base+'/blog-articles?locale=en&edit='+str(draft))
    expect(page.locator('input#title')).to_have_value('Next version')
    restore.click()
    expect(dialog).to_contain_text('The category, tags and references stay unchanged.')
    page.keyboard.press('Escape')
    expect(dialog).not_to_be_visible()
    restore.click()
    dialog.locator('#source_revision').fill('1')
    page.keyboard.press('Escape')
    confirmation=page.locator('.ant-modal-confirm:visible')
    expect(confirmation).to_contain_text('Discard unsaved changes?')
    confirmation.get_by_role('button',name='Cancel').click()
    expect(page.locator('.ant-modal-confirm')).to_have_count(0)
    expect(confirmation).not_to_be_visible()
    expect(dialog.locator('#source_revision')).to_have_value('1')
    page.keyboard.press('Escape')
    confirmation.locator('.ant-btn-primary').click()
    expect(page.locator('.ant-modal-confirm')).to_have_count(0)
    expect(dialog).not_to_be_visible()
    assert api.call(link)['data']['revision']==2
    restore.click()
    dialog.locator('#source_revision').fill('1')
    with page.expect_response('**/actions/restore') as restored:
        dialog.locator('button[type=submit]').click()
    assert restored.value.status==200
    page.wait_for_url(lambda url:'edit=' not in url)
    result=api.call(link)['data']
    assert (result['title'],result['summary'],result['revision'])==('First version','Original',3)
    assert result['references'][0]['title']=='Later addition'
    print('Edit action confirmation, cancel, pristine guard and revision restore PASS',flush=True)
    page.goto(base+'/forum-topics?locale=en&edit=new')
    expect(basics.locator('.ant-divider')).to_be_visible()
    expect(basics.get_by_text('Topic details',exact=True)).to_be_visible()
    expect(basics.locator('#kind')).to_have_count(1)
    basics.locator('#title').fill('Responsive topic')
    basics.locator('.ant-select').click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Discussion').click()
    page.locator('textarea:visible').first.fill('Hello from topic editor')
    with page.expect_response('**/forum-topics') as created_topic:
        save.click()
    assert created_topic.value.status==201
    # 保存成功会立即导航，另用已登录的客户端检索并核对唯一的新记录。
    matches=api.call('forum-topics?search=Responsive')['data']
    assert len(matches)==1,matches
    topic=api.call('forum-topics/'+str(matches[0]['id']))['data']
    assert topic['author']=='Fixture' and 'author_id' not in topic
    assert topic['content']=='Hello from topic editor'
    assert topic['kind']=='discussion' and topic['title']=='Responsive topic'
    print('Grouped fields, responsive columns, keyboard toggle and forum save PASS',flush=True)
    if external:
        external(key,topic['id'])
        page.goto(base+'/blog-articles?locale=en&record='+key)
        expect(dialog).to_contain_text('Remote article')
        for text in ['Manuals','Reviews','Remote handbook']:
            expect(dialog).to_contain_text(text)
        expect(dialog.locator('.child-records tbody tr')).to_have_count(1)
        page.goto(base+'/forum-topics?locale=en&edit='+str(topic['id']))
        expect(page.locator('#title')).to_have_value('Remote topic')
        expect(basics.locator('.ant-select')).to_contain_text('Question')
        expect(page.locator('textarea:visible').first).to_have_value('Reply from external editor')
        print('Browser create, independent API edit and browser read-back PASS',flush=True)
    # 远程分类树和标签搜索共用授权候选。恢复地址时按编号重新取得标签。
    linked=api.call('blog-articles','POST',dict(title='Filtered record',content='Draft',category_id=category,tag_ids=[tags[15]]),201)['data']['id']
    page.goto(base+'/blog-articles?locale=en')
    form=page.locator('.ant-pro-table-search')
    choices=form.locator('.relation-lookup')
    expect(choices).to_have_count(2)
    choices.first.locator('input').click()
    expand('Library')
    expand('Guides')
    page.locator('.ant-select-item-option:visible').filter(has_text='Reading').click()
    choices.last.locator('input').click()
    choices.last.locator('input').fill('Label 15')
    page.locator('.ant-select-item-option:visible').filter(has_text='Label 15').click()
    form.locator('input[id$="searchTerm"]').press('Enter')
    rows=page.locator('tr[data-row-key]')
    expect(rows).to_have_count(1)
    expect(rows.first).to_have_attribute('data-row-key',str(linked))
    params=urllib.parse.parse_qs(urllib.parse.urlparse(page.url).query)
    assert params['related[tag_ids]']==[str(tags[15])] and params['related[category_id]']==[str(category)]
    page.reload()
    expect(choices.first).to_contain_text('Reading')
    expect(choices.last).to_contain_text('Label 15')
    expect(rows).to_have_count(1)
    print('Relation filters, nested tree search and restored labels PASS',flush=True)
    # 标题和摘要同时命中时也只显示一行，刷新保留关键词。
    for title,summary in [('Only title probe','Another'),('Second match','title probe'),('Third title probe','title probe')]:
        api.call('blog-articles','POST',dict(title=title,summary=summary,content='Draft'),201)
    page.goto(base+'/blog-articles?locale=en&search=title%20probe')
    for attempt in range(2):
        rows=page.locator('tr[data-row-key]')
        expect(rows).to_have_count(3)
        expect(rows.filter(has_text='Second match')).to_have_count(1)
        expect(page.locator('.ant-pro-table-search input[id$="searchTerm"]')).to_have_value('title probe')
        if attempt == 0:
            page.reload()
    title_term=page.locator('input[id$="match[title]"]')
    summary_term=page.locator('input[id$="match[summary]"]')
    expect(title_term).to_be_visible()
    title_term.fill('third')
    summary_term.fill('probe')
    summary_term.press('Enter')
    expect(rows).to_have_count(1)
    expect(rows.first).to_contain_text('Third title probe')
    page.reload()
    expect(title_term).to_have_value('third')
    expect(summary_term).to_have_value('probe')
    expect(rows).to_have_count(1)
    mode=page.locator('input[id$="match-mode"]')
    mode.click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Match any').click()
    summary_term.press('Enter')
    expect(rows).to_have_count(2)
    expect(rows.filter(has_text='Second match')).to_have_count(1)
    assert 'match_mode=any' in page.url
    presets=page.get_by_role('button',name='Saved filters',exact=True)
    presets.click()
    drawer=page.locator('.saved-filters:visible')
    drawer.get_by_role('textbox').fill('Either keyword')
    drawer.get_by_role('button',name='Save',exact=True).click()
    expect(drawer.get_by_role('link',name='Either keyword')).to_be_visible()
    page.goto(base+'/blog-articles?locale=en&search=title%20probe')
    expect(rows).to_have_count(3)
    presets.click()
    drawer.get_by_role('link',name='Either keyword').click()
    expect(rows).to_have_count(2)
    page.reload()
    expect(rows).to_have_count(2)
    expect(page.locator('.ant-form-item').filter(has=mode)).to_contain_text('Match any')
    mode.click()
    page.locator('.ant-select-item-option:visible').filter(has_text='Match all').click()
    summary_term.press('Enter')
    expect(rows).to_have_count(1)
    assert 'match_mode=' not in page.url
    print('Column all / any, URL reload and return to intersection PASS',flush=True)
    title_term.clear()
    summary_term.clear()
    summary_term.press('Enter')
    expect(rows).to_have_count(3)
    print('Individual title and summary with global keyword, reload and clear PASS',flush=True)
    widths(page)
    expect(rows).to_have_count(3)
    key=rows.filter(has_text='Second match').get_attribute('data-row-key')
    low=page.locator('input[id$="min[id]"]')
    high=page.locator('input[id$="max[id]"]')
    expect(page.locator('.ant-pro-table-search')).to_contain_text('Title / Summary')
    low.fill(str(int(key)+1))
    high.fill(key)
    requested=[]
    page.on('request',lambda r:requested.append(r.url) if '/api/admin/v1/blog-articles?' in r.url else None)
    high.press('Enter')
    expect(page.locator('.ant-pro-table-search .ant-form-item-explain-error').first).to_be_visible()
    expect(rows).to_have_count(3)
    page.get_by_role('button',name='Query',exact=True).click()
    expect(page.locator('.ant-pro-table-search')).to_contain_text(f'{int(key)+1} > {key}')
    low.fill('-9223372036854775809')
    low.press('Enter')
    expect(page.locator('.ant-pro-table-search')).to_contain_text('9223372036854775807')
    assert not requested, requested
    low.fill(key)
    low.press('Enter')
    expect(rows).to_have_count(1)
    expect(rows).to_contain_text('Second match')
    page.reload()
    expect(rows).to_have_count(1)
    expect(low).to_have_value(key)
    expect(high).to_have_value(key)
    high.fill('9223372036854775807')
    high.press('Enter')
    expect(rows).to_have_count(2)
    presets=page.get_by_role('button',name='Saved filters',exact=True)
    presets.click()
    drawer=page.locator('.saved-filters:visible')
    drawer.get_by_role('textbox').fill('Large IDs')
    drawer.get_by_role('button',name='Save',exact=True).click()
    expect(drawer.get_by_role('link',name='Large IDs')).to_be_visible()
    page.goto(base+'/blog-articles?locale=en&search=title%20probe')
    expect(rows).to_have_count(3)
    presets.click()
    drawer.get_by_role('link',name='Large IDs').click()
    expect(rows).to_have_count(2)
    expect(low).to_have_value(key)
    expect(high).to_have_value('9223372036854775807')
    inline_edit(page,base,api)
    child_pages(page,base,api,out)
    print('Title and summary search, de-duplication, range validation and refresh PASS',flush=True)
    print('Drawer re-edit, clean next form and stale input retention PASS',flush=True)
    print('Detail deep link, refresh, dark mode, save and continue PASS',flush=True)
    print('Remote selects, nested errors, create, reorder, stable IDs, four widths and detail PASS',flush=True)


def model_editor(page, port, api, external):
    base = f'http://localhost:{port}/admin/cms-models'
    page.set_viewport_size(dict(width=390, height=900))
    page.goto(base + '?locale=en&edit=new')
    page.locator('#handle').fill('news')
    page.locator('#title').fill('News')
    table = page.locator('[data-child=attributes]')
    for i, (key, label) in enumerate([('id', 'Text'), ('weight', 'Integer'), ('starts', 'Date and time')]):
        if i == 1:
            # 在子行挂载时立即切到第二个输入框，下一帧的默认聚焦不能覆盖用户选择。
            page.evaluate("""() => {
                const observer = new MutationObserver(() => {
                    const label = document.querySelector('#attributes_1_label')
                    if (label) {
                        observer.disconnect()
                        label.focus()
                    }
                })
                observer.observe(document.body, {childList:true, subtree:true})
            }""")
        table.get_by_role('button', name='Add row').click()
        if i == 1:
            page.evaluate('() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))')
            expect(page.locator('#attributes_1_label')).to_be_focused()
        else:
            expect(page.locator(f'#attributes_{i}_handle')).to_be_focused()
        page.locator(f'#attributes_{i}_handle').fill(key)
        page.locator(f'#attributes_{i}_label').fill(key.title())
        table.locator('.child-row').nth(i).get_by_text(label, exact=True).click()
    save = page.locator('.editor-actions button[type=submit]')
    with page.expect_response('**/cms-models') as bad:
        save.click()
    assert bad.value.status == 422
    assert bad.value.request.headers['accept-language'] == 'en'
    field_error = bad.value.json()['errors']['attributes.0.handle'][0]
    assert 'Reserved' in field_error
    expect(table.get_by_text(field_error, exact=True).first).to_be_visible()
    page.locator('#attributes_0_handle').fill('title')
    with page.expect_response('**/cms-models') as created:
        save.click()
    assert created.value.status == 201
    page.wait_for_url(lambda url: 'edit=' not in url)
    item, = api.call('cms-models?search=news')['data']
    record = item['id']
    if external:
        external(record)
    page.goto(base + f'?locale=en&edit={record}')
    expect(page.locator('#title')).to_have_value('Newsroom' if external else 'News')
    expect(page.locator('#attributes_0_handle')).to_have_value('starts' if external else 'title')
    if external:
        expect(page.locator('#attributes_1_label')).to_have_value('Headline')
        expect(page.locator('#attributes_3_handle')).to_have_value('source')
    print('CMS nested field errors and persisted model editor PASS', flush=True)


def model_client(binary, root, env, client, record):
    from typescript import verify
    with replica(binary, root, env) as port:
        spec = subprocess.check_output([binary, 'artisan', 'admin:openapi'], cwd=root, env=env)
        verify(client, port, spec, 'cms_client.mts', record)


def run(binary, linked_summary=False, api_binary=None, driver='sqlite', conditional=False, cms=False):
    out=Path.cwd()/'target/tmp/admin-relations'
    out.mkdir(exist_ok=True,parents=True)
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as tmp:
        host=install(Path(tmp)/'site',driver)
        check(binary,host,['admin','blog','forum'] + (['cms'] if cms else []),{})
        root,env,_,_=host
        external=None
        if api_binary:
            client=Path(os.environ['ADMIN_CLIENT_DIR']).resolve()
            assert client.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']).resolve().parents[1])
            external=partial(exchange,api_binary,root,env,client)
        with replica(binary,root,env) as port, sync_playwright() as playwright:
            browser=playwright.chromium.launch()
            page=browser.new_page(locale='en-US')
            try:
                api = Client(port, 'admin', '/api')
                editor(page,port,api,out,linked_summary,external,conditional)
                if cms:
                    consume = partial(model_client, api_binary, root, env, client) if api_binary else None
                    model_editor(page, port, api, consume)
            except Exception:
                page.screenshot(path=out/'failure.png',animations='disabled')
                raise
            finally:
                browser.close()


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary',type=Path)
    variant=parser.add_mutually_exclusive_group()
    variant.add_argument('--linked-summary',action='store_true')
    variant.add_argument('--conditional-summary',action='store_true')
    parser.add_argument('--cms', action='store_true')
    parser.add_argument('--api-binary',type=Path)
    parser.add_argument('--driver',choices=['sqlite','mysql','pgsql'],default='sqlite')
    args=parser.parse_args()
    run(args.binary.resolve(),args.linked_summary,args.api_binary.resolve() if args.api_binary else None,args.driver,args.conditional_summary,args.cms)
