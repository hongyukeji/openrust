"""仅在隔离源码用 --prepare 增加测试列。构建后传入制品和数据库驱动验证完整联动。"""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright, expect

from admin_modes import install, check
from admin_databases import replica, Client, exported_grid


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
    sub(p,'RANGE_FILTERS: &\'static [&\'static str] = &["id"]','RANGE_FILTERS: &\'static [&\'static str] = &["visited_on","id"]')
    sub(p,'&["title", "summary"]).columns(2)','&["title", "priority", "pieces", "summary"]).columns(2)')
    sub(p,'Field::new("summary", "摘要").writable("nullable|string|max:500"),','''Field::new("priority", "加急").checkbox().writable("sometimes|boolean:strict"),
        Field::new("cost","费用").money("CNY",2).writable("nullable"),
        Field::new("weight","重量").decimal(5).writable("nullable"),
        Field::new("visited_on","访问日").kind(FieldType::Date).writable("nullable"),
        Field::new("alert_time","提醒时刻").kind(FieldType::Time).writable("nullable"),
        Field::new("pieces", "件数").kind(FieldType::Integer).writable("sometimes|integer:strict"),
        Field::new("summary", "摘要").only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string|max:500"),''')
    sub(p,'Field::new("url",','''Field::new("verified","已核对").checkbox().writable("required|boolean:strict"),
            Field::new("progress","进度").percent(2).writable("nullable"),
            Field::new("verified_at","核对时间").kind(FieldType::UtcDateTime).writable("nullable"),
            Field::new("proof","依据").only_when_required().writable("nullable|required_if:verified,true|string|max:60"),
            Field::new("url",''')
    p=next(Path('modules/blog/database/migrations').glob('*_create_blog_articles.rs'))
    sub(p,'table.string("title", 160);','''table.string("title", 160);
                    table.string("cost",64).nullable();
                    table.string("weight",64).nullable();
                    table.string("visited_on",10).nullable();
                    table.string("alert_time",8).nullable();
                    table.boolean("priority").default(false);
                    table.big_integer("pieces").default(1_i64);''')
    p=next(Path('modules/blog/database/migrations').glob('*_create_blog_references.rs'))
    sub(p,'table.id();','''table.id();
                    table.string("progress",16).nullable();
                    table.string("verified_at",20).nullable();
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
    spec=json.loads(subprocess.check_output([binary,'artisan','admin:openapi'],cwd=root,env=env))
    form=spec['paths']['/blog-articles']['post']['requestBody']['content']['application/json']['schema']['properties']
    assert form['visited_on']['format']=='date'
    cost=form['cost']
    assert cost['x-currency']=='CNY' and cost['x-decimal-places']==2 and 'string' in cost['type']
    assert form['weight']['x-decimal-places']==5
    assert form['references']['items']['properties']['progress']['x-percent']=={'minimum':0,'maximum':100}
    clock=form['alert_time']['pattern']
    assert re.fullmatch(clock,'23:59:59') and not re.fullmatch(clock,'24:00:00')
    instant=form['references']['items']['properties']['verified_at']
    assert instant['format']=='date-time' and re.fullmatch(instant['pattern'],'2024-02-29T23:59:59Z')
    assert not re.fullmatch(instant['pattern'],'2024-02-29T23:59:59+00:00')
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
        for field, value in [('visited_on','2025-02-29'),('visited_on','2024-2-9'),
                             ('alert_time','24:00:00'),('alert_time','10:00'),('alert_time',7200)]:
            update(422, **{field:value})
        for invalid in ['2024-02-29T09:10:00','2024-02-29T09:10:00+01:00',
                        '2024-02-29T09:10:00.010Z','2025-02-29T09:10:00Z']:
            update(422,references=[dict(ref,proof='test',verified_at=invalid)])
        for amount in ['12.345','12','1e3','12.5',123,0.5]:
            update(422,cost=amount)
        for percent in ['100.01','-0.01','50',90]:
            update(422,references=[dict(ref,proof='test',progress=percent)])
        assert item()['revision']==1
        update(200,references=[dict(ref,proof='test',progress='0.00')])
        assert item()['references'][0]['progress']=='0.00'
        update(422,priority=False)
        update(422,summary=None)
        update(200,pieces=10)
        update(200,priority=False)
        update(422,pieces=1)
        update(200,pieces=1,summary=None)
        assert item()['priority'] is False and item()['summary'] is None
        print('Parent and child typed validation and locked state PASS',flush=True)
        browser=pw.chromium.launch()
        zone={'sqlite':'America/New_York','mysql':'Asia/Shanghai','pgsql':'Pacific/Auckland'}[sys.argv[2]]
        page=browser.new_page(locale='en-US',timezone_id=zone,viewport=dict(width=390,height=844))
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
            page.locator('#visited_on').fill('2024-02-29')
            page.locator('#alert_time').fill('08:45')
            amount='900719925474099312345.60'
            page.locator('#cost').fill(amount)
            page.locator('#weight').fill('-0.12340')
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
            page.locator('#references_0_progress').fill('100.00')
            # 纽约夏令时跳过本地 02:30，这个值在 UTC 中仍然合法。
            when=page.locator('#references_0_verified_at')
            when.fill('2024-03-10T02:30:05')
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
            expect(page.get_by_text('UTC',exact=True)).to_be_visible()
            with page.expect_response('**/blog-articles') as response:
                page.locator('.editor-actions button[type=submit]').click()
            assert response.value.status==201, response.value.status
            draft,=api.call('blog-articles?search=browser')['data']
            key=draft['id']
            path=f'{resource}/{key}'
            created=item()
            assert created['references'][0]['proof']=='Review' and created['summary']=='memo'
            assert created['references'][0]['verified_at']=='2024-03-10T02:30:05Z'
            assert created['cost']==amount and created['weight']=='-0.12340'
            assert created['references'][0]['progress']=='100.00'
            assert created['visited_on']=='2024-02-29' and created['alert_time']=='08:45:00'
            page.wait_for_url(lambda url: 'edit=' not in url)
            for query in ['min[visited_on]=2024-02-30','max[visited_on]=0000-01-01',
                          'min[visited_on]=2024-03-01&max[visited_on]=2024-02-29']:
                api.call(resource+'?'+query,expected=422)
            page.goto(base+'/blog-articles?locale=en')
            exact='?min[visited_on]=2024-02-29&max[visited_on]=2024-02-29'
            exported=exported_grid(api,resource,exact)
            assert 'Typed browser' in exported and amount in exported and '-0.12340' in exported
            assert 'Typed browser' not in exported_grid(api,resource,'?min[visited_on]=2024-03-01')
            page.set_viewport_size(dict(width=1440,height=900))
            low=page.locator('input[id$="min[visited_on]"]')
            high=page.locator('input[id$="max[visited_on]"]')
            rows=page.locator('tr[data-row-key]')
            expect(rows.filter(has_text='Typed browser')).to_have_count(1)
            submit=page.get_by_role('button',name='Query',exact=True)
            expect(submit).to_have_attribute('aria-busy','false')
            expect(submit).to_be_enabled()
            low.fill('2024-03-01')
            high.fill('2024-02-29')
            submit.click()
            expect(page.locator('.ant-pro-table-search')).to_contain_text('2024-03-01 > 2024-02-29')
            low.fill('2024-02-29')
            submit.click()
            expect(rows).to_have_count(1)
            expect(rows.first).to_contain_text('Typed browser')
            expect(rows.first).to_contain_text(amount+' CNY')
            page.reload()
            expect(low).to_have_value('2024-02-29')
            expect(high).to_have_value('2024-02-29')
            expect(rows).to_have_count(1)
            page.set_viewport_size(dict(width=390,height=844))
            page.goto(base+f'/blog-articles?locale=en&edit={key}')
            expect(page.locator('#references_0_verified')).to_be_checked()
            expect(page.locator('#cost')).to_have_value(amount)
            expect(page.locator('#references_0_progress')).to_have_value('100.00')
            page.locator('#cost').clear()
            expect(page.locator('#visited_on')).to_have_value('2024-02-29')
            expect(page.locator('#alert_time')).to_have_value('08:45:00')
            expect(when).to_have_value('2024-03-10T02:30:05')
            page.locator('#visited_on').clear()
            page.locator('#alert_time').fill('00:00:01')
            when.fill('2024-11-03T01:30')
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
            assert row['cost'] is None and row['weight']=='-0.12340'
            assert row['references'][0]['progress']=='100.00'
            assert row['visited_on'] is None and row['alert_time']=='00:00:01'
            assert row['references'][0]['verified_at']=='2024-11-03T01:30:00Z'
            print('Mobile UI typed form and calendar, clock and UTC roundtrip PASS',zone,flush=True)
        except Exception:
            page.screenshot(path=Path.cwd()/'target/tmp/admin-typed-failure.png')
            raise
        finally:
            browser.close()
