"""仅在隔离源码用 --prepare 增加测试列。构建后传入制品和数据库驱动验证完整联动。"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import json
import os
import re
import subprocess
from datetime import datetime
import tempfile

from playwright.sync_api import sync_playwright, expect

from modes import install, check
from databases import replica, Client, exported_grid


def prepare():
    root = Path.cwd().resolve()
    if (root / '.git').exists() or not any(
        parent.name == 'tmp' and parent.parent.name == 'target'
        and (parent.parent.parent / 'tests/tooling/build_guard.py').is_file()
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
    # 编译文档原例，避免页面示例和包的公开接口偏离。
    example=(root/'docs/zh-Hans/packages/admin.md').read_text().split('{#tool-forms}',1)[1]
    snippet=example.split('```rust',1)[1].split('```',1)[0]
    sub(p, 'pub(super) struct Articles;', 'pub(super) struct Articles;\nmod tool_fixture {\n'+snippet+'\n}\n')
    sub(p,'    fn grid()', """    fn display(field:&Field,value:&Value)->Option<String>{
        match field.name {
            "pieces"=>Some(format!("<b>Units {value}</b>")),
            "citizen"=>Some("Restricted".into()),
            _=>None
        }
    }
    fn grid()""")
    sub(p,'RANGE_FILTERS: &\'static [&\'static str] = &["id"]','RANGE_FILTERS: &\'static [&\'static str] = &["visited_on","id"]')
    sub(p,'&["title", "summary"]).columns(2)','&["title", "priority", "pieces", "summary"]).columns(2)')
    sub(p,'&["category_id", "tag_ids"]','&["category_id","sub_id","tag_ids"]')
    sub(p,'        openrust_admin::RelationSelect::new::<super::tags::Tags>(', """        openrust_admin::RelationSelect::new::<super::categories::Categories>(
            "sub_id","下级分类","name",openrust_admin::Link::BelongsTo,
        ).depends_on("category_id","parent_id"),
        openrust_admin::RelationSelect::new::<super::tags::Tags>(""")
    sub(p,'&["title"];','&["title","priority"];')
    sub(p,'    const ACTIONS:', """    const QUEUED_ACTIONS: &'static [&'static str]=&["annotate"];
    const ACTIONS:""")
    sub(p,'        name: "restore",',"""        name:"annotate",
        label:"Annotate",
        fields:&[Field::new("note","Note").writable("required|string|max:60")],
        handle:|query,input|Box::pin(async move{
            if input.values["note"].as_str().and_then(|s|s.parse::<i64>().ok())==Some(input.id){return Err(openrust::abort(422).into())}
            let note=input.values["note"].as_str().ok_or_else(||openrust::abort(422))?;
            query.update(Values::new().set("summary",note.to_owned())).await?;
            Ok(())
        }),
    },Action{
        name: "restore",""")
    sub(p,"    const EDIT_ACTIONS:", """    const BULK_ACTIONS: &'static [&'static str] = &["restore","annotate"];
    const EDIT_ACTIONS:""")
    sub(p,'fields: &[Field::new("source_revision",','''fields: &[
            Field::new("notify","通知").checkbox().writable("required|boolean:strict"),
            Field::new("reason","说明").only_when_required().writable("nullable|required_if:notify,true|string|max:120"),
            Field::new("channel","渠道").radio().writable("required|string")
                .options(&[("local","站内"),("mail","邮件")]).initial_option("local"),
            Field::new("source_revision",''')
    sub(p,'Field::new("summary", "摘要").writable("nullable|string|max:500"),','''Field::new("priority", "加急").checkbox().writable("sometimes|boolean:strict"),
        Field::new("weighting","权重").slider(-10,10).writable("nullable"),
        Field::new("keywords","关键词").tags(2).writable("nullable"),
        Field::new("instructions","步骤").repeater(2).writable("nullable"),
        Field::new("attributes","属性").key_value(2).writable("nullable"),
        Field::new("formats","父格式").transfer(2,&[("pdf","PDF"),("epub","EPUB"),("txt","TXT")]).writable("required"),
        Field::new("glyph","图标").options(&[("roles","用户角色"),("settings","系统设置"),("articles","文章图标")])
            .icon_picker().writable("nullable").initial_option("roles"),
        Field::new("catalog","目录").options(&[("journal","期刊"),("book","出版物"),("art","艺术"),("design","设计")])
            .tree_select(&[("art","book"),("design","art")]).writable("nullable").initial_option("journal"),
        Field::new("origin_code","来源").hidden("backoffice"),
        Field::new("password","业务密码").password(),
        Field::new("cellphone","手机").mobile().writable("nullable"),
        Field::new("citizen","证件").id_card().writable("nullable"),
        Field::new("region_code","配送地区").options(&[("01","北区"),("0101","一街"),("02","南区"),("0202","二街")])
            .region(&[("0101","01"),("0202","02")]).writable("nullable").filterable(),
        Field::new("market","区域").options(&[("hz","杭州"),("cn","中国"),("zj","浙江")])
            .cascader(&[("hz","zj"),("zj","cn")]).writable("nullable"),
        Field::new("shade","颜色").color().writable("nullable"),
        Field::new("formatted","富文本").rich_text().writable("nullable"),
        Field::new("settings_text","附加信息").json().writable("nullable|max:3000"),
        Field::new("cost","费用").money("CNY",2).writable("nullable"),
        Field::new("weight","重量").decimal(5).writable("nullable"),
        Field::new("visited_on","访问日").kind(FieldType::Date).writable("nullable"),
        Field::new("leaving_on","离开日").kind(FieldType::Date).after_or_equal("visited_on").writable("nullable"),
        Field::new("alert_time","提醒时刻").kind(FieldType::Time).writable("nullable"),
        Field::new("alert_until","提醒截止").kind(FieldType::Time).after_or_equal("alert_time").writable("nullable"),
        Field::new("pieces", "件数").kind(FieldType::Integer).writable("sometimes|integer:strict"),
        Field::new("summary", "摘要").only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string|max:500"),''')
    sub(p,'    const EXPORT:',"""    const PROTECTED_FIELDS: &'static [&'static str] = &["cellphone","citizen","password"];
    const EXPORT:""")
    sub(p,'f.name != "content"','!matches!(f.name,"content"|"cellphone"|"citizen"|"password"|"origin_code")')
    sub(p,'Field::new("url",','''Field::new("verified","已核对").checkbox().writable("required|boolean:strict"),
            Field::new("formats","格式").multi_select(2,&[("pdf","PDF"),("epub","EPUB"),("txt","TXT")]).writable("nullable"),
            Field::new("snippet","片段").code().writable("nullable|max:2000"),
            Field::new("commendation","推荐理由").only_when_required().writable("nullable|required_if:stars,5|string|max:100"),
            Field::new("stars","评分").rating().writable("nullable"),
            Field::new("progress","进度").percent(2).writable("nullable"),
            Field::new("expires_at","到期时间").kind(FieldType::UtcDateTime).after_or_equal("verified_at").writable("nullable"),
            Field::new("from_time","开始").kind(FieldType::Time).writable("nullable"),
            Field::new("until_time","截止").kind(FieldType::Time).after_or_equal("from_time").writable("nullable"),
            Field::new("verified_at","核对时间").kind(FieldType::UtcDateTime).writable("nullable"),
            Field::new("proof","依据").only_when_required().writable("nullable|required_if:verified,true|string|max:60"),
            Field::new("url",''')
    p=next(Path('modules/blog/database/migrations').glob('*_create_blog_articles.rs'))
    sub(p,'table.string("title", 160);','''table.string("title", 160);
                    table.big_integer("weighting").nullable();
                    table.text("keywords").nullable();
                    table.text("instructions").nullable();
                    table.text("attributes").nullable();
                    table.text("formats").nullable();
                    table.string("glyph",30).nullable();
                    table.string("catalog",30).nullable();
                    table.unsigned_big_integer("sub_id").nullable();
                    table.string("origin_code",32).nullable();
                    table.string("password",255).nullable();
                    table.string("cellphone",16).nullable();
                    table.string("citizen",18).nullable();
                    table.string("region_code",30).nullable();
                    table.string("market",30).nullable();
                    table.string("shade",7).nullable();
                    table.text("formatted").nullable();
                    table.text("settings_text").nullable();
                    table.string("cost",64).nullable();
                    table.string("weight",64).nullable();
                    table.string("visited_on",10).nullable();
                    table.string("leaving_on",10).nullable();
                    table.string("alert_time",8).nullable();
                    table.string("alert_until",8).nullable();
                    table.boolean("priority").default(false);
                    table.big_integer("pieces").default(1_i64);''')
    p=next(Path('modules/blog/database/migrations').glob('*_create_blog_references.rs'))
    sub(p,'table.id();','''table.id();
                    table.text("formats").nullable();
                    table.text("snippet").nullable();
                    table.string("commendation",100).nullable();
                    table.big_integer("stars").nullable();
                    table.string("progress",16).nullable();
                    table.string("verified_at",20).nullable();
                    table.string("expires_at",20).nullable();
                    table.string("from_time",8).nullable();
                    table.string("until_time",8).nullable();
                    table.boolean("verified").default(false);
                    table.string("proof",60).nullable();''')


def dependent(binary,host):
    root,env,sql,_=host
    with replica(binary,root,env) as port, sync_playwright() as pw:
        api=Client(port,'admin','/api')
        def category(name,parent_id=0):
            return api.call('blog-categories','POST',dict(name=name,parent_id=parent_id),201)['data']['id']
        a,b=category('Library'),category('Garden')
        a1,a2,b1=category('Alpha',a),category('Beta',a),category('Basil',b)
        path='blog-articles'
        opts=path+'/options/sub_id'
        api.call(opts,expected=422)
        api.call(opts+'?source=0',expected=422)
        api.call(opts+'?source=999999',expected=404)
        api.call(opts+f'?source={a}&parent=0',expected=422)
        api.call(path+f'/options/category_id?source={a}',expected=422)
        def choices(key,query=''):
            return {v['id'] for v in api.call(opts+f'?source={key}'+query)['data']}
        assert choices(a)=={a1,a2}
        assert choices(a,'&search=B')=={a2}
        assert not choices(a,f'&id={b1}')
        assert choices(b)=={b1}
        data=dict(title='Dependent',content='Article',formats=['pdf'],sub_id=a1)
        api.call(path,'POST',data,422)
        api.call(path,'POST',dict(data,category_id=b),422)
        key=api.call(path,'POST',dict(data,category_id=a),201)['data']['id']
        endpoint=f'{path}/{key}'
        def read():
            row=api.call(endpoint)['data']
            return row['category_id'],row['sub_id'],row['revision']
        def patch(revision,expected=200,**data):
            api.call(endpoint,'PATCH',dict(data,versions={str(key):revision}),expected)
        patch(1,422,category_id=b)
        patch(1,422,category_id=None)
        patch(1,422,sub_id=b1)
        assert read()==(a,a1,1)
        patch(1,sub_id=a2)
        patch(2,category_id=b,sub_id=b1)
        assert read()==(b,b1,3)
        patch(3,category_id=None,sub_id=None)
        assert read()==(None,None,4)
        choices_row=next(item for item in api.call('schemas/'+path)['data']['selects'] if item['name']=='sub_id')
        assert choices_row['depends_on']=='category_id' and not choices_row['tree']
        print('Dependent options, scoped search and locked one-sided PATCH PASS',flush=True)
        browser=pw.chromium.launch()
        try:
            page=browser.new_page(locale='en-US',viewport=dict(width=390,height=844))
            page.set_default_timeout(7000)
            base=f'http://localhost:{port}/admin'
            page.goto(base+'?locale=en')
            page.locator('[autocomplete=username]').fill('admin@example.test')
            page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            page.keyboard.press('Enter')
            expect(page.locator('.last-login a').first).to_be_visible()
            page.goto(base+f'/blog-articles?locale=en&edit={key}')
            child=page.locator('#sub_id')
            expect(child).to_be_disabled()
            def choose(field,name):
                page.locator('#'+field).click()
                page.locator('.ant-select-item-option:visible').filter(has_text=name).click()
            choose('category_id','Library')
            expect(child).to_be_enabled()
            choose('sub_id','Alpha')
            box=page.locator('.relation-lookup:has(#sub_id)')
            expect(box).to_contain_text('Alpha')
            choose('category_id','Garden')
            expect(box).not_to_contain_text('Alpha')
            with page.expect_response(lambda r:f'options/sub_id?' in r.url and f'source={b}' in r.url) as candidates:
                choose('sub_id','Basil')
            assert [item['id'] for item in candidates.value.json()['data']]==[b1]
            with page.expect_response('**/'+endpoint) as result:
                page.locator('.editor-actions button[type=submit]').click()
            assert result.value.status==200,result.value.text()
            assert read()==(b,b1,5)
            print('Mobile dependent selection, reset, reload and save PASS',flush=True)
        finally:
            browser.close()


def check_tool(binary,host,spec):
    root,env,sql,_=host
    path='pages/estimate/submit'
    schema='schemas/estimate'
    op=spec['paths']['/'+path]['post']
    permissions=['admin.pages.estimate.'+action for action in ('view','submit')]
    assert op['x-required-abilities']==permissions
    form=op['requestBody']['content']['application/json']['schema']
    assert form['required']==['units'] and form['properties']['units']['type']=='integer'
    role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    with replica(binary,root,env) as port, sync_playwright() as pw:
        api=Client(port,'admin','/api')
        if '--typescript' in sys.argv:
            from typescript import verify
            verify(Path(os.environ['ADMIN_CLIENT_DIR']),port,json.dumps(spec).encode(),'tool_client.mts')
        assert api.call(schema)['data']['tool']['form']==form
        for bad in [{},{'units':0},{'units':100},{'units':2,'actor_id':1}]:
            api.call(path,'POST',bad,422)
        result=api.call(path,'POST',dict(units=100,note='estimate'))['data']
        assert result==[dict(type='statistic',title='预计用量',value='500')],result
        browser=pw.chromium.launch()
        try:
            page=browser.new_page(locale='en-US',viewport=dict(width=390,height=844))
            base=f'http://localhost:{port}/admin'
            page.goto(base+'?locale=en')
            page.locator('[autocomplete=username]').fill('admin@example.test')
            page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            page.keyboard.press('Enter')
            expect(page.locator('.last-login a').first).to_be_visible()
            page.goto(base+'/estimate?locale=en')
            units=page.locator('#tool_units')
            note=page.locator('#tool_note')
            submit=page.locator('form#tool button[type=submit]')
            units.fill('100')
            submit.click()
            expect(page.locator('.ant-form-item-explain-error').first).to_be_visible()
            note.fill('preserved')
            units.fill('101')
            with page.expect_response('**/'+path) as rejected:
                submit.click()
            assert rejected.value.status==422
            expect(note).to_have_value('preserved')
            units.fill('12')
            submit.click()
            expect(page.locator('[role=status]').filter(has_text='预计用量')).to_contain_text('60')
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth+1')
            for permission in reversed(permissions):
                sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{permission}'")
                try:
                    api.call(path,'POST',dict(units=2),403)
                    if permission.endswith('.submit'):
                        assert 'tool' not in api.call(schema)['data']
                        with page.expect_response('**/'+path) as rejected:
                            submit.click()
                        assert rejected.value.status==403
                        expect(note).to_have_value('preserved')
                        expect(page.get_by_text('预计用量')).to_have_count(0)
                    else:
                        api.call(schema,expected=403)
                finally:
                    sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{permission}')")
        finally:
            browser.close()
        assert api.call(path,'POST',dict(units=2))['data'][0]['value']=='10'
        print('Standalone tool form, schema, validation, retry, live permissions and narrow viewport PASS',flush=True)


def batches(binary,host,kind):
    root,env,sql,_=host
    resource='blog-articles'
    target=resource+'/bulk/annotate/batches'
    def work():
        subprocess.run([binary,'artisan','queue:work',kind,'--queue=default','--stop-when-empty',
                        '--tries=1','--memory=256'],cwd=root,env=env,check=True,timeout=60)
    with replica(binary,root,env) as port:
        api=Client(port,'admin','/api')
        keys=[api.call(resource,'POST',dict(title=kind+' '+str(i),content='Batch',formats=['pdf']),201)['data']['id'] for i in (1,2)]
        def read():
            return [(r['revision'],r.get('summary')) for r in [api.call(f'{resource}/{k}')['data'] for k in keys]]
        before=read()
        payload=dict(ids=keys,note='Worker',versions={str(k):1 for k in keys})
        if kind=='sync':
            api.call(target,'POST',payload,503)
            assert read()==before
            print('Synchronous queue rejected before action PASS',flush=True)
            return
        submitted=[]
        def queue(data):
            result=api.call(target,'POST',data,202)['data']
            for key in data['ids']:
                entry=api.call(f'{resource}/{key}?blocks=1')['history'][0]
                assert entry['status']==202 and entry['action']=='annotate' and 'ids' not in entry
            assert result['status']=='pending',result
            submitted.append(result['id'])
            path=target+'/'+result['id']
            assert api.call(path)['data']==result
            return path
        api.call(target,'POST',dict(payload,versions={}),422)
        api.call(target,'POST',dict(payload,note=''),422)
        api.call(target,'POST',dict(payload,versions={str(k):2 for k in keys}),409)
        api.call(resource+'/bulk/restore/batches','POST',payload,404)
        path=queue(payload)
        assert read()==before
        role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
        sql(f"INSERT INTO users(name,email,password) SELECT 'Peer','peer-{kind}@example.test',password FROM users WHERE id=1")
        other=int(sql(f"SELECT id FROM users WHERE email='peer-{kind}@example.test'")[0])
        sql(f"INSERT INTO admin_role_users(role_id,user_id) VALUES({role},{other})")
        peer=Client(port,'peer-'+kind,'/api')
        peer.call(path,expected=404)
        peer.call(target,'POST',payload,404)
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.article.annotate'")
        try:
            api.call(path,expected=403)
            work()
        finally:
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.article.annotate')")
        assert api.call(path)['data']['status']=='failed',api.call(path)
        assert read()==before
        path=queue(payload)
        sql("INSERT INTO admin_suspensions(user_id) VALUES (1)")
        try:
            work()
        finally:
            sql("DELETE FROM admin_suspensions WHERE user_id=1")
        assert api.call(path)['data']['status']=='failed' and read()==before
        path=queue(dict(payload,note=str(keys[1])))
        work()
        assert api.call(path)['data']['status']=='failed',api.call(path)
        assert read()==before
        stale=queue(payload)
        api.call(f'{resource}/{keys[1]}','PATCH',dict(title='Changed',versions={str(keys[1]):1}))
        changed=read()
        work()
        assert api.call(stale)['data']['status']=='failed',api.call(stale)
        assert read()==changed
        payload['versions'][str(keys[1])]=2
        first=queue(payload)
        duplicate=queue(payload)
        work()
        assert api.call(first)['data']['status']=='completed',api.call(first)
        assert api.call(duplicate)['data']['status']=='failed',api.call(duplicate)
        assert read()==[(2,'Worker'),(3,'Worker')],read()
        def notices():
            return [i for i in api.call('notifications')['data'] if i['id'] in submitted]
        inbox=notices()
        assert len(inbox)==len(submitted)==6,inbox
        for item in inbox:
            success=item['id']==first.rsplit('/',1)[1]
            assert item['title']==('批量操作已完成' if success else '批量操作失败'),item
            assert item['body']==item['id'] and item['unread']
            datetime.fromisoformat(item['created_at'])
        assert all(item['type']=='admin.bulk' and item['resource']==resource for item in inbox),inbox
        query='notifications?type=admin.bulk'
        dates=[item['created_at'][:10] for item in inbox]
        selected=api.call(query+f'&created_from={min(dates)}&created_through={max(dates)}')['data']
        assert all(item in selected for item in inbox)
        assert not api.call(query+'&created_through=2000-01-01')['data']
        assert not api.call('notifications?type=unregistered')['data']
        api.call(query+'&created_from=2025-02-29',expected=422)
        api.call(query+'&created_from=2026-03-01&created_through=2026-02-28',expected=422)
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.article.view_any'")
        try:
            missing=notices()
            assert len(missing)==6 and all(item['resource'] is None for item in missing),missing
            api.call(resource,expected=403)
        finally:
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.article.view_any')")
        assert not any(i['id'] in submitted for i in peer.call('notifications')['data'])
        print('Notification type and UTC bounds, destination authorization and live revocation PASS',flush=True)
        api.call('notifications/'+inbox[0]['id']+'/read','PUT',{},204)
        work()
        assert len(notices())==6 and sum(i['unread'] for i in notices())==5
        print('Persistent batch receipts, failed and successful, private and read once PASS',kind,flush=True)
        if kind=='database':
            with sync_playwright() as pw:
                browser=pw.chromium.launch()
                try:
                    page=browser.new_page(locale='en-US',viewport=dict(width=1440,height=900))
                    base=f'http://localhost:{port}/admin'
                    page.goto(base+'?locale=en')
                    page.locator('[autocomplete=username]').fill('admin@example.test')
                    page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
                    page.keyboard.press('Enter')
                    expect(page.locator('.last-login a').first).to_be_visible()
                    page.goto(base+'/blog-articles?locale=en')
                    for note,status in [(str(keys[1]),'Failed'),('Browser','Completed')]:
                        for key in keys:
                            page.locator(f'tr[data-row-key="{key}"] .ant-table-selection-column input').check()
                        page.get_by_role('button',name='Selected records').click()
                        page.get_by_role('menuitem',name='Run in background · Annotate').click()
                        page.locator('#note').fill(note)
                        with page.expect_response('**/bulk/annotate/batches') as queued:
                            page.get_by_role('dialog').locator('button[type=submit]').click()
                        assert queued.value.status==202
                        receipt=page.locator('.batch-receipt')
                        expect(receipt).to_contain_text('Pending')
                        expect(receipt).to_contain_text(queued.value.json()['data']['id'])
                        work()
                        expect(receipt).to_contain_text(status,timeout=10000)
                    assert read()==[(3,'Browser'),(4,'Browser')]
                    reference=queued.value.json()['data']['id']
                    page.reload()
                    page.locator('a[aria-label="Notifications"]').click()
                    row=page.get_by_role('row').filter(has_text=reference)
                    expect(row).to_contain_text('批量操作已完成')
                    row.get_by_role('button',name='批量操作已完成').click()
                    details=page.get_by_role('dialog')
                    expect(details).to_contain_text(reference)
                    expect(details.locator('a')).to_have_attribute('href',re.compile(r'.*/admin/blog-articles(\?.*)?$'))
                    page.keyboard.press('Escape')
                    expect(details).to_be_hidden()
                    with page.expect_response(lambda r:'notifications?' in r.url and 'type=admin.bulk' in r.url) as response:
                        page.locator('#type').fill('admin.bulk')
                        page.get_by_role('button',name='Apply filters').click()
                    assert response.value.status==200
                    expect(row).to_be_visible()
                    with page.expect_response(lambda r:r.url.endswith('/notifications?unread=1') and r.status==200):
                        page.context.set_offline(True)
                        page.wait_for_function('!navigator.onLine')
                        page.context.set_offline(False)
                    print('Browser scoped message, module link and reconnect PASS',flush=True)
                    with page.expect_response('**/notifications/read') as all_read:
                        page.get_by_role('button',name='Mark all as read').click()
                    assert all_read.value.status==204,all_read.value.text()
                    assert api.call('notifications?unread=1')['meta']['total']==0
                    assert all(not item['unread'] for item in notices())
                    print('Batch notice after reload and mark all read PASS',flush=True)
                    print('Browser batch submission, pending, failed rollback and completed PASS',flush=True)
                finally:
                    browser.close()
        if kind=='database' and sys.argv[2]=='sqlite':
            sql("CREATE TRIGGER block_notice BEFORE INSERT ON notifications BEGIN SELECT RAISE(ABORT,'notification fault'); END")
            try:
                path=queue(dict(payload,versions={str(keys[0]):3,str(keys[1]):4}))
                work()
                work()
                assert api.call(path)['data']['status']=='completed'
                assert read()==[(4,'Worker'),(5,'Worker')],read()
                assert not any(i['id']==submitted[-1] for i in notices())
            finally:
                sql('DROP TRIGGER block_notice')
            print('Notification failure never replays the action PASS',flush=True)
        print('Worker ACL, rollback, stale version, replay and completion PASS',kind,flush=True)


if sys.argv[1:] == ['--prepare']:
    prepare()
    sys.exit(0)

binary=Path(sys.argv[1])
with tempfile.TemporaryDirectory() as tmp:
    host=install(Path(tmp)/'site',sys.argv[2])
    if '--batches' in sys.argv:
        host[1]['QUEUE_CONNECTION']='database'
    check(binary,host,['admin','blog','forum'],{},extra_fields={'blog':{'formats':['pdf']}})
    root,env,sql,_=host
    spec=json.loads(subprocess.check_output([binary,'artisan','admin:openapi'],cwd=root,env=env))
    if '--dependent' in sys.argv:
        params=spec['paths']['/blog-articles/options/sub_id']['get']['parameters']
        assert any(p['name']=='source' and p['required'] and p['x-admin-depends-on']=='category_id' for p in params)
        dependent(binary,host)
        sys.exit(0)
    if '--batches' in sys.argv:
        path='/blog-articles/bulk/annotate/batches'
        assert '202' in spec['paths'][path]['post']['responses']
        assert '200' in spec['paths'][path+'/{batch}']['get']['responses']
        assert '/blog-articles/bulk/restore/batches' not in spec['paths']
        env['QUEUE_CONNECTION']='sync'
        batches(binary,host,'sync')
        env['QUEUE_CONNECTION']='database'
        batches(binary,host,'database')
        if '--redis' in sys.argv:
            from cache.redis_cache_acceptance import redis
            from urllib.parse import urlparse
            with redis() as url:
                env.update(QUEUE_CONNECTION='redis',REDIS_URL=url,REDIS_HOST='127.0.0.1',REDIS_PORT=str(urlparse(url).port),REDIS_DB='0')
                batches(binary,host,'redis')
        sys.exit(0)
    check_tool(binary,host,spec)
    form=spec['paths']['/blog-articles']['post']['requestBody']['content']['application/json']['schema']['properties']
    assert form['visited_on']['format']=='date'
    assert form['leaving_on']['x-admin-after-or-equal']=='visited_on'
    assert form['references']['items']['properties']['expires_at']['x-admin-after-or-equal']=='verified_at'
    assert '$display' not in form
    for url in ['/blog-articles','/blog-articles/{record}']:
        response=spec['paths'][url]['get']['responses']['200']['content']['application/json']['schema']['properties']['data']
        assert response.get('items',response)['properties']['$display']['readOnly']
    assert form['formatted']['x-admin-delta']==dict(maxBytes=65535,maxOps=1024,
        formats=['bold','italic','underline','strike'])
    assert form['settings_text']['contentMediaType']=='application/json'
    steps=form['instructions']
    assert steps['type']==['array','null'] and steps['maxItems']==2 and steps['uniqueItems']
    assert steps['items']==dict(type='string',minLength=1,maxLength=500)
    assert form['keywords']['type']==['array','null'] and form['keywords']['maxItems']==2
    assert form['attributes']['items']['maxItems']==2 and form['attributes']['x-admin-unique-keys']
    assert form['references']['items']['properties']['formats']['items']['enum']==['pdf','epub','txt']
    assert form['weighting']['minimum']==-10 and form['weighting']['maximum']==10
    rating=form['references']['items']['properties']['stars']
    assert rating['minimum']==1 and rating['maximum']==5 and rating['type']==['integer','null']
    assert form['formats']['items']['enum']==['pdf','epub','txt'] and form['formats']['maxItems']==2
    assert form['catalog']['x-admin-control']['tree_select']==[['art','book'],['design','art']]
    assert form['market']['x-admin-control']['cascader']==[['hz','zj'],['zj','cn']]
    assert form['glyph']['x-admin-control']=='icon_picker' and form['glyph']['enum']==['roles','settings','articles',None]
    assert form['origin_code']['const']==form['origin_code']['default']=='backoffice'
    for endpoint,ops in spec['paths'].items():
        if endpoint.startswith('/blog-articles/{') and 'patch' in ops:
            assert 'origin_code' not in ops['patch']['requestBody']['content']['application/json']['schema']['properties']
    assert form['password']['writeOnly'] and form['password']['x-admin-max-bytes']==72
    assert form['password']['x-admin-control']=='password'
    assert form['password']['x-admin-write']=='blog.article.fields.password.write'
    for name,kind in [('cellphone','mobile'),('citizen','id_card')]:
        assert form[name]['x-admin-control']==kind
        for op in ['read','write']:
            assert form[name]['x-admin-'+op]==f'blog.article.fields.{name}.{op}'
    assert form['region_code']['enum']==['0101','0202',None]
    assert form['region_code']['x-enum-labels']==['一街','二街']
    assert form['region_code']['x-admin-region-options'][0]==['01','北区']
    assert form['region_code']['x-admin-control']['region']==[['0101','01'],['0202','02']]
    assert form['market']['enum']==['hz','cn','zj',None]
    assert form['shade']['pattern']=='^#[a-fA-F0-9]{6}$'
    cost=form['cost']
    assert cost['x-currency']=='CNY' and cost['x-decimal-places']==2 and 'string' in cost['type']
    assert form['weight']['x-decimal-places']==5
    assert form['references']['items']['properties']['progress']['x-percent']=={'minimum':0,'maximum':100}
    assert form['alert_until']['x-admin-after-or-equal']=='alert_time'
    assert form['references']['items']['properties']['until_time']['x-admin-after-or-equal']=='from_time'
    clock=form['alert_time']['pattern']
    assert re.fullmatch(clock,'23:59:59') and not re.fullmatch(clock,'24:00:00')
    instant=form['references']['items']['properties']['verified_at']
    assert instant['format']=='date-time' and re.fullmatch(instant['pattern'],'2024-02-29T23:59:59Z')
    assert not re.fullmatch(instant['pattern'],'2024-02-29T23:59:59+00:00')
    with replica(binary,root,env) as port, sync_playwright() as pw:
        api=Client(port,'admin','/api')
        resource='blog-articles'
        ref=dict(kind='book',title='Intro',verified=True)
        data=dict(title='Typed',content='sample',priority=True,pieces=1,formats=['pdf'])
        for bad in ['web',None,False,['backoffice']]:
            api.call(resource,'POST',dict(data,origin_code=bad,summary='test'),422)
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
        assert item()['pieces']==1 and item()['$display']=={'pieces':'<b>Units 1</b>'}
        assert api.call(resource)['data'][0]['$display']==item()['$display']
        update(422,**{'$display':{'pieces':'bypass'}})
        assert item()['priority'] is True and item()['references'][0]['verified'] is True
        for field, value in [('visited_on','2025-02-29'),('visited_on','2024-2-9'),
                             ('alert_time','24:00:00'),('alert_time','10:00'),('alert_time',7200)]:
            update(422, **{field:value})
        for invalid in ['2024-02-29T09:10:00','2024-02-29T09:10:00+01:00',
                        '2024-02-29T09:10:00.010Z','2025-02-29T09:10:00Z']:
            update(422,references=[dict(ref,proof='test',verified_at=invalid)])
        for invalid in ['{"key":}', '[0,]', {'name':'admin'}, 100]:
            update(422,settings_text=invalid)
        update(422,references=[dict(ref,proof='test',snippet=['no'])])
        assert sql(f'SELECT origin_code FROM blog_articles WHERE id={key}')[0]=='backoffice'
        assert 'origin_code' not in item()
        update(422,origin_code='backoffice')
        update(422,origin_code='web')
        for invalid in ['',None,'short','长'*25,True,'invalid\0value']:
            update(422,password=invalid)
        for invalid in ['+123456','1234567890123456','+12-34567','１２３４５６７',1234567]:
            update(422,cellphone=invalid)
        for invalid in ['990000200002290010','99000020010229005X','99000020000229001x',1234567,'X'*18,'测'*6]:
            update(422,citizen=invalid)
        for invalid in ['01','02','0103',101,['01','0101']]:
            update(422,region_code=invalid)
        api.call(resource+'?filter[region_code]=01',expected=422)
        for bad in ['unknown', ['cn','zj','hz'], 1, {'id':'cn'}]:
            update(422,market=bad)
            update(422,catalog=bad)
            update(422,glyph=bad)
        assert item()['catalog'] is None and item()['market'] is None and item()['revision']==1
        for invalid in ['#abc','#aabbccff','1234567','#ghijkl',42]:
            update(422,shade=invalid)
        for value in [-11,11,1.5,'2',False]:
            update(422,weighting=value)
        for value in [0,6,2.5,'3',True]:
            update(422,references=[dict(ref,proof='test',stars=value)])
        update(422,references=[dict(ref,proof='test',stars=5)])
        update(422,references=[dict(ref,proof='test',stars=1,commendation='inactive')])
        for amount in ['12.345','12','1e3','12.5',123,0.5]:
            update(422,cost=amount)
        for percent in ['100.01','-0.01','50',90]:
            update(422,references=[dict(ref,proof='test',progress=percent)])
        for invalid in [['abc',' abc'],'[]',{},[None],[False],[''],['ab\tcd'],['x','x'],['a','b','c'],['测'*101]]:
            update(422,keywords=invalid)
        for invalid in ['[]',{},[None],[''],[False],['plan',' plan '],['a','b','c'],['x'*501],['a\tb']]:
            update(422,instructions=invalid)
        for invalid in [{'k':'v'},['a'],[['k','v'],['k','2']],[['a']],[['b',123]],[['k','x'*501]]]:
            update(422,attributes=invalid)
        for invalid in [['pdf','pdf'],['fake'],['txt','epub','pdf']]:
            update(422,formats=invalid)
            update(422,references=[dict(ref,proof='test',formats=invalid)])
        update(422,formats=[])
        update(422,alert_until='09:00:00')
        update(422,alert_time='23:59:59',alert_until='00:00:00')
        update(422,references=[dict(ref,proof='ok',from_time='08:00:00'),dict(ref,proof='later',until_time='09:00:00')])
        update(422,leaving_on='2024-02-29')
        update(422,visited_on='2024-03-01',leaving_on='2024-02-29')
        ref1=dict(ref,proof='test',verified_at='2024-02-29T09:00:00Z')
        update(422,references=[ref1,dict(ref1,expires_at='2024-02-29T08:59:59Z')])
        assert item()['revision']==1 and len(item()['references'])==1
        update(200,visited_on='2024-02-29',instructions=['z'*500,'a'],keywords=[' 测试 ','foo,bar'],attributes=[['__proto__','safe'],['x','']])
        assert item()['instructions']==['z'*500,'a']
        assert item()['attributes']==[['__proto__','safe'],['x',None]] and item()['keywords']==['测试','foo,bar']
        update(422,leaving_on='2024-02-28')
        update(200,leaving_on='2024-02-29')
        update(422,visited_on=None)
        update(422,visited_on='2024-03-01')
        assert item()['visited_on']==item()['leaving_on']=='2024-02-29' and item()['revision']==3
        def stored_password():
            return sql(f'SELECT password FROM blog_articles WHERE id={key}')[0]
        update(200,password='admin-session-fixture')
        hashed=stored_password()
        assert hashed and 'admin-session-fixture' not in hashed
        assert 'password' not in item() and 'password' not in api.call(resource)['data'][0]
        update(200,password='admin-session-fixture')
        assert stored_password()!=hashed
        update(200,cellphone='+12025550121',citizen='99000020000229001X')
        assert item()['citizen']=='99000020000229001X' and item()['cellphone']=='+12025550121'
        assert not {'citizen','cellphone'}.intersection(api.call(resource)['data'][0])
        for name in ('cellphone','citizen'):
            api.call(resource+f'?filter[{name}]=1234567',expected=422)
        update(200,cellphone=None,citizen=None)
        assert item()['cellphone'] is None and item()['citizen'] is None
        update(200,region_code='0101')
        assert item()['region_code']=='0101'
        assert [row['id'] for row in api.call(resource+'?filter[region_code]=0101')['data']]==[key]
        assert not api.call(resource+'?filter[region_code]=0202')['data']
        update(200,region_code=None)
        print('Region leaf codes, ancestors, filters and reset PASS',flush=True)
        update(200,alert_time='08:59:59',alert_until='09:00:00')
        update(422,alert_time='09:00:01')
        update(422,alert_time=None)
        update(422,alert_until='08:59:58')
        update(200,alert_until='08:59:59')
        assert item()['alert_time']==item()['alert_until']=='08:59:59'
        update(200,alert_time=None,alert_until=None)
        print('Clock ranges including midnight, locked patches and independent child rows PASS',flush=True)
        update(200,leaving_on=None)
        assert item()['instructions']==['z'*500,'a']
        update(200,visited_on=None,keywords=None,attributes=[],instructions=[])
        assert item()['instructions']==[]
        assert item()['keywords'] is None and item()['attributes']==[]
        print('List bounds, enum, key uniqueness and empty versus null PASS',flush=True)
        print('Date range, open end, locked single-column patches, reversed child UTC rejected PASS',flush=True)
        update(200,weighting=-10,references=[dict(ref,proof='test',progress='0.00',stars=1)])
        assert item()['weighting']==-10 and item()['references'][0]['stars']==1
        assert item()['references'][0]['progress']=='0.00'
        update(422,priority=False)
        update(422,summary=None)
        update(200,pieces=10)
        update(200,priority=False)
        update(422,pieces=1)
        update(200,pieces=1,summary=None)
        assert item()['priority'] is False and item()['summary'] is None
        valid=json.dumps(dict(ops=[dict(insert='测试',attributes=dict(italic=True,underline=True)),dict(insert='\n')]))
        update(200,formatted=valid)
        for bad in [[], [dict(insert=' ')], [dict(insert=' \n')], [dict(insert='missing newline')],
                    [dict(insert='invalid\n',attributes=dict(bold=True))],
                    [dict(insert='invalid\n',attributes=dict(link='https://example.org'))],
                    [dict(insert='invalid\n',attributes=dict(bold='true'))],
                    [dict(insert='invalid\n',attributes=[])], [dict(insert='a\x00\n')],
                    [dict(insert='invalid\n',retain=1)], [dict(insert='invalid\n',delete=1)],
                    [dict(insert=dict(image='x')),dict(insert='\n')], [dict(insert='ab\n')]*1025,
                    [dict(insert='字'*22000+'\n')]]:
            update(422,formatted=json.dumps(dict(ops=bad),ensure_ascii=False))
        for bad in ['{"ops":[{"insert":"1","insert":"2\\n"}]}','{"ops":[],"ops":[{"insert":"ok\\n"}]}',
                    '[[{"insert":"ok\\n"}]]','{"ops":[{"insert":"ok\\n"}],"extra":true}',{'ops':[]}]:
            update(422,formatted=bad)
        assert item()['formatted']==valid
        update(200,formatted=None)
        assert item()['formatted'] is None
        print('Restricted rich text, duplicate keys, size and clearing PASS',flush=True)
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
            assert not page.evaluate("performance.getEntriesByType('resource').some(e=>e.name.includes('rich-text'))")
            page.goto(base+'/blog-articles?locale=en&edit=new')
            page.locator('#title').fill('Typed browser')
            page.locator('.editor textarea:visible').fill('Content')
            markup='<img src=x onerror="window.injected=true">\n# example'
            rich=page.locator('#formatted.ql-editor')
            rich.click()
            page.keyboard.insert_text('Test')
            page.keyboard.press('ControlOrMeta+a')
            page.locator('button[aria-label=bold]').click()
            expect(rich.locator('strong')).to_have_text('Test')
            page.keyboard.press('ArrowRight')
            page.keyboard.press('Enter')
            rich.evaluate("""el=>{
                const data=new DataTransfer()
                data.setData('text/html','<img src=x onerror="window.injected=true">')
                data.setData('text/plain','<img src=x>')
                el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))
            }""")
            expect(rich).to_contain_text('<img src=x>')
            assert rich.locator('img').count()==0
            exact_json='{"big":900719925474099312345,"unit":"two  spaces"}'
            page.locator('#settings_text').fill(exact_json)
            transfer=page.locator('#formats')
            page.locator('.editor-actions button[type=submit]').click()
            expect(page.locator('.ant-form-item-has-error #formats')).to_be_visible()
            transfer.get_by_text('PDF',exact=True).click()
            transfer.get_by_text('EPUB',exact=True).click()
            transfer.locator('button.ant-btn:enabled:visible').click()
            expect(transfer).to_contain_text('2 / 2')
            assert transfer.evaluate('node=>node.scrollWidth<=node.clientWidth+1')
            icon=page.locator('.ant-form-item:has(#glyph)').last
            expect(icon).to_contain_text('用户角色')
            expect(icon.locator('.anticon-team')).to_be_visible()
            icon.locator('#glyph').click()
            icon.locator('#glyph').fill('系统')
            choice=page.locator('.ant-select-item-option:visible').filter(has_text='系统设置')
            expect(choice.locator('.anticon-setting')).to_be_visible()
            choice.click()
            tree=page.locator('.ant-form-item:has(#catalog)').last
            expect(tree).to_contain_text('期刊')
            tree.locator('#catalog').click()
            tree.locator('#catalog').fill('设计')
            page.locator('.ant-select-tree-title:visible').filter(has_text='设计').click()
            token=page.locator('input#origin_code[type=hidden]')
            expect(token).to_have_value('backoffice')
            expect(token).to_be_hidden()
            secret=page.locator('#password')
            expect(secret).to_have_attribute('type','password')
            secret.fill('admin-session-fixture')
            expect(page.locator('#cellphone')).to_have_attribute('type','tel')
            page.locator('#cellphone').fill('+12025550121')
            page.locator('#citizen').fill('99000020000229001X')
            district=page.locator('.ant-form-item:has(#region_code)').last
            district.locator('#region_code').click()
            page.locator('.ant-cascader-menu-item:visible').filter(has_text='北区').click()
            expect(district.locator('.ant-select-selection-item')).to_have_count(0)
            page.locator('.ant-cascader-menu-item:visible').filter(has_text='一街').click()
            expect(district).to_contain_text('一街')
            region=page.locator('.ant-form-item:has(#market)').last
            region.locator('#market').click()
            for label in ['中国','浙江','杭州']:
                page.locator('.ant-cascader-menu-item:visible').filter(has_text=label).click()
            expect(region).to_contain_text('杭州')
            tone=page.locator('#shade')
            page.locator('.ant-color-picker-trigger').click()
            swatch=page.locator('.ant-color-picker-select:visible').first
            expect(swatch).to_be_visible()
            swatch.click(position=dict(x=72,y=64))
            expect(tone).to_have_value(re.compile(r'^#[0-9a-fA-F]{6}$'))
            page.locator('#title').click()
            tone.fill('#fF12ab')
            slider=page.locator('.ant-form-item:has(#weighting)').get_by_role('slider')
            slider.press('End')
            expect(page.locator('#weighting')).to_have_value('10')
            page.locator('#visited_on').fill('2024-02-29')
            end=page.locator('#leaving_on')
            expect(end).to_have_attribute('min','2024-02-29')
            end.fill('2024-03-01')
            page.locator('#alert_time').fill('08:45')
            expect(page.locator('#alert_until')).to_have_attribute('min','08:45:00')
            page.locator('#alert_until').fill('08:45:01')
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
            tags=page.locator('#keywords')
            tags.fill('OpenRust')
            tags.press('Enter')
            tags.fill('foo,bar')
            tags.press('Enter')
            tags.press('Escape')
            steps=page.locator('#instructions')
            add_step=steps.get_by_role('button',name='Add row')
            add_step.click()
            step=steps.get_by_role('textbox').first
            step.fill('发布')
            add_step.click()
            steps.get_by_role('textbox').last.fill('Review, check')
            expect(add_step).to_be_disabled()
            expect(steps.get_by_role('button',name='Move up 1')).to_be_disabled()
            steps.get_by_role('button',name='Move up 2').press('Enter')
            expect(step).to_have_value('Review, check')
            assert steps.evaluate('node=>node.scrollWidth<=node.clientWidth+1')
            pairs=page.locator('#attributes')
            pairs.get_by_role('button',name='Add row').click()
            pairs.get_by_role('textbox',name='Key 1').fill('lang')
            pairs.get_by_role('textbox',name='Value 1').fill('简体中文')
            pairs.get_by_role('button',name='Add row').click()
            pairs.get_by_role('textbox',name='Key 2').fill('mime')
            pairs.get_by_role('textbox',name='Value 2').fill('a,b')
            expect(pairs.get_by_role('button',name='Add row')).to_be_disabled()
            page.locator('[data-child=references]').get_by_role('button',name='Add row').click()
            formats=page.locator('#references_0_formats')
            formats.click()
            for name in ('PDF','EPUB'):
                page.locator('.ant-select-dropdown:visible .ant-select-item-option-content').filter(has_text=name).click()
            formats.press('Escape')
            page.locator('#references_0_title').fill('Book')
            page.locator('#references_0_url').fill('https://example.org')
            page.locator('#references_0_verified').check()
            page.locator('#references_0_proof').fill('Review')
            page.locator('#references_0_progress').fill('100.00')
            page.locator('#references_0_snippet').fill(markup)
            stars=page.locator('.ant-rate-star')
            expect(stars).to_have_count(5)
            reason_for_rating=page.locator('#references_0_commendation')
            expect(reason_for_rating).not_to_be_visible()
            stars.last.click()
            reason_for_rating.fill('useful')
            # 纽约夏令时跳过本地 02:30，这个值在 UTC 中仍然合法。
            when=page.locator('#references_0_verified_at')
            launch=page.locator('.ant-form-item').filter(has=when).get_by_role('button',name='Time · '+zone)
            launch.click()
            picker=page.locator('[data-zone]')
            local=picker.locator('input[type=datetime-local]')
            confirm=page.locator('.ant-modal-footer .ant-btn-primary')
            if zone=='America/New_York':
                local.fill('2024-03-10T02:30')
                expect(picker.locator('.ant-alert')).to_be_visible()
                expect(confirm).to_be_disabled()
                local.fill('2024-11-03T01:30')
                expect(picker.get_by_role('radio')).to_have_count(2)
                expect(confirm).to_be_disabled()
                expect(picker).to_contain_text('2024-11-03T05:30:00Z')
                expect(picker).to_contain_text('2024-11-03T06:30:00Z')
                picker.get_by_role('radio').last.check()
                confirm.click()
                expect(when).to_have_value('2024-11-03T06:30')
                launch.click()
                expect(picker.get_by_role('radio').last).to_be_checked()
            # 三个地区的输入应转换为相同的 UTC 秒。
            wall={'America/New_York':'2024-03-09T21:30:05','Asia/Shanghai':'2024-03-10T10:30:05',
                  'Pacific/Auckland':'2024-03-10T15:30:05'}[zone]
            local.fill(wall)
            expect(picker).to_contain_text('2024-03-10T02:30:05Z')
            confirm.click()
            expect(when).to_have_value('2024-03-10T02:30:05')
            launch.click()
            expect(local).to_have_value(wall)
            local.fill('2023-12-31T01:15')
            page.keyboard.press('Escape')
            expect(picker).to_have_count(0)
            expect(when).to_have_value('2024-03-10T02:30:05')
            print('UTC conversion, preserved instant and cancellation PASS',zone,flush=True)
            page.locator('#references_0_from_time').fill('00:00')
            expect(page.locator('#references_0_until_time')).to_have_attribute('min','00:00:00')
            page.locator('#references_0_until_time').fill('23:59:59')
            until=page.locator('#references_0_expires_at')
            expect(until).to_have_attribute('min','2024-03-10T02:30:05')
            until.fill('2024-03-10T02:30:05')
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
            for control in (when,until):
                expect(page.locator('.ant-form-item').filter(has=control).get_by_text('UTC',exact=True)).to_be_visible()
            steps.get_by_role('textbox').last.fill('Review, check')
            with page.expect_response('**/blog-articles') as invalid_array:
                page.locator('.editor-actions button[type=submit]').click()
            assert invalid_array.value.status==422 and 'instructions' in invalid_array.value.json()['errors']
            expect(steps.get_by_role('textbox').last).to_have_attribute('aria-invalid','true')
            expect(step).to_have_value('Review, check')
            steps.get_by_role('textbox').last.fill('发布')
            with page.expect_response('**/blog-articles') as response:
                page.locator('.editor-actions button[type=submit]').click()
            assert response.value.status==201, response.value.status
            draft,=api.call('blog-articles?search=browser')['data']
            key=draft['id']
            path=f'{resource}/{key}'
            created=item()
            assert 'password' not in created and 'password' not in draft
            stored=stored_password()
            assert stored and 'admin-session-fixture' not in stored
            assert 'origin_code' not in draft and 'origin_code' not in created
            assert response.value.request.post_data_json['origin_code']=='backoffice'
            assert sql(f'SELECT origin_code FROM blog_articles WHERE id={key}')[0]=='backoffice'
            sql(f"UPDATE blog_articles SET origin_code='external' WHERE id={key}")
            password_source=key
            assert created['references'][0]['proof']=='Review' and created['summary']=='memo'
            assert created['references'][0]['verified_at']=='2024-03-10T02:30:05Z'
            ops=json.loads(created['formatted'])['ops']
            assert ops[0]==dict(insert='Test',attributes=dict(bold=True)),ops
            assert ''.join(op['insert'] for op in ops)=='Test\n<img src=x>\n',ops
            assert created['settings_text']==exact_json
            assert created['instructions']==['Review, check','发布']
            assert created['keywords']==['OpenRust','foo,bar']
            assert created['attributes']==[['lang','简体中文'],['mime','a,b']]
            assert created['references'][0]['formats']==['pdf','epub']
            assert sorted(created['formats'])==['epub','pdf']
            assert created['glyph']=='settings'
            assert created['citizen']=='99000020000229001X' and created['cellphone']=='+12025550121'
            assert created['region_code']=='0101'
            assert created['market']=='hz' and created['catalog']=='design'
            assert created['shade']=='#fF12ab'
            assert created['references'][0]['commendation']=='useful'
            assert created['weighting']==10 and created['references'][0]['stars']==5
            assert created['references'][0]['snippet']==markup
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
            assert 'foo,bar' in exported and '简体中文' in exported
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
            expect(rows.first).to_contain_text('<b>Units 20</b>')
            expect(rows.first).to_contain_text(amount+' CNY')
            page.reload()
            expect(low).to_have_value('2024-02-29')
            expect(high).to_have_value('2024-02-29')
            expect(rows).to_have_count(1)
            assert rows.first.locator('pre code').text_content()==exact_json
            page.set_viewport_size(dict(width=390,height=844))
            page.goto(base+f'/blog-articles?locale=en&edit={key}')
            expect(page.locator('#references_0_verified')).to_be_checked()
            expect(page.locator('#settings_text')).to_have_value(exact_json)
            expect(rich.locator('strong')).to_have_text('Test')
            expect(rich).to_contain_text('<img src=x>')
            expect(page.locator('#references_0_snippet')).to_have_value(markup)
            page.locator('#settings_text').fill('{"enabled":true,"labels":["One","Two"]}')
            expect(page.locator('#cost')).to_have_value(amount)
            expect(page.locator('#references_0_progress')).to_have_value('100.00')
            expect(page.locator('#weighting')).to_have_value('10')
            expect(page.locator('.ant-rate-star-full')).to_have_count(5)
            stars.last.click()
            expect(page.locator('.ant-rate-star-full')).to_have_count(0)
            expect(reason_for_rating).not_to_be_visible()
            page.locator('#weighting').fill('0')
            expect(pairs.get_by_role('textbox',name='Value 1')).to_have_value('简体中文')
            pairs.get_by_role('button',name='Delete 1').click()
            expect(pairs.get_by_role('textbox',name='Key 1')).to_have_value('mime')
            expect(step).to_have_value('Review, check')
            steps.get_by_role('button',name='Move down 1').click()
            expect(step).to_have_value('发布')
            steps.get_by_role('button',name='Delete 2').click()
            expect(steps.get_by_role('textbox')).to_have_count(1)
            tags.press('Backspace')
            formats.press('Backspace')
            expect(transfer).to_contain_text('2 / 2')
            transfer.get_by_text('EPUB',exact=True).click()
            transfer.locator('button.ant-btn:enabled:visible').click()
            expect(transfer).to_contain_text('1 / 2')
            expect(icon.locator('.anticon-setting')).to_be_visible()
            expect(icon).to_contain_text('系统设置')
            icon.locator('.ant-select').hover()
            icon.locator('.ant-select-clear').click()
            expect(secret).to_have_value('')
            secret.fill('changed-and-cleared')
            secret.clear()
            expect(page.locator('#cellphone')).to_have_value('+12025550121')
            expect(page.locator('#citizen')).to_have_value('99000020000229001X')
            expect(district).to_contain_text('北区')
            expect(district).to_contain_text('一街')
            district.locator('#region_code').click()
            for label in ['南区','二街']:
                page.locator('.ant-cascader-menu-item:visible').filter(has_text=label).click()
            expect(region).to_contain_text('中国')
            expect(region).to_contain_text('杭州')
            expect(tree).to_contain_text('设计')
            tree.locator('#catalog').click()
            page.locator('.ant-select-tree-title:visible').filter(has_text='期刊').click()
            region.locator('#market').click()
            page.locator('.ant-cascader-menu-item:visible').filter(has_text='浙江').click()
            page.locator('#title').click()
            expect(tone).to_have_value('#fF12ab')
            tone.clear()
            page.locator('#cost').clear()
            expect(page.locator('#visited_on')).to_have_value('2024-02-29')
            expect(page.locator('#alert_time')).to_have_value('08:45:00')
            expect(page.locator('#alert_until')).to_have_value('08:45:01')
            expect(page.locator('#references_0_until_time')).to_have_value('23:59:59')
            expect(when).to_have_value('2024-03-10T02:30:05')
            expect(end).to_have_value('2024-03-01')
            expect(until).to_have_value('2024-03-10T02:30:05')
            page.locator('#visited_on').clear()
            expect(end).not_to_have_attribute('min','2024-02-29')
            end.clear()
            page.locator('#alert_time').fill('00:00:01')
            when.fill('2024-11-03T01:30')
            expect(until).to_have_attribute('min','2024-11-03T01:30:00')
            expect(until).to_have_value('2024-03-10T02:30:05')
            assert until.evaluate('(el)=>el.validity.rangeUnderflow')
            until.fill('2024-11-03T01:30:01')
            page.locator('#references_0_verified').uncheck()
            expect(page.locator('#references_0_proof')).not_to_be_visible()
            expect(page.locator('#pieces')).to_have_value('20')
            page.locator('#pieces').fill('0')
            expect(note).not_to_be_visible()
            with page.expect_response('**/'+path) as response:
                page.locator('.editor-actions button[type=submit]').click()
            assert response.value.status==200, response.value.status
            row=item()
            assert row['references'][0]['commendation'] is None
            assert row['weighting']==0 and row['references'][0]['stars'] is None
            assert row['instructions']==['发布']
            assert row['keywords']==['OpenRust'] and row['attributes']==[['mime','a,b']]
            assert row['references'][0]['formats']==['pdf']
            print('Mobile free tags, key/value add/remove and ordered multi-select PASS',flush=True)
            assert row['shade'] is None
            print('Mobile color picker, raw RGB input, reload and clear PASS',flush=True)
            assert row['formats']==['pdf']
            assert row['glyph'] is None
            print('Icon picker initial option, search, glyph, reload and clear PASS',flush=True)
            assert 'password' not in row and stored_password()==stored
            assert sql(f'SELECT origin_code FROM blog_articles WHERE id={key}')[0]=='external'
            print('Hidden defaults, tamper rejection and edit preserving external marker PASS',flush=True)
            assert row['region_code']=='0202'
            assert row['market']=='zj' and row['catalog']=='journal'
            print('Tree select, cascader, initial value, reload and parent change PASS',flush=True)
            assert row['pieces']==0 and row['summary'] is None
            assert row['references'][0]['verified'] is False and row['references'][0]['proof'] is None
            assert row['cost'] is None and row['weight']=='-0.12340'
            assert row['references'][0]['progress']=='100.00'
            assert row['references'][0]['expires_at']=='2024-11-03T01:30:01Z'
            assert row['leaving_on'] is None
            print('Parent and child date boundaries and stable UTC through DST PASS',flush=True)
            assert row['visited_on'] is None and row['alert_time']=='00:00:01'
            assert row['references'][0]['verified_at']=='2024-11-03T01:30:00Z'
            page.wait_for_url(lambda url:'edit=' not in url)
            page.goto(base+f'/blog-articles?locale=en&record={key}')
            dialog=page.get_by_role('dialog')
            expect(dialog).to_contain_text('<b>Units 0</b>')
            expect(dialog).to_contain_text('<img src=x>')
            print('Rich text toolbar, plain paste, re-open and safe detail PASS',flush=True)
            expect(dialog.locator('ol li').filter(has_text='发布')).to_be_visible()
            print('Ordered repeater limits, reorder, edit and detail PASS',flush=True)
            expect(dialog.locator('.child-records pre code')).to_be_visible()
            expect(dialog.locator('.child-records .ant-progress')).to_be_visible()
            expect(dialog.locator('.child-records')).to_contain_text('100.00%')
            print('Integer range, rating reset, exact percent and progress PASS',flush=True)
            assert dialog.locator('.child-records pre code').text_content()==markup
            assert dialog.locator('img[src="x"]').count()==0 and not page.evaluate('window.injected')
            assert dialog.locator('.ant-descriptions pre code').first.text_content()==json.dumps(
                {'enabled':True,'labels':['One','Two']},indent=2)
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
            print('JSON roundtrip, raw large integer, formatting and plain code PASS',flush=True)
            print('Mobile UI typed form and calendar, clock and UTC roundtrip PASS',zone,flush=True)
            # 只在隔离模块给动作加测试参数，不会触发实际通知。
            action=path+'/actions/restore'
            rev=item()['revision']
            payload=dict(versions={str(key):rev},source_revision=1,channel='local')
            for extra in [{},dict(notify=True),dict(notify=False,reason='hidden'),dict(notify=0)]:
                api.call(action,'POST',dict(payload,**extra),422)
            assert item()['revision']==rev
            page.goto(base+f'/blog-articles?locale=en&edit={key}')
            restore=page.locator('.editor-actions').get_by_role('button',name='Restore draft',exact=True)
            restore.click()
            local=dialog.locator('input[value=local]')
            reason=dialog.locator('#reason')
            notify=dialog.locator('#notify')
            expect(local).to_be_checked()
            expect(reason).not_to_be_visible()
            dialog.locator('input[value=mail]').check()
            notify.check()
            reason.fill('discard')
            page.keyboard.press('Escape')
            confirmation=page.locator('.ant-modal-confirm:visible')
            expect(confirmation).to_contain_text('Discard unsaved changes?')
            confirmation.locator('.ant-btn-primary').click()
            expect(page.locator('.ant-modal-confirm')).to_have_count(0)
            expect(dialog).not_to_be_visible()
            restore.click()
            expect(local).to_be_checked()
            expect(notify).not_to_be_checked()
            submit=dialog.locator('button[type=submit]')
            with page.expect_response('**/actions/restore') as invalid:
                submit.click()
            assert invalid.value.status==422
            params=invalid.value.request.post_data_json
            assert params['notify'] is False and params['channel']=='local'
            assert 'source_revision' in invalid.value.json()['errors']
            dialog.locator('#source_revision').fill('1')
            notify.check()
            expect(reason).to_have_value('')
            submit.click()
            expect(dialog.locator('.ant-form-item-has-error #reason')).to_be_visible()
            reason.fill('discard on hide')
            notify.uncheck()
            expect(reason).not_to_be_visible()
            with page.expect_response('**/actions/restore') as restored:
                submit.click()
            assert restored.value.status==200, restored.value.text()
            sent=restored.value.request.post_data_json
            assert sent==dict(payload,notify=False,reason=None),sent
            assert item()['revision']==rev+1
            print('Action defaults, cancel and re-open, dependent validation and hidden value reset PASS',flush=True)
            # 只有夹具开放批量恢复，用两个不同的历史长度验证事务内后一个回调失败。
            records=[]
            for name in ['First','Second']:
                original=dict(title=name,content='Version one',formats=['pdf'])
                new=api.call(resource,'POST',original,201)['data']['id']
                records.append(new)
                api.call(f'{resource}/{new}','PATCH',dict(title=name+' edited',versions={str(new):1}))
            first,second=records
            api.call(f'{resource}/{first}','PATCH',dict(title='First again',versions={str(first):2}))
            def pair():
                return [(x['title'],x['revision']) for x in
                        [api.call(f'{resource}/{i}')['data'] for i in records]]
            before=[('First again',3),('Second edited',2)]
            expected={str(first):3,str(second):2}
            bulk=f'{resource}/bulk/restore'
            values=dict(notify=False,channel='local',ids=records,versions=expected)
            api.call(bulk,'POST',dict(values,source_revision=2),422)
            assert pair()==before
            stale={**expected,str(second):1}
            api.call(bulk,'POST',dict(values,source_revision=1,versions=stale),409)
            assert pair()==before
            page.set_viewport_size(dict(width=1440,height=900))
            page.goto(base+'/blog-articles?locale=en')
            # 默认文章未启用批量动作。在开放批量的夹具确认变更匹配方式后取消旧勾选。
            title_filter=page.locator('input[id$="match[title]"]')
            summary_filter=page.locator('input[id$="match[summary]"]')
            title_filter.fill('First again')
            summary_filter.fill('not present')
            summary_filter.press('Enter')
            expect(page.locator('tr[data-row-key]')).to_have_count(0)
            mode=page.locator('input[id$="match-mode"]')
            mode.click()
            page.locator('.ant-select-item-option:visible').filter(has_text='Match any').click()
            summary_filter.press('Enter')
            selected=page.locator(f'tr[data-row-key="{first}"] .ant-table-selection-column input')
            selected.check()
            expect(selected).to_be_checked()
            mode.click()
            page.locator('.ant-select-item-option:visible').filter(has_text='Match all').click()
            summary_filter.press('Enter')
            expect(page.locator('tr[data-row-key]')).to_have_count(0)
            summary_filter.clear()
            summary_filter.press('Enter')
            expect(selected).not_to_be_checked()
            title_filter.clear()
            title_filter.press('Enter')
            print('Switching grouped column matches invalidates batch selection PASS',flush=True)
            for i in records:
                page.locator(f'tr[data-row-key="{i}"] .ant-table-selection-column input').check()
            button=page.get_by_role('button',name='Selected records')
            expect(button).to_contain_text('2 / 100')
            button.click()
            page.get_by_role('menuitem',name='Restore draft').click()
            expect(dialog).to_contain_text('The category, tags and references stay unchanged.')
            expect(dialog.locator('input[value=local]')).to_be_checked()
            expect(dialog.locator('#notify')).not_to_be_checked()
            dialog.locator('#source_revision').fill('1')
            with page.expect_response('**/bulk/restore') as batch:
                submit.click()
            assert batch.value.status==200,batch.value.text()
            request=batch.value.request.post_data_json
            assert request['versions']==expected and request['notify'] is False
            assert sorted(batch.value.json()['data']['ids'])==sorted(records)
            logs=[api.call(f'{resource}/{i}?blocks=1')['history'][0] for i in records]
            assert logs[0]==logs[1] and logs[0]['action']=='restore' and 'ids' not in logs[0],logs
            expect(button).to_be_disabled()
            assert pair()==[('First',4),('Second',3)]
            print('Bulk action arguments, confirmation, stale version and second callback rollback PASS',flush=True)
            # 显式启用行内编辑的复选框，通过与表单相同的版本和联动验证。
            target=records[0]
            endpoint=f'{resource}/{target}'
            url=base+'/blog-articles?locale=en'
            page.goto(url)
            toggle=page.locator(f'tr[data-row-key="{target}"]').get_by_role('switch')
            expect(toggle).to_have_attribute('aria-checked','false')
            with page.expect_response('**/'+endpoint) as rejected:
                toggle.click()
            assert rejected.value.status==422 and 'summary' in rejected.value.json()['errors']
            expect(toggle).to_be_enabled()
            expect(toggle).to_have_attribute('aria-checked','false')
            assert api.call(endpoint)['data']['revision']==4
            api.call(endpoint,'PATCH',dict(pieces=10,summary='Ready',versions={str(target):4}))
            with page.expect_response('**/'+endpoint) as stale_toggle:
                toggle.click()
            assert stale_toggle.value.status==409
            expect(toggle).to_have_attribute('aria-checked','false')
            page.reload()
            held=[]
            page.route('**/'+endpoint,lambda route:held.append(route),times=1)
            with page.expect_request('**/'+endpoint):
                toggle.click()
            expect(toggle).to_be_disabled()
            expect(toggle).to_have_attribute('aria-checked','false')
            assert held[0].request.method=='PATCH'
            assert held[0].request.post_data_json==dict(priority=True,versions={str(target):5})
            with page.expect_response('**/'+endpoint) as saved:
                held[0].continue_()
            assert saved.value.status==200
            expect(toggle).to_have_attribute('aria-checked','true')
            expect(toggle).to_be_enabled()
            with page.expect_response('**/'+endpoint) as off:
                toggle.press('Space')
            assert off.value.status==200 and off.value.request.post_data_json==dict(priority=False,versions={str(target):6})
            expect(toggle).to_have_attribute('aria-checked','false')
            current=api.call(endpoint)['data']
            assert current['revision']==7 and current['priority'] is False and current['summary']=='Ready'
            api.call(endpoint,'DELETE',dict(versions={str(target):7}))
            page.goto(url+'&trash=1')
            deleted=page.locator(f'tr[data-row-key="{target}"]')
            expect(deleted).to_contain_text('First')
            expect(deleted.get_by_role('switch')).to_have_count(0)
            # 仅在隔离库中让测试账号使用控件保存的哈希，随后走真实登录校验。
            sql(f"INSERT INTO users(name,email,password) SELECT 'Reader','reader@example.test',password FROM blog_articles WHERE id={password_source}")
            reader_id=int(sql("SELECT id FROM users WHERE email='reader@example.test'")[0])
            read=['admin.access','blog.article.view_any','blog.article.view']
            role=api.call('roles','POST',dict(name='Reader',abilities=read+['blog.article.create']),201)['data']['id']
            api.call(f'roles/{role}/users/{reader_id}','PUT',{},204)
            reader=Client(port,'reader','/api')
            mine=reader.call(resource,'POST',dict(title='Read only',content='Body',priority=False,formats=['pdf']),201)['data']['id']
            endpoint=f'{resource}/{mine}'
            sql(f"UPDATE blog_articles SET citizen='99000020000229001X',cellphone='+12025550121' WHERE id={mine}")
            assert not {'citizen','cellphone'}.intersection(reader.call(endpoint)['data'])
            extra=['blog.article.update','blog.article.fields.citizen.read']
            api.call(f'roles/{role}','PUT',dict(name='Reader',abilities=read+extra))
            visible=reader.call(endpoint)['data']
            assert visible['citizen']=='99000020000229001X' and 'cellphone' not in visible
            reader.call(endpoint,'PATCH',dict(citizen=None,versions={str(mine):1}),403)
            reader.call(endpoint,'PATCH',dict(password='unauthorized',versions={str(mine):1}),403)
            print('Write-only password policy, salted hash, unchanged edit, ACL and account login PASS',flush=True)
            api.call(f'roles/{role}','PUT',dict(name='Reader',abilities=read))
            assert visible['$display']['citizen']=='Restricted'
            current=reader.call(endpoint)['data']
            assert 'citizen' not in current and 'citizen' not in current['$display']
            print('Custom text display, original edit value and live field revocation PASS',flush=True)
            print('Restricted identity fields, formats, read-only role and live revocation PASS',flush=True)
            reader.call(f'{resource}/{mine}','PATCH',dict(priority=True,versions={str(mine):1}),403)
            limited=browser.new_page(locale='en-US')
            limited.goto(url)
            limited.locator('[autocomplete=username]').fill('reader@example.test')
            limited.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            limited.keyboard.press('Enter')
            own=limited.locator(f'tr[data-row-key="{mine}"]')
            expect(own).to_contain_text('Read only')
            expect(own.get_by_role('switch')).to_have_count(0)
            limited.close()
            print('Trash and read-only grids hide switches and direct PATCH is forbidden PASS',flush=True)
            print('Grid switch validation, stale revision, pending state and keyboard update PASS',flush=True)
        except Exception:
            page.screenshot(path=Path.cwd()/'target/tmp/admin-typed-failure.png')
            raise
        finally:
            browser.close()
