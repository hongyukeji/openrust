"""使用独立 SQLite 或仓库的 MySQL、PostgreSQL 临时容器验证后台迁移与 HTTP。"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
from copy import copy
from threading import Barrier
from io import BytesIO
from zipfile import ZipFile
from contextlib import closing, contextmanager
import json
import os
import shutil
import signal
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

from articles import Client


def database(driver, root):
    if driver == 'sqlite':
        path = root / 'admin.sqlite'
        path.touch()

        def execute(query):
            with closing(sqlite3.connect(path)) as db, db:
                return [str(row[0]) for row in db.execute(query)]

        return {'DB_DATABASE': str(path)}, execute, "SELECT name FROM sqlite_master WHERE type='table'"
    mysql = driver == 'mysql'
    name = 'MYSQL' if mysql else 'POSTGRES'
    container = os.environ[f'ACCEPTANCE_{name}_CONTAINER']
    url = urllib.parse.urlsplit(os.environ[f'TEST_{name}_URL'])
    details, = json.loads(subprocess.check_output(['docker', 'inspect', container]))
    port = '3306/tcp' if mysql else '5432/tcp'
    if (not details['Config']['Labels'].get('org.openrust.acceptance.run')
            or url.hostname != '127.0.0.1' or url.path != '/acceptance_fixture'
            or details['NetworkSettings']['Ports'][port] != [{'HostIp': url.hostname, 'HostPort': str(url.port)}]):
        raise RuntimeError('数据库连接与临时验收容器不符')

    def execute(query):
        cmd = (['sh', '-c', 'MYSQL_PWD="$MYSQL_ROOT_PASSWORD" exec mysql --default-character-set=utf8mb4 -uroot -N -B acceptance_fixture'] if mysql
               else ['psql', '-U', 'acceptance', '-d', 'acceptance_fixture', '-XAtq', '-v', 'ON_ERROR_STOP=1'])
        return subprocess.check_output(['docker', 'exec', '-i', container, *cmd], input=query+';\n', text=True).splitlines()

    schema = 'DATABASE()' if mysql else 'current_schema()'
    return ({'DB_HOST': url.hostname, 'DB_PORT': str(url.port), 'DB_USERNAME': url.username,
             'DB_PASSWORD': url.password, 'DB_DATABASE': 'acceptance_fixture'}, execute,
            f'SELECT table_name FROM information_schema.tables WHERE table_schema={schema}')


@contextmanager
def replica(executable, root, env, *, cache_config=False):
    with socket.socket() as listener:
        listener.bind(('127.0.0.1', 0))
        port = listener.getsockname()[1]
    base = f'http://localhost:{port}'
    flags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == 'nt' else 0
    env = dict(env, APP_URL=base, APP_PORT=str(port))
    if cache_config:
        subprocess.run([executable, 'artisan', 'config:cache'], check=True, cwd=root, env=env)
    server = subprocess.Popen([executable], cwd=root, env=env,
                              creationflags=flags)
    try:
        for _ in range(100):
            try:
                with urllib.request.urlopen(base + '/up', timeout=3):
                    break
            except urllib.error.URLError:
                assert server.poll() is None
                time.sleep(0.1)
        else:
            raise TimeoutError('启动超时')
        yield port
    finally:
        if server.poll() is None:
            server.send_signal(signal.CTRL_BREAK_EVENT if os.name == 'nt' else signal.SIGINT)
            server.wait(timeout=15)


def race_updates(client, peer, path, changes, success, method='PUT', rejected=409):
    start = Barrier(2)

    def submit(pair):
        session, endpoint, body = pair
        request = urllib.request.Request(session.base + endpoint, json.dumps(body).encode(),
            {'Content-Type':'application/json', 'Accept':'application/json', 'X-CSRF-TOKEN':session.token}, method=method)
        start.wait(timeout=5)
        try:
            response = session.http.open(request, timeout=10)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            return response.status

    with ThreadPoolExecutor(max_workers=2) as pool:
        endpoints = [path, path] if isinstance(path, str) else path
        statuses = list(pool.map(submit, zip((client, peer), endpoints, changes, strict=True)))
    failures = rejected if isinstance(rejected, tuple) else (rejected,)
    assert statuses.count(success)==1 and statuses[1-statuses.index(success)] in failures, (path, statuses)
    return changes[statuses.index(success)]


def menu_conflicts(client, peer, sql):
    keys={'menus','media'}
    def current(actor):return [item for item in actor.call('menus')['data'] if item['resource'] in keys]
    before=current(client)
    assert len(before)==2 and current(peer)==before
    changes=[dict(original=before,items=[dict(item,group=label) for item in reversed(before)]) for label in ['目录一','目录二']]
    winner=race_updates(client,peer,'menus',changes,204)
    assert current(client)==current(peer)==winner['items']
    changed=current(client)
    peer.call('menus','PUT',dict(original=changed[:1],items=before),422)
    peer.call('menus','PUT',dict(original=before,items=before),409)
    assert current(client)==changed
    client.call('menus','PUT',dict(original=changed,items=before),204)
    assert current(peer)==before
    print('Concurrent menu save, stale rejection and partial snapshot validation PASS')
    nested=[dict(it,group=g,subgroups=['同名','报表','年度']) for it,g in zip(before,['内容中心','资料中心'])]
    client.call('menus','PUT',dict(original=before,items=nested),204)
    assert current(peer)==nested
    for path in [['同名','同名'],['1','2','3','4'],[''],[' 同名 ','同名'],['1'*101],['内容中心']]:
        peer.call('menus','PUT',dict(items=[dict(nested[0],subgroups=path)]),422)
        assert current(client)==nested
    # 默认 TrimStrings 先规整目录名，不能在规整后产生重复路径。
    peer.call('menus','PUT',dict(items=[dict(nested[0],subgroups=[' a '])]),204)
    assert current(client)==[dict(nested[0],subgroups=['a']),nested[1]]
    client.call('menus','PUT',dict(items=nested),204)
    leaf=nested[0]
    changed=dict(leaf,subgroups=['新子目录'])
    client.call('menus','PUT',dict(original=[leaf],items=[changed]),204)
    peer.call('menus','PUT',dict(original=[leaf],items=[leaf]),409)
    assert current(peer)==[changed,nested[1]]
    assert sql("SELECT COUNT(*) FROM admin_menus WHERE name='年度' AND resource IS NULL")==['1']
    # 让根目录临时指向后代。读写须拒绝，不允许以截断的目录覆盖原树。
    root,=sql("SELECT id FROM admin_menus WHERE name='资料中心' AND resource IS NULL")
    child,=sql("SELECT id FROM admin_menus WHERE name='年度' AND resource IS NULL")
    sql(f'UPDATE admin_menus SET parent_id={child} WHERE id={root}')
    try:
        client.call('menus',expected=409)
        peer.call('menus','PUT',dict(items=before),409)
    finally:
        sql(f'UPDATE admin_menus SET parent_id=NULL WHERE id={root}')
    assert current(peer)==[changed,nested[1]]
    client.call('menus','PUT',dict(items=before),204)
    assert current(peer)==before
    assert sql("SELECT COUNT(*) FROM admin_menus WHERE name IN ('内容中心','资料中心','年度','新子目录') AND resource IS NULL")==['0']
    print('Nested menus, namespaced folders, stale subpaths, partial save and cycle protection PASS',flush=True)
    entry=next(item for item in before if item['resource']=='media')
    editor=next(item for item in before if item['resource']=='menus')
    for options in [dict(labels={'xx':'Invalid'}),dict(labels={'en':' '}),dict(icon='@raw'),dict(ability='unregistered'),dict(html='x')]:
        client.call('menus','PUT',dict(items=[dict(entry,options=options)]),422)
    for options in [dict(disabled=True),dict(hidden=True),dict(ability='admin.access')]:
        client.call('menus','PUT',dict(items=[dict(editor,options=options)]),422)
    admin,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    last=entry
    for options,shown in [(dict(labels={'zh-Hans':'资源库','en':'Library'},icon='tags'),True),
                          (dict(ability='admin.menus.manage'),False),(dict(hidden=True),False),(dict(disabled=True),False)]:
        target=dict(entry,options=options)
        client.call('menus','PUT',dict(original=[last],items=[target]),204)
        peer.call('menus','PUT',dict(original=[last],items=[entry]),409)
        assert target in current(peer)
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.menus.manage'")
        try:
            assert (target in current(peer))==shown
            peer.call('media')
            peer.call('menus','PUT',dict(items=[entry]),403)
        finally:
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({admin},'admin.menus.manage')")
        last=target
    client.call('menus','PUT',dict(original=[last],items=[entry]),204)
    assert sql("SELECT COUNT(*) FROM admin_menus WHERE options IS NOT NULL")==['0']
    print('Menu visibility, localization, private gate, clear and direct authorization PASS',flush=True)


def exported_grid(client, resource, query=''):
    request = urllib.request.Request(client.base + resource + '/export' + query, b'{}',
        {'Content-Type':'application/json', 'X-CSRF-TOKEN':client.token})
    with client.http.open(request, timeout=10) as response:
        assert response.headers.get_filename() == resource + '.xlsx'
        assert 'no-store' in response.headers['Cache-Control']
        with ZipFile(BytesIO(response.read())) as book:
            return book.read('xl/sharedStrings.xml').decode()


def check_trash(client,peer,sql):
    role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    for resource,ability,extra in [('blog-articles','blog.article',{}),('forum-topics','forum.topic',dict(kind='discussion'))]:
        table=resource.replace('-','_')
        data=dict(title='TrashedRecord',content='Still here',**extra)
        key=str(client.call(resource,'POST',data,201)['data']['id'])
        item=f'{resource}/{key}'
        trash=resource+'/trash?search=TrashedRecord'
        def version(n):return dict(versions={key:n})
        def revoked(name,path,method,body):
            grant=f'{ability}.{name}'
            sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{grant}'")
            try:
                peer.call(path,method,body,403)
                schema=peer.call('schemas/'+resource)['data']
                assert name not in schema['actions']
                if name=='delete':
                    assert not schema['bulk_delete']
                if name in ('view','update'):
                    assert schema['inline_edit']==[],schema
            finally:
                sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{grant}')")
        inline=['title' if resource=='blog-articles' else 'kind']
        assert peer.call('schemas/'+resource)['data']['inline_edit']==inline
        assert peer.call('schemas/'+resource)['data']['bulk_delete']
        bulk=resource+'/bulk/delete'
        other=client.call(resource,'POST',dict(data,title='OtherDraft'),201)['data']['id']
        ids=[other,int(key)]
        batch=dict(ids=ids,versions={key:1,str(other):1})
        revoked('delete',bulk,'POST',batch)
        for invalid in [dict(batch,ids=[other,other]),dict(batch,versions={key:1}),
                        dict(batch,force=True),dict(batch,ids=list(range(1,102)))]:
            peer.call(bulk,'POST',invalid,422)
        peer.call(bulk,'POST',dict(batch,versions={key:1,str(other):2}),409)
        assert client.call(item)['data']['revision']==1
        sql(f'UPDATE {table} SET author_id=2 WHERE id={other}')
        try:
            peer.call(bulk,'POST',batch,404)
            assert client.call(item)['data']['revision']==1
        finally:
            sql(f'UPDATE {table} SET author_id=1 WHERE id={other}')
        # 现有单条删除及恢复竞态仍用原始版本，另建一条检查整批成功。
        last=client.call(resource,'POST',dict(data,title='LastDraft'),201)['data']['id']
        valid=dict(ids=[last,other],versions={str(last):1,str(other):1})
        moved=peer.call(bulk,'POST',valid)['data']
        assert moved['ids']==[other,last]
        client.call(bulk,'POST',valid,404)
        for removed in moved['ids']:
            client.call(f'{resource}/{removed}',expected=404)
            peer.call(f'{resource}/{removed}/force','DELETE',dict(versions={str(removed):2}))
        print(resource,'bulk delete scope, stale rollback, authorization and replay PASS',flush=True)
        revoked('view',item,'GET',None)
        revoked('update',item,'PATCH',dict(version(1),title='No access'))
        assert client.call(item)['data']['title']==data['title']
        assert peer.call('schemas/'+resource)['data']['inline_edit']==inline
        assert not peer.call(trash)['data']
        peer.call(item+'/force','DELETE',version(1),404)
        client.call(item+'/restore','POST',version(1),404)
        race_updates(client,peer,item,[version(1)]*2,200,'DELETE',404)
        client.call(item,expected=404)
        peer.call(item,'PATCH',dict(version(2),title='Changed'),404)
        assert not client.call(resource+'?search=TrashedRecord')['data']
        record,=peer.call(trash)['data']
        assert record['revision']==2 and record['id']==int(key)
        if resource=='blog-articles':
            assert 'TrashedRecord' not in exported_grid(client,resource)
            peer.call(item+'/actions/restore','POST',dict(version(2),source_revision=1),404)
        revoked('view_trashed',trash,'GET',None)
        revoked('restore_deleted',item+'/restore','POST',version(2))
        revoked('force_delete',item+'/force','DELETE',version(2))
        sql(f'UPDATE {table} SET author_id=2 WHERE id={key}')
        try:
            assert peer.call(trash)['meta']['total']==0
            peer.call(item+'/restore','POST',version(2),404)
            client.call(item+'/force','DELETE',version(2),404)
        finally:
            sql(f'UPDATE {table} SET author_id=1 WHERE id={key}')
        peer.call(item+'/restore','POST',version(1),409)
        race_updates(client,peer,item+'/restore',[version(2)]*2,200,'POST',404)
        assert not client.call(trash)['data']
        assert peer.call(item)['data']['revision']==3
        client.call(item,'DELETE',version(3))
        peer.call(item+'/force','DELETE',version(3),409)
        race_updates(client,peer,item+'/force',[version(4)]*2,200,'DELETE',404)
        assert not sql(f'SELECT id FROM {table} WHERE id={key}')
        print(resource,'trash, restore, purge, visibility, revocation and races PASS',flush=True)


def check_child_limits(client,peer,sql):
    # 模拟导入超量记录以及二开项目在父键与排序列上加唯一约束。
    name='blog-articles'
    book=dict(title='Imported',kind='book')
    key=str(client.call(name,'POST',dict(title='Limit',content='Parent',references=[book]),201)['data']['id'])
    path=name+'/'+key
    sql('INSERT INTO blog_references(article_id,position,title,kind) VALUES '+','.join(
        f"({key},{n},'Imported {n}','book')" for n in range(1,21)))
    peer.call(path,expected=409)
    for refs in ([],[book]):
        peer.call(path,'PATCH',dict(versions={key:1},title='Lost',references=refs),409)
        assert sql(f'SELECT COUNT(*) FROM blog_references WHERE article_id={key}')==['21']
        assert sql(f'SELECT revision FROM blog_articles WHERE id={key}')==['1']
        assert sql(f'SELECT COUNT(*) FROM blog_article_revisions WHERE article_id={key}')==['1']
    sql(f'DELETE FROM blog_references WHERE article_id={key} AND position>=3')
    sql(f'UPDATE blog_references SET position=4 WHERE article_id={key} AND position=2')
    sql('CREATE UNIQUE INDEX admin_test_position ON blog_references(article_id,position)')
    first,second,third=client.call(path)['data']['references']
    order=[second,first,third,book]
    peer.call(path,'PATCH',dict(versions={key:1},references=order))
    rows=client.call(path)['data']['references']
    assert rows[:3]==order[:3] and len(rows)==4
    assert sql(f'SELECT position FROM blog_references WHERE article_id={key} ORDER BY position')==['0','1','2','3']
    peer.call(path,'PATCH',dict(versions={key:2},references=[book,rows[-1],second]))
    reordered=client.call(path)['data']['references']
    assert reordered[1:]==[rows[-1],second] and reordered[0]['id'] not in [row['id'] for row in rows]
    client.call(path,'DELETE',dict(versions={key:3}))
    client.call(path+'/force','DELETE',dict(versions={key:4}))
    print('HasMany over-limit refusal, rollback, unique positions and replacement PASS',flush=True)


def check_children(client,peer,sql):
    resource='blog-articles'
    book=dict(title='First',kind='book')
    web=dict(title='Second',kind='web',url='https://example.test/reference')
    body=dict(title='Original',content='Parent content',references=[book,web])
    count=sql('SELECT COUNT(*) FROM blog_articles')
    bad=client.call(resource,'POST',dict(body,references=[book,dict(title='Missing',kind='web')]),422)
    assert 'references.1.url' in bad['errors'],bad
    invalid=client.call(resource,'POST',dict(body,references=[dict(book,url=web['url'])]),422)
    assert 'references.0.url' in invalid['errors'],invalid
    for invalid in ('//example.test/', 'javascript:alert(1)', 'ftp://example.test/', 'data:text/plain,test', 'https://'):
        failure=client.call(resource,'POST',dict(body,references=[book,dict(web,url=invalid)]),422)
        assert 'references.1.url' in failure['errors'],failure
    for bad in [None,{},[dict(book,children=[book])],[dict(book,title={"nested":True})],[dict(book,article_id=7)],[dict(web,id=1)],[dict(web,url='file:///tmp')],[book]*21]:
        client.call(resource,'POST',dict(body,references=bad),422)
    assert count==sql('SELECT COUNT(*) FROM blog_articles')
    one,two=[str(client.call(resource,'POST',body,201)['data']['id']) for _ in range(2)]
    item=resource+'/'+one
    other=resource+'/'+two
    before=peer.call(item)['data']
    first,second=before['references']
    assert first['url'] is None and second['url']==web['url']
    assert not any('references' in row for row in peer.call(resource)['data'])
    foreign=peer.call(other)['data']['references'][0]
    def changes(items,n=1):return dict(references=items,versions={one:n})
    for refs in [[first,foreign],[first,first],[first,dict(web,id=999999)]]:
        peer.call(item,'PATCH',dict(changes(refs),title='Rejected'),422)
        assert client.call(item)['data']==before
    assert sql(f'SELECT COUNT(*) FROM blog_article_revisions WHERE article_id={one}')==['1']
    client.call(item,'PATCH',changes([second,dict(first,title='Changed'),book]))
    rows=peer.call(item)['data']['references']
    assert rows[:2]==[second,dict(first,title='Changed')] and rows[-1]['id']!=first['id']
    client.call(item,'PATCH',changes([]),409)
    client.call(item,'PATCH',dict(versions={one:2},title='Kept'))
    assert peer.call(item)['data']['references']==rows
    peer.call(item,'PATCH',changes([second],3))
    assert client.call(item)['data']['references']==[second]
    peer.call(item,'PATCH',changes([],4))
    assert client.call(item)['data']['references']==[]
    client.call(item,'DELETE',dict(versions={one:5}))
    assert peer.call(other)['data']['references'][0]==foreign
    peer.call(other,'DELETE',dict(versions={two:1}))
    assert sql(f'SELECT COUNT(*) FROM blog_references WHERE article_id={two}')==['2']
    client.call(other+'/restore','POST',dict(versions={two:2}))
    assert peer.call(other)['data']['references'][0]==foreign
    peer.call(other,'DELETE',dict(versions={two:3}))
    peer.call(other+'/force','DELETE',dict(versions={two:4}))
    peer.call(item+'/force','DELETE',dict(versions={one:6}))
    assert sql(f'SELECT COUNT(*) FROM blog_references WHERE article_id IN ({one},{two})')==['0']
    print('HasMany identity, ordering, dependent rules and atomic rollback PASS',flush=True)


def check_tree_order(client, peer, sql, resource='blog-categories'):
    table, owner, label, ability = {
        'blog-categories': ('blog_categories', 'author_id', 'name', 'blog.category.update'),
        'cms-sections': ('cms_sections', 'owner_id', 'title', 'cms.section.update'),
    }[resource]
    endpoint=resource+'/reorder'
    def create(name,parent=0):
        return client.call(resource,'POST',{label: name, 'parent_id': parent},201)['data']['id']
    parent=create('Order')
    first,second,third=[create('Node '+i,parent) for i in 'ABC']
    def snapshot():
        return [(i['id'],i['revision']) for i in peer.call(resource+'?tree=1')['data'] if i['parent_id']==parent]
    def payload(ids,v=1):
        return dict(ids=ids,parent=parent,versions={str(i):v for i in ids})
    baseline=[first,second,third]
    assert snapshot()==[(i,1) for i in baseline]
    body=payload(baseline[::-1])
    client.call(endpoint,'POST',payload([first,second,first]),422)
    client.call(endpoint,'POST',dict(body,versions={}),422)
    client.call(endpoint,'POST',dict(body,position=99),422)
    client.call(endpoint,'POST',payload([first,second]),409)
    client.call(endpoint,'POST',payload([first,second,parent]),409)
    sql(f"INSERT INTO {table}({owner},{label},parent_id) VALUES(2,'Hidden order',{parent})")
    hidden=int(sql(f"SELECT id FROM {table} WHERE {label}='Hidden order'")[0])
    peer.call(endpoint,'POST',payload([first,second,hidden]),409)
    assert snapshot()==[(i,1) for i in baseline]
    role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'")
    peer.call(endpoint,'POST',body,403)
    sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')")
    win=race_updates(client,peer,endpoint,[body,payload([second,first,third])],200,'POST')
    assert snapshot()==[(i,2) for i in win['ids']]
    peer.call(endpoint,'POST',body,409)
    assert sql(f'SELECT revision FROM {table} WHERE id={hidden}')==['1']
    fourth=create('Additional',parent)
    client.call(endpoint,'POST',payload(baseline,2),409)
    assert snapshot()==[(i,2) for i in win['ids']]+[(fourth,1)]
    sql(f'DELETE FROM {table} WHERE id={hidden}')
    for i in baseline+[fourth,parent]:
        client.call(f'{resource}/{i}','DELETE',dict(versions={str(i):2 if i in baseline else 1}))
    print(resource, 'Sibling reorder, permissions, exact sets, stale and competing submissions PASS',flush=True)


def check_selects(client,peer,sql,driver):
    def create(resource,**data):
        return client.call(resource,'POST',data,201)['data']['id']

    def drop(resource,key,expected=200):
        peer.call(f'{resource}/{key}','DELETE',dict(versions={str(key):1}),expected)

    tags='blog-tags'
    categories='blog-categories'
    resource='blog-articles'
    options=resource+'/options/'
    parent=create(categories,name='Guides')
    category=create(categories,name='Books',parent_id=parent)
    a,b,c=[create(tags,name='Lookup '+letter) for letter in 'ABC']
    sql("INSERT INTO blog_tags(author_id,name) VALUES (2,'Lookup Hidden')")
    other,=sql("SELECT id FROM blog_tags WHERE name='Lookup Hidden'")
    sql("INSERT INTO blog_categories(author_id,name) VALUES (2,'Private')")
    hidden,=sql("SELECT id FROM blog_categories WHERE name='Private'")
    assert peer.call(options+'category_id?search=Books')['data']==[dict(id=category,label='Books')]
    assert peer.call(options+'category_id?search=Private')['data']==[]
    branches=options+'category_id?parent='
    def level(key):
        return peer.call(branches+str(key))['data']
    root_row=dict(id=parent,label='Guides',has_children=True)
    assert root_row in level(0)
    assert level(parent)==[dict(id=category,label='Books',has_children=False)]
    assert level(category)==[]
    peer.call(branches+str(hidden),expected=404)
    peer.call(branches+'9223372036854775807',expected=404)
    for invalid in ('-1','01','false','9223372036854775808'):
        peer.call(branches+invalid,expected=422)
    peer.call(options+'category_id?parent[]=1',expected=422)
    peer.call(options+'tag_ids?parent=0',expected=422)
    other_branch=create(categories,name='Archive',parent_id=parent)
    leaf=create(categories,name='Inside',parent_id=other_branch)
    assert level(other_branch)==[dict(id=leaf,label='Inside',has_children=False)]
    assert peer.call(branches+str(parent)+'&page=2&per_page=1')['data']==[dict(id=category,label='Books',has_children=False)]
    assert peer.call(branches+str(parent)+'&search=Inside')['data']==[]
    assert peer.call(options+'category_id?search=Inside')['data']==[dict(id=leaf,label='Inside')]
    sql(f'UPDATE blog_categories SET author_id=2 WHERE id={leaf}')
    assert not any(i['has_children'] for i in level(parent))
    assert level(other_branch)==[]
    sql(f'UPDATE blog_categories SET author_id=1 WHERE id={leaf}')
    drop(categories,leaf)
    drop(categories,other_branch)
    assert peer.call(options+'tag_ids?search=')['meta']['total']==3
    peer.call(options+'tag_ids?search[]=bad',expected=422)
    page=peer.call(options+'tag_ids?search=Lookup&page=2&per_page=1')
    assert page['meta']['total']==3 and page['data']==[dict(id=b,label='Lookup B')],page
    peer.call(options+'bad',expected=404)
    peer.call(options+'tag_ids?per_page=101',expected=422)
    body=dict(title='Lookup draft',content='Original')
    for bad in [dict(tag_ids=[a,a]),dict(tag_ids=[str(a)]),dict(tag_ids=None),dict(tag_ids=[int(other)]),
                dict(tag_ids=list(range(1,14))),dict(category_id=int(hidden)),dict(category_id=0),dict(category_id=[category])]:
        peer.call(resource,'POST',dict(body,**bad),422)
    assert not sql("SELECT id FROM blog_articles WHERE title='Lookup draft'")
    # 同一版本的整单替换只能成功一次，不能混用两个进程写入的关联或历史。
    race=create(resource,title='Race',content='Original',tag_ids=[a,b],
                category_id=parent,references=[dict(kind='book',title='Source')])
    path=f'{resource}/{race}'
    child,=client.call(path)['data']['references']
    def edit(title,section,labels,reverse):
        parts=[dict(child,title=title),dict(title=title+' extra',kind='book',url=None)]
        return dict(versions={str(race):1},title=title,category_id=section,
                    tag_ids=labels,references=parts[::-1] if reverse else parts)
    winning=race_updates(client,peer,path,[edit('Left',category,[a],True),
                                          edit('Right',None,[b,c],False)],200,'PATCH')
    latest=client.call(path)['data']
    assert latest==peer.call(path)['data']
    assert latest['revision']==2
    for field in ('title','category_id','tag_ids'):
        assert latest[field]==winning[field],(field,latest,winning)
    assert len(latest['references'])==2
    for actual,written in zip(latest['references'],winning['references'],strict=True):
        assert all(actual[name]==expected for name,expected in written.items()), (actual,written)
    assert sql(f'SELECT title FROM blog_article_revisions WHERE article_id={race} ORDER BY revision')==['Race',winning['title']]
    peer.call(path,'DELETE',dict(versions={str(race):2}))
    client.call(path+'/force','DELETE',dict(versions={str(race):3}))
    print('Concurrent parent, foreign key, pivot, ordered children and revision snapshot PASS',flush=True)
    key=create(resource,**body,tag_ids=[b,a],category_id=category,references=[dict(kind='book',title='Guide')])
    item=f'{resource}/{key}'
    def change(version,**data):return dict(versions={str(key):version},**data)
    initial=peer.call(item)
    assert initial['related']['category_id']==[dict(id=category,label='Books')]
    assert initial['related']['tag_ids']==[dict(id=a,label='Lookup A'),dict(id=b,label='Lookup B')]
    assert initial['data']['tag_ids']==[a,b] and initial['data']['category_id']==category
    query=f'?related[category_id]={category}&related[tag_ids]={a}'
    assert [row['id'] for row in peer.call(resource+query)['data']]==[key]
    assert not client.call(resource+query+'&match[title]=missing')['data']
    assert not peer.call(resource+f'?related[category_id]={parent}')['data']
    assert 'Lookup draft' in exported_grid(client,resource,query)
    assert 'Lookup draft' not in exported_grid(client,resource,f'?related[tag_ids]={c}')
    # 网址中的裸 + 解码为空格，框架会去掉首尾空白。字面加号须用 %2B。
    assert peer.call(resource+f'?related[category_id]=+{category}+')['data'][0]['id']==key
    for bad in ['related=1','related[tag_ids]=0','related[category_id]=%2B1','related[tag_ids][]=1',
                'related[tag_ids]=9223372036854775808','related[title]=1','related[tag_ids]=01']:
        peer.call(resource+'?'+bad,expected=422)
    assert not peer.call(options+f'tag_ids?filter=1&id={other}')['data']
    peer.call(options+'tag_ids?filter=0',expected=422)
    # 版本历史在主记录、子项和中间表之后落库。故意使最后一步失败，验证整单一起回滚。
    history = 'blog_article_revisions'
    if driver == 'sqlite':
        sql(f"CREATE TRIGGER reject_history BEFORE INSERT ON {history} "
            "BEGIN SELECT RAISE(ABORT, 'fixture'); END")
    elif driver == 'mysql':
        sql(f"CREATE TRIGGER reject_history BEFORE INSERT ON {history} FOR EACH ROW "
            "SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='fixture'")
    else:
        sql("CREATE FUNCTION history_failure() RETURNS trigger LANGUAGE plpgsql "
            "AS $$ BEGIN RAISE EXCEPTION 'fixture'; END; $$")
        sql(f"CREATE TRIGGER reject_history BEFORE INSERT ON {history} "
            "FOR EACH ROW EXECUTE FUNCTION history_failure()")
    try:
        def counts():
            return [sql(f'SELECT COUNT(*) FROM {table}') for table in
                    ('blog_articles','blog_references','blog_article_tag','admin_media_references',history)]

        baseline=counts()
        attempt=dict(title='Rejected history',category_id=parent,tag_ids=[c],cover_id=1,attachment_ids=[1],
                     references=[dict(kind='book',title='Replacement')])
        peer.call(resource,'POST',dict(content='Rollback',**attempt),500)
        assert counts()==baseline
        peer.call(item,'PATCH',change(1,**attempt),500)
        assert counts()==baseline
        restored=client.call(item)
        assert restored['data']==initial['data'] and restored['related']==initial['related']
    finally:
        sql('DROP TRIGGER reject_history' + (f' ON {history}' if driver=='pgsql' else ''))
        if driver=='pgsql':
            sql('DROP FUNCTION history_failure()')
    print('Late history failure rolls back create, parent, version, links and children PASS',flush=True)
    drop(tags,b,409)
    drop(categories,category,409)
    peer.call(item,'PATCH',change(1,title='Another',tag_ids=[c],references=[dict(id=999999,kind='book',title='Invalid')]),422)
    assert client.call(item)['data']==initial['data']
    client.call(item,'PATCH',change(1,tag_ids=[int(other)],references=[]),422)
    assert peer.call(item)['data']==initial['data']
    role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability IN ('blog.article.create','blog.article.update')")
    try:
        peer.call(options+'tag_ids',expected=403)
        assert peer.call(options+f'tag_ids?filter=1&id={a}')['data']==[dict(id=a,label='Lookup A')]
        assert client.call(resource+query)['meta']['total']==1
        peer.call(item,'PATCH',change(1,tag_ids=[]),403)
    finally:
        for ability in ['blog.article.create','blog.article.update']:
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')")
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.tag.view_any'")
    try:
        peer.call(options+'tag_ids',expected=403)
        peer.call(options+'tag_ids?filter=1',expected=403)
        client.call(resource+query,expected=422)
        snapshot=client.call(item)
        assert 'tag_ids' not in snapshot['data'] and 'tag_ids' not in snapshot['related']
        assert [s['name'] for s in peer.call('schemas/'+resource)['data']['selects']]==['category_id','cover_id','attachment_ids']
        def groups():
            return {s['name']:s['fields'] for s in peer.call('schemas/'+resource)['data']['sections']}
        assert groups()['organize']==['category_id']
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.category.view_any'")
        try:
            assert 'organize' not in groups()
        finally:
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.category.view_any')")
        peer.call(item,'PATCH',change(1,tag_ids=[]),403)
        client.call(item,'PATCH',change(1,title='Still linked'))
    finally:
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.tag.view_any')")
    assert peer.call(item)['data']['tag_ids']==[a,b]
    sql(f'UPDATE blog_tags SET author_id=2 WHERE id={b}')
    assert 'tag_ids' not in peer.call(item)['data']
    assert not peer.call(resource+f'?related[tag_ids]={b}')['data']
    assert 'Lookup draft' not in exported_grid(client,resource,f'?related[tag_ids]={b}')
    sql(f'UPDATE blog_categories SET author_id=2 WHERE id={category}')
    assert not peer.call(resource+query)['data']
    sql(f'UPDATE blog_categories SET author_id=1 WHERE id={category}')
    client.call(item,'PATCH',change(2,tag_ids=[]),422)
    sql(f'UPDATE blog_tags SET author_id=1 WHERE id={b}')
    peer.call(item,'PATCH',change(2,tag_ids=[c,b],category_id=None))
    client.call(item,'PATCH',change(2,tag_ids=[]),409)
    changed=client.call(item)['data']
    assert changed['tag_ids']==[b,c] and changed['category_id'] is None
    drop(tags,a)
    drop(categories,category)
    drop(categories,parent)
    peer.call(item,'PATCH',change(3,tag_ids=[]))
    assert not sql(f'SELECT tag_id FROM blog_article_tag WHERE article_id={key}')
    peer.call(item,'PATCH',change(4,tag_ids=[b]))
    client.call(item,'DELETE',change(5))
    assert not peer.call(resource+f'?related[tag_ids]={b}')['data']
    assert peer.call(resource+f'/trash?related[tag_ids]={b}')['data'][0]['id']==key
    print('Scoped relation filters, read-only candidates, Excel, trash and revocation PASS',flush=True)
    drop(tags,b,409)
    peer.call(item+'/restore','POST',change(6))
    assert client.call(item)['data']['tag_ids']==[b]
    peer.call(item,'DELETE',change(7))
    # 独立模块仍引用该记录。物理删除受阻时，前面的明细和关联清理必须一起回滚。
    column_type = 'BIGINT UNSIGNED' if driver == 'mysql' else 'BIGINT'
    sql(f'CREATE TABLE external_links (article_id {column_type} NOT NULL, '
        'FOREIGN KEY (article_id) REFERENCES blog_articles(id))')
    try:
        sql(f'INSERT INTO external_links VALUES ({key})')
        response = client.call(item+'/force','DELETE',change(8),409)
        assert 'external_links' not in json.dumps(response)
        assert sql(f'SELECT revision FROM blog_articles WHERE id={key}') == ['8']
        assert sql(f'SELECT tag_id FROM blog_article_tag WHERE article_id={key}') == [str(b)]
        assert sql(f'SELECT title FROM blog_references WHERE article_id={key}') == ['Guide']
    finally:
        sql('DROP TABLE external_links')
    print('External foreign key returns 409 and restores links and child rows PASS',flush=True)
    client.call(item+'/force','DELETE',change(8))
    assert not sql(f'SELECT tag_id FROM blog_article_tag WHERE article_id={key}')
    drop(tags,b)
    drop(tags,c)
    sql(f'DELETE FROM blog_tags WHERE id={int(other)}')
    sql(f'DELETE FROM blog_categories WHERE id={int(hidden)}')
    print('Single and multiple selects, scoped search, rollback, revocation and detach PASS',flush=True)


def check_private_media(client,peer,sql,payload,headers):
    resource='blog-articles'
    opts=resource+'/options/'
    def extra():
        with client.http.open(urllib.request.Request(client.base+'media',payload,headers),timeout=5) as response:
            assert response.status==201
            return json.load(response)['data']['id']
    second=extra()
    schema='schemas/'+resource
    choices={s['name']:s for s in peer.call(schema)['data']['selects']}
    assert choices['cover_id']['thumbnail'] and 'thumbnail' not in choices['attachment_ids']
    assert choices['cover_id']['media']=='image' and not choices['cover_id']['many']
    assert choices['attachment_ids']['media']=='file' and choices['attachment_ids']['max']==8
    assert choices['attachment_ids']['upload']
    assert {r['id'] for r in peer.call(opts+'cover_id')['data']}=={1,second}
    data=dict(title='Private attachments',content='Draft',cover_id=1,attachment_ids=[1,second])
    for bad in [dict(cover_id=[1]),dict(attachment_ids=1),dict(attachment_ids=[1,1]),
                dict(cover_id=99999),dict(attachment_ids=list(range(1,10)))]:
        peer.call(resource,'POST',dict(data,**bad),422)
    # 同一账号具有全库管理权，但绑定仍须逐项核对归属和类型。
    sql(f"UPDATE admin_media SET user_id=2 WHERE id={second}")
    assert [r['id'] for r in peer.call(opts+'attachment_ids')['data']]==[1]
    peer.call(resource,'POST',data,422)
    sql(f"UPDATE admin_media SET user_id=1,mime='application/pdf' WHERE id={second}")
    peer.call(resource,'POST',dict(data,cover_id=second),422)
    assert [r['id'] for r in peer.call(opts+'cover_id')['data']]==[1]
    sql(f"UPDATE admin_media SET mime='image/png' WHERE id={second}")
    key=client.call(resource,'POST',data,201)['data']['id']
    path=f'{resource}/{key}'
    def change(n,**values):return dict(values,versions={str(key):n})
    def refs():return sql("SELECT COUNT(*) FROM admin_media_references WHERE settings_group LIKE '@r:%'")
    assert refs()==['3']
    linked=peer.call(path)
    assert linked['data']['attachment_ids']==[1,second] and linked['data']['cover_id']==1
    assert linked['related']['cover_id']==[dict(id=1,label='file.png')]
    def list_item():
        return next(item for item in peer.call(resource+'?search=Private')['data'] if item['id']==key)
    assert list_item()['cover_id']==1 and 'attachment_ids' not in list_item()
    sql("UPDATE admin_media SET user_id=99999 WHERE id=1")
    try:
        assert 'cover_id' not in list_item()
    finally:
        sql("UPDATE admin_media SET user_id=1 WHERE id=1")
    sql("UPDATE admin_media SET mime='text/plain' WHERE id=1")
    try:
        assert 'cover_id' not in list_item()
    finally:
        sql("UPDATE admin_media SET mime='image/png' WHERE id=1")
    assert all(set(r['references'])=={'@resource'} for r in client.call('media?usage=used')['data'])
    for media_id in (1,second):
        peer.call(f'branding/{media_id}',expected=404)
        peer.call(f'media/{media_id}','DELETE',expected=409)
    role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.media.view'")
    try:
        peer.call(opts+'cover_id',expected=403)
        assert 'cover_id' not in list_item()
        peer.call(path,'PATCH',change(1,cover_id=None),403)
        limited=peer.call(path)
        for name in ('cover_id','attachment_ids'):
            assert name not in limited['data'] and name not in limited['related']
            assert name not in {s['name'] for s in peer.call(schema)['data']['selects']}
        assert refs()==['3']
    finally:
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'admin.media.view')")
    peer.call(path,'PATCH',change(1,cover_id=second,attachment_ids=[]))
    assert refs()==['1']
    client.call(path,'PATCH',change(1,cover_id=None),409)
    assert peer.call(path)['data']['cover_id']==second
    assert list_item()['cover_id']==second
    client.call(path,'DELETE',change(2))
    peer.call(f'media/{second}','DELETE',expected=409)
    client.call(path+'/restore','POST',change(3))
    assert peer.call(path)['data']['cover_id']==second
    assert list_item()['cover_id']==second
    client.call(path,'DELETE',change(4))
    client.call(path+'/force','DELETE',change(5))
    assert refs()==['0']
    peer.call(f'media/{second}','DELETE',expected=204)
    print('Private cover, attachments, role revocation, unused files, trash and purge PASS',flush=True)


def check_draft_history(client, peer, sql):
    original = dict(title='Initial', content='private-old-body', summary=None)
    key = str(client.call('blog-articles', 'POST', original, 201)['data']['id'])
    other = str(peer.call('blog-articles', 'POST', dict(title='Other',content='Other body'), 201)['data']['id'])
    path = 'blog-articles/' + key
    action = path + '/actions/restore'
    history = f'blog_article_revisions WHERE article_id={key}'
    def restore(n, source=1):return dict(versions={key:n}, source_revision=source)
    client.call(path,'PATCH',dict(versions={key:1},title='Second',content='next',summary='new'))
    assert 'history' not in peer.call(path)
    detail=peer.call(path+'?blocks=1')
    timeline=detail['blocks']
    entries=detail['history']
    assert [(i['event'],i['status']) for i in entries]==[
        ('admin.api.blog-articles.update',200),('admin.api.blog-articles.store',201)],entries
    assert all(set(i)=={'id','event','actor','created_at','status','action'} for i in entries)
    assert not set(i['id'] for i in entries).intersection(
        i['id'] for i in peer.call('blog-articles/'+other+'?blocks=1')['history'])
    assert 'private-old-body' not in json.dumps(entries)
    assert 'targets' not in peer.call('audit?event=admin.api.blog-articles.store')['data']['items'][0]
    assert len(timeline)==1 and timeline[0]['type']=='timeline'
    assert set(timeline[0])=={'type','title','items'}
    assert all(len(item)==2 and item[1] for item in timeline[0]['items'])
    assert [i[0] for i in timeline[0]['items']]==['#2','#1'], timeline
    assert 'private-old-body' not in json.dumps(timeline)
    peer.call(action,'POST',restore(1),409)
    peer.call(action,'POST',restore(2,2),422)
    peer.call(action,'POST',dict(restore(2),author_id=2),422)
    assert peer.call(path)['data']['revision']==2
    role,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.audit.view'")
    peer.call('audit',expected=403)
    owned=peer.call('me/activity?module=blog-articles')['data']['items']
    actor=str(peer.call('me')['data']['id'])
    assert owned and all(r['actor']==actor for r in owned)
    restricted=peer.call(path+'?blocks=1')
    assert 'history' not in restricted and restricted['blocks']==timeline
    sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'admin.audit.view')")
    for ability in ['blog.article.update','blog.article.restore']:
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}'")
        names = [item['name'] for item in peer.call('schemas/blog-articles')['data']['custom']]
        assert names==([] if ability=='blog.article.update' else ['move_category','submit']), names
        peer.call(action,'POST',restore(2),403)
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'{ability}')")
    race_updates(client,peer,action,[restore(2),restore(2)],200,'POST')
    restored=client.call(path+'?blocks=1')
    assert restored['data']==dict(original,id=int(key),revision=3,author='Fixture',references=[],tag_ids=[],category_id=None,cover_id=None,attachment_ids=[]),restored
    assert restored['blocks'][0]['items'][0][0]=='#3 ← #1'
    assert len(restored['history'])==3 and restored['history'][0]['action']=='restore',restored['history']
    assert sql(f'SELECT COUNT(*) FROM {history}')==['3']
    # 同版本号在别的文章存在时也不能跨记录恢复。缺少来源不能推进版本。
    sql(f'DELETE FROM {history} AND revision=1')
    peer.call(action,'POST',restore(3),404)
    assert client.call(path)['data']['revision']==3
    client.call(action,'POST',restore(3,2))
    assert client.call(path)['data']['summary']=='new'
    for n in range(4,23):
        peer.call(path,'PATCH',dict(title=f'Edit {n}',versions={key:n}))
    snapshot=client.call(path+'?blocks=1')
    recent=snapshot['blocks'][0]['items']
    ids=[entry['id'] for entry in snapshot['history']]
    assert len(ids)==20 and ids==sorted(set(ids),reverse=True)
    print('Resource history, actor, projection, live revocation and latest 20 PASS',flush=True)
    assert [r[0] for r in recent]==[f'#{i}' for i in range(23,4,-1)]+['#4 ← #2'], recent
    assert sql(f'SELECT COUNT(*) FROM {history}')==['22']
    peer.call(action,'POST',restore(23,2))
    assert client.call(path)['data']['title']=='Second'
    peer.call(path,'DELETE',dict(versions={key:24}))
    assert int(sql(f'SELECT COUNT(*) FROM {history}')[0])>=23
    peer.call(path+'/force','DELETE',dict(versions={key:25}))
    assert sql(f'SELECT COUNT(*) FROM {history}')==['0']
    assert sql(f'SELECT COUNT(*) FROM blog_article_revisions WHERE article_id={other}')==['1']
    client.call('blog-articles/'+other,'DELETE',dict(versions={other:1}))
    print('Draft history, restoration race and permission changes PASS',flush=True)


def check_search_columns(client, peer, sql):
    resource = 'blog-articles'
    term = 'Needle347'
    sql("INSERT INTO blog_articles(author_id,title,summary,content) VALUES "
        "(2,'Outside author','Needle347','Other body'),(1,'Body only',NULL,'Needle347')")
    def post(title, summary):
        return client.call(resource,'POST',dict(title=title,summary=summary,content='Body'),201)['data']['id']
    one = post('First', term)
    two = post(term, term)
    path = '?search=needle347&sort=id'
    rows = peer.call(resource+path)
    assert rows['meta']['total']==2 and [r['id'] for r in rows['data']]==[one,two],rows
    assert peer.call(resource+path+'&per_page=1&page=2')['data'][0]['id']==two
    narrowed=path+'&match[summary]=NeedLe&match[title]=irs'
    result=peer.call(resource+narrowed)
    assert result['meta']['total']==1 and result['data'][0]['id']==one
    assert not peer.call(resource+narrowed+f'&min[id]={two}')['data']
    assert [r['id'] for r in peer.call(resource+'?match[title]=needle347')['data']]==[two]
    assert peer.call(resource+'?match[summary]=needle347')['meta']['total']==2
    assert 'First' not in exported_grid(peer,resource,path+'&match[title]=needle347')
    assert peer.call(resource+narrowed+'&match_mode=all')['meta']['total']==1
    either=narrowed+'&match_mode=any'
    assert [r['id'] for r in peer.call(resource+either)['data']]==[one,two]
    assert [r['id'] for r in peer.call(resource+either+f'&min[id]={two}')['data']]==[two]
    assert not peer.call(resource+either.replace('search=needle347','search=absent-347'))['data']
    union=exported_grid(peer,resource,either)
    assert 'First' in union and 'Outside author' not in union and 'Body only' not in union
    for bad in ['match_mode=any','match_mode[any]=1&match[title]=irs','match_mode=or&match[title]=irs',
                'match_mode=any&match[title]=irs&match[content]=Body','match=bad','match[title][]=x','match[content]=Body','match[summary]='+'a'*513,'match[id]=1']:
        peer.call(resource+'?'+bad,expected=422)
    bounds = f'&min[id]={two}&max[id]={two}'
    exact = peer.call(resource+path+bounds)
    assert exact['meta']['total']==1 and exact['data'][0]['id']==two
    assert 'First' not in exported_grid(peer,resource,path+bounds)
    assert peer.call(resource+path+'&max[id]='+str(one))['data'][0]['id']==one
    assert not peer.call(resource+'?min[id]=9223372036854775807')['data']
    for bad in ['max[id]=9223372036854775808','max[id]=01','min[id]=0.1','min=1','min[title]=1',
                'max[id][]=1','min[id]=5&max[id]=4','max[revision]=3']:
        peer.call(resource+'?'+bad,expected=422)
    sheet = exported_grid(peer,resource,path)
    assert 'First' in sheet and 'Outside author' not in sheet and 'Body only' not in sheet
    client.call(f'{resource}/{one}','DELETE',dict(versions={str(one):1}))
    assert [r['id'] for r in peer.call(resource+path)['data']]==[two]
    assert [r['id'] for r in peer.call(resource+'/trash'+path)['data']]==[one]
    assert not peer.call(resource+'/trash'+path+bounds)['data']
    assert [r['id'] for r in peer.call(resource+either)['data']]==[two]
    assert [r['id'] for r in peer.call(resource+'/trash'+either)['data']]==[one]
    print('Grouped OR respects scope, global query, ranges, trash and spreadsheet PASS',flush=True)
    assert peer.call(resource+'/trash'+narrowed)['data'][0]['id']==one
    assert not peer.call(resource+narrowed)['data']
    print('Authorized individual column AND filters, scoped totals, trash and Excel PASS',flush=True)
    print('Inclusive ranges, invalid inputs, integer bounds, scoped Excel and trash PASS',flush=True)
    client.call(resource+'?search[]=bad',expected=422)
    print('Multi-column search, scoped totals, export and trash PASS',flush=True)


def check_summary_fields(client,peer,sql):
    resource='blog-articles'
    read='blog.article.fields.summary.read'
    write='blog.article.fields.summary.write'
    ident,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
    def revoke(key):sql(f"DELETE FROM admin_role_permissions WHERE role_id={ident} AND ability='{key}'")
    def restore(key):sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({ident},'{key}')")
    def schema():return peer.call('schemas/'+resource)['data']
    values=dict(title='Field policy',summary='Limited summary',content='Body')
    record=client.call(resource,'POST',values,201)['data']['id']
    link=f'{resource}/{record}'
    try:
        assert 'summary' in schema()['writable'] and peer.call(link)['data']['summary']==values['summary']
        revoke(write)
        assert 'summary' in schema()['grid'] and 'summary' not in schema()['writable']
        peer.call(link,'PATCH',dict(title='Not committed',summary=None,versions={str(record):1}),403)
        peer.call(link,'PATCH',dict(title='Changed title',versions={str(record):1}))
        assert client.call(link)['data']['summary']==values['summary']
        assert not schema()['custom']
        peer.call(link+'/actions/submit','POST',dict(versions={str(record):2}),403)
        assert peer.call(link)['data']['revision']==2
        peer.call(link+'/actions/restore','POST',dict(versions={str(record):2},source_revision=1),403)
        revoke(read);restore(write)
        assert not schema()['custom']
        peer.call(link+'/actions/submit','POST',dict(versions={str(record):2}),403)
        assert peer.call(link)['data']['revision']==2
        peer.call(link+'/actions/restore','POST',dict(versions={str(record):2},source_revision=1),403)
        assert 'summary' not in schema()['grid'] and 'summary' not in schema()['form']['properties']
        assert 'summary' not in peer.call(link)['data'] and 'summary' not in peer.call(resource)['data'][0]
        assert 'summary' not in exported_grid(peer,resource)
        peer.call(resource+'?match[summary]=Limited',expected=422)
        peer.call(resource+'?match_mode=any&match[title]=a&match[summary]=Limited',expected=422)
        assert 'summary' not in schema()['search_columns']
        assert peer.call(resource+'?search=Limited')['meta']['total']==0
        assert not peer.call(resource+'?search=Limited')['data']
        assert 'Limited' not in exported_grid(peer,resource,'?search=Limited')
        peer.call(resource,'POST',values,403)
        peer.call(link,'PATCH',dict(summary='No',versions={str(record):2}),403)
        restore(read)
        assert values['summary'] in exported_grid(peer,resource)
        assert peer.call(resource+'?match[summary]=Limited')['data'][0]['id']==record
        assert peer.call(resource+'?search=Limited')['data'][0]['id']==record
        assert client.call(link)['data']['summary']==values['summary']
        peer.call(link,'PATCH',dict(summary='Allowed',versions={str(record):2}))
        assert client.call(link)['data']['summary']=='Allowed'
    finally:
        client.call(link,'DELETE',dict(versions={str(record):client.call(link)['data']['revision']}))
    print('Field grants, Excel projection, stale JSON and cross-node changes PASS')


def department_access(client, peer, writer, role, department, child, alternate, member, sql):
    """同名部门兼任不能维持原岗位权限。调岗前后复用登录会话和记录链接。"""
    path = f'roles/{role}'
    current, = client.call('roles?search=review_qa')['data']
    original = {key: current[key] for key in ('name', 'code', 'description', 'abilities')}
    resources = {'blog-articles': 'blog.article', 'forum-topics': 'forum.topic'}
    excel = 'admin.users.export' in client.call('me')['data']['abilities']
    actions = ['view_any', 'view', 'update', 'delete', 'create']
    if excel:
        actions.append('export')
    granted = [f'{prefix}.{action}' for prefix in resources.values() for action in actions]
    changed = dict(original, abilities=sorted(original['abilities'] + granted))
    client.call(path, 'PUT', dict(changed, original=original))
    assert set(granted) <= set(writer.call('me')['data']['abilities'])

    def scope(name, op, mode, ids=()):
        client.call(path + '/scopes', 'PUT', dict(
            operation=op, resource=name, mode=mode, departments=list(ids)), 204)

    def check(name, available):
        for operation, actions in [('read', ['view_any', 'view']), ('write', ['update', 'delete'])]:
            result = peer.call('roles/scopes/effective/2', 'POST', dict(resource=name, operation=operation))
            assert result['data']['counts'] == dict.fromkeys(actions, int(available)), result
        assert writer.call(name)['meta']['total'] == int(available)
        assert writer.call('dashboard')['data']['counts'][name] == int(available)
        if excel:
            assert ('Team transfer' in exported_grid(writer, name)) == available

    post = client.call('organization/positions', 'POST',
                       dict(name='下级协作岗', department_id=child), 201)['data']['id']
    client.call(f'organization/members/1/{child}/{post}', 'PUT', {}, 403)
    subordinate = f'organization/members/{member}/{child}/{post}'
    client.call(subordinate, 'PUT', {}, 204)
    links = {}
    for resource in resources:
        preview = 'roles/scopes/preview/2?resource=' + resource + '&operation=read'
        # 预览的是数据范围允许的所有者。资源层还要按实际业务条件取交集。
        owners = [int(row) for row in sql('SELECT id FROM users ORDER BY id')]
        assert len(owners) > 2
        writer.call(preview, expected=403)
        for mode, expected in [('all', owners), ('own', [2]), ('department', [2]), ('department_tree', [2, member])]:
            scope(resource, 'read', mode)
            assert sorted(row['id'] for row in peer.call(preview)['data']) == expected
        for operation in ['read', 'write']:
            scope(resource, operation, 'selected', [department])
        payload = dict(title='Team transfer', content='Department fixture')
        if resource == 'forum-topics':
            payload['kind'] = 'discussion'
        key = writer.call(resource, 'POST', payload, 201)['data']['id']
        link = f'{resource}/{key}'
        links[resource] = (link, key, payload)
        assert writer.call(link)['data']['revision'] == 1
        check(resource, True)
        for mode in ('own', 'all'):
            scope(resource, 'read', mode)
            check(resource, True)
        scope(resource, 'read', 'selected', [department])
        print('All, own, department, subtree and selected owners PASS', resource, flush=True)
    client.call(subordinate, 'DELETE', expected=204)
    client.call(f'organization/positions/{post}', 'DELETE', expected=204)

    def after_move():
        for name, (link, key, payload) in links.items():
            assert sql(f'SELECT COUNT(*) FROM admin_assignments WHERE user_id=2 AND department_id={alternate}') == ['1']
            check(name, False)
            writer.call(link, expected=404)
            stamp = {'versions': {str(key): 1}}
            writer.call(link, 'PATCH', dict(stamp, title='Stale tab'), 404)
            writer.call(link, 'DELETE', stamp, 404)
            writer.call(name, 'POST', payload, 403)
            for operation in ['read', 'write']:
                scope(name, operation, 'selected', [alternate])
            check(name, True)
            saved = writer.call(link)['data']
            assert saved['revision'] == 1 and saved['title'] == payload['title']
            writer.call(link, 'PATCH', dict(stamp, title='Transferred'))
            assert writer.call(link)['data']['revision'] == 2
            for operation in ['read', 'write']:
                scope(name, operation, 'inherit')
        client.call(path, 'PUT', dict(original, original=changed))
        for name, (link, _, _) in links.items():
            writer.call(link, expected=403)
            writer.call(name, expected=403)
            assert name not in writer.call('dashboard')['data']['counts']
        print('Department tree, same-name transfer, dashboard, exports and stale links PASS', flush=True)

    return after_move


def groups_and_scopes(client, peer, member, role, sql, require_modules):
    groups = 'roles/groups'
    original = dict(name='Editorial', code='editorial', description='Team', enabled=True)
    source = client.call(groups, 'POST', original, 201)['data']['id']
    target = peer.call(groups, 'POST', dict(original, name='Archive', code='archive'), 201)['data']['id']
    item, archive = [f'{groups}/{key}' for key in (source, target)]
    members = {'ids': [1, 2]}
    client.call(item + '/members', 'PUT', members, 204)
    member.call(groups, expected=403)
    member.call(item + '/members', 'PUT', members, 403)
    member.call('roles/scopes/users', expected=403)
    assert not sql('SELECT role_id FROM admin_role_users WHERE user_id=2')
    result = peer.call(groups + '?page=1&member_id=2&enabled=1&search=EDITORIAL')
    assert result['meta']['total'] == 1 and result['data'] == [dict(original, id=source, members=2)]
    for term in ('_', '%25', '!'):
        assert not peer.call(groups + '?search=' + term)['data']
    winner = race_updates(client, peer, item, [dict(original, original=original, name=name)
                                             for name in ('Revised', 'Edited')], 200)
    assert client.call(groups + '?member_id=2')['data'][0]['name'] == winner['name']
    client.call(item, 'PUT', dict(original, original=original, enabled=False), 409)
    peer.call(archive + '/members', 'PUT', {'ids':[2]}, 204)
    move = item + f'/transfer/{target}'
    client.call(move, 'POST', members, 409)
    assert sorted(row['id'] for row in peer.call(item + '/members')['data']) == [1, 2]
    peer.call(archive + '/members', 'DELETE', {'ids':[2]}, 204)
    client.call(move, 'POST', members, 204)
    assert not peer.call(item + '/members')['data']
    assert peer.call('roles/members?group_id=' + str(target))['meta']['total'] == 1
    events = peer.call('audit?event=admin.api.groups.transfer')['data']['items']
    assert sorted(row['status'] for row in events) == [204, 409]
    scopes = peer.call('roles/scopes')['data']
    excel = 'admin.users.export' in client.call('me')['data']['abilities']
    if require_modules:
        assert {'blog-articles','forum-topics'}.issubset(scopes['custom'])
    for resource in ('blog-articles','forum-topics'):
        if resource not in scopes['custom']:
            continue
        assert 'custom:group' in scopes['custom'][resource]
        sql(f'INSERT INTO admin_role_users(role_id,user_id) VALUES ({role},1)')
        path = f'roles/{role}/scopes'
        policy = dict(operation='read', resource=resource, mode='custom:group', departments=[],
                      original=dict(mode='inherit', departments=[]))
        winner = race_updates(client, peer, path, [policy, dict(policy, mode='own')], 204)
        if winner['mode'] == 'own':
            client.call(path, 'PUT', dict(policy, original=dict(mode='own', departments=[])), 204)
        peer.call(path, 'PUT', dict(policy, mode='own'), 409)
        client.call(path, 'PUT', dict(policy, operation='write'), 204)
        payload = dict(title='  Group access  ' if resource == 'blog-articles' else 'Group access', content='Body omitted from export')
        if resource == 'forum-topics':
            payload['kind'] = 'discussion'
        record = client.call(resource, 'POST', payload, 201)['data']['id']
        link = f'{resource}/{record}'
        initial = peer.call(link)['data']
        assert initial['title'] == 'Group access'
        assert initial['author'] == 'Fixture' and 'author_id' not in initial
        for name, value in [('author','Writer'), ('author_id',2)]:
            client.call(resource,'POST',dict(payload,**{name:value}),422)
            peer.call(link,'PATCH',{name:value,'versions':{str(record):1}},422)
        sql("UPDATE users SET name='Current writer' WHERE id=1")
        try:
            updated = client.call(link)['data']
            assert updated['author'] == 'Current writer' and updated['revision'] == 1
            found, = peer.call(resource+'?search=Group%20access')['data']
            assert found['author'] == updated['author'] and 'author_id' not in found
        finally:
            sql("UPDATE users SET name='Fixture' WHERE id=1")
        key = str(record)
        assert peer.call(link)['data']['revision'] == 1
        assert client.call('schemas/' + resource)['data']['version_column'] == 'revision'
        peer.call(link, 'PATCH', {'title':'Missing'}, 422)
        peer.call(link, 'PATCH', {'title':'Forbidden','revision':9,'versions':{key:1}}, 422)
        winner = race_updates(client, peer, link, [
            {'title':'First editor','versions':{key:1}},
            {'title':'Second editor','versions':{key:1}},
        ], 200, 'PATCH')
        saved = peer.call(link)['data']
        assert saved['title'] == winner['title'] and saved['revision'] == 2, saved
        client.call(link, 'DELETE', {'versions':{key:1}}, 409)
        peer.call(link, 'PATCH', {'title':'Before removal','versions':{key:2}})
        assert client.call(link)['data']['revision'] == 3
        print('Concurrent version check PASS', resource, flush=True)
        if excel:
            ability = 'blog.article' if resource == 'blog-articles' else 'forum.topic'
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'{ability}.view_any')")
            member.call(resource)
            member.call(resource + '/export', 'POST', {}, 403)
            sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='{ability}.view_any'")
            sheet = exported_grid(peer, resource)
            assert 'Before removal' in sheet and 'Fixture' in sheet
            assert 'Body omitted from export' not in sheet and 'author_id' not in sheet and 'Writer' not in sheet
            assert 'Before removal' not in exported_grid(peer, resource, '?search=Other')
        preview = 'roles/scopes/preview/1?operation=read&resource=' + resource
        assert sorted(row['id'] for row in peer.call(preview)['data']) == [1, 2]
        assert peer.call(preview+f'&group_id={target}&search=2')['data']==[{'id':2,'name':'Writer'}]
        assert not peer.call(preview+f'&group_id={source}')['data']
        assert not peer.call(preview+f'&group_id={target}&primary=1')['data']
        client.call(archive + '/members', 'DELETE', {'ids':[1]}, 204)
        assert not peer.call(preview+f'&group_id={target}')['data']
        assert not peer.call(preview)['data']
        assert peer.call(resource)['meta']['total'] == 0
        if excel:
            assert 'Before removal' not in exported_grid(peer, resource)
            log = client.call('audit?event=admin.api.' + resource + '.export')['data']['items']
            assert sorted(row['status'] for row in log) == [200, 200, 200, 403]
            assert 'Before removal' not in json.dumps(log)
        peer.call(link, expected=404)
        if resource=='blog-articles':
            peer.call(link+'?blocks=1',expected=404)
            peer.call(link+'/actions/restore','POST',dict(source_revision=1,versions={key:3}),404)
        peer.call(link, 'PATCH', {'title':'Denied','versions':{key:1}}, 404)
        peer.call(link, 'DELETE', {'versions':{key:1}}, expected=404)
        for operation, expected in [('read', dict(view_any=0,view=0)), ('write',dict(update=0,delete=0))]:
            result = peer.call('roles/scopes/effective/1', 'POST', dict(resource=resource,operation=operation))
            assert result['data']['counts'] == expected
        client.call(archive + '/members', 'PUT', {'ids':[1]}, 204)
        assert peer.call(link)['data']['title'] == 'Before removal'
        if excel:
            assert 'Before removal' in exported_grid(peer, resource)
            print('Scoped Excel PASS', resource)
        for operation in ('read','write'):
            peer.call(path, 'PUT', dict(policy, operation=operation, mode='inherit', original=dict(mode='custom:group', departments=[])), 204)
        sql(f'DELETE FROM admin_role_users WHERE role_id={role} AND user_id=1')
    client.call(item, 'DELETE', expected=204)
    client.call(archive, 'DELETE', expected=409)
    client.call(archive + '/members', 'DELETE', members, 204)
    peer.call(archive, 'DELETE', expected=204)


def revoke_one_device(executable, root, env, sql):
    sessions = dict(env, SESSION_DRIVER='database', SESSION_ENCRYPT='true', CACHE_STORE='array')
    path = 'me/devices'
    with replica(executable, root, sessions) as port, replica(executable, root, sessions) as second:
        owner = Client(port, 'admin', '/api')
        target = Client(second, 'admin', '/api')
        current, device = owner.call(path)['data']['items']
        assert current['current'] and 'device' not in current and not device['current']
        assert len(device['device'])==64 and device['device'] not in sql('SELECT id FROM sessions')
        proof = dict(device=device['device'],current_password='admin-session-fixture')
        survivor = Client(second, 'admin', '/api')
        survivor.call(path,'DELETE',proof,404)
        owner.call(path,'DELETE',dict(proof,current_password='invalid'),422)
        target.call('me')
        # 同一个选择句柄跨进程提交，两次删除只能成功一次。
        other_process = copy(owner)
        other_process.base = survivor.base
        race_updates(owner, other_process, path, [proof,proof], 204, 'DELETE', 404)
        target.call('me',expected=401)
        owner.call(path,'DELETE',proof,404)
        survivor.call('me')
        assert len(owner.call(path)['data']['items'])==2
        events = owner.call('audit?event=admin.api.devices.destroy')['data']['items']
        assert sorted(e['status'] for e in events)==[204,404,404,404,422]
        assert all(secret not in json.dumps(events) for secret in proof.values())


def revoke_team_devices(executable, root, env, sql):
    sessions = dict(env, SESSION_DRIVER='database', SESSION_ENCRYPT='true', CACHE_STORE='array')
    path = 'roles/members/2/devices'
    with replica(executable, root, sessions) as port, replica(executable, root, sessions) as second:
        manager = Client(port, 'admin', '/api')
        peer = Client(second, 'admin', '/api')
        target = Client(second, 'writer', '/api')
        target.call(path, expected=403)
        manager.call('roles/members/1/devices', expected=403)
        manager.call('roles/members/99999/devices', expected=404)
        row, = manager.call(path)['data']['items']
        assert not row['current'] and row['last_activity'] and len(row['device'])==64
        assert row['device'] not in sql('SELECT id FROM sessions')
        proof = dict(devices=[row['device']],current_password='admin-session-fixture')
        peer.call(path,'DELETE',proof,404)
        manager.call(path,'DELETE',dict(proof,current_password='wrong'),422)
        admin,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
        def ability(name, enable):
            if enable:
                sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES ({admin},'admin.sessions.{name}')")
            else:
                sql(f"DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.sessions.{name}'")
        ability('revoke',False)
        assert 'device' not in peer.call(path)['data']['items'][0]
        manager.call(path,'DELETE',proof,403)
        ability('revoke',True)
        ability('view',False)
        manager.call(path,expected=403)
        peer.call(path,'DELETE',proof,403)
        ability('view',True)
        sql(f'INSERT INTO admin_role_users(role_id,user_id) VALUES({admin},2)')
        peer.call(path,expected=403)
        manager.call(path,'DELETE',proof,403)
        sql(f'DELETE FROM admin_role_users WHERE role_id={admin} AND user_id=2')
        target.call('me')
        survivor = Client(port, 'writer', '/api')
        remote = copy(manager)
        remote.base = peer.base
        race_updates(manager,remote,path,[proof,proof],200,'DELETE',404)
        target.call('me',expected=401)
        survivor.call('me')
        another = Client(second, 'writer', '/api')
        handles = [r['device'] for r in peer.call(path)['data']['items']]
        assert len(set(handles))==2
        later = Client(port, 'writer', '/api')
        result = peer.call(path,'DELETE',dict(proof,devices=handles))
        assert result['data']=={'revoked':2,'changed':0}
        survivor.call('me',expected=401)
        another.call('me',expected=401)
        later.call('me')
        assert len(manager.call(path)['data']['items'])==1
        manager.call(path,'DELETE',dict(proof,devices=handles*2),422)
        manager.call('me/other-sessions','DELETE',{'current_password':proof['current_password']},429)
        events = manager.call('audit?event=admin.api.members.devices.destroy')['data']['items']
        assert {e.get('action') for e in events if e['status']==200}=={'revoke_device','revoke_devices'}
        assert sorted((e['revoked'],e['changed']) for e in events if e['status']==200)==[(1,0),(2,0)]
        assert all(e['actor']=='1' and e['user']==2 for e in events)
        assert all(s not in json.dumps(events) for s in [*handles,row['device'],proof['current_password']])


def check_role_copy(client,peer,writer,role,policy):
    def snapshot(row):return {key:row[key] for key in ['name','code','description','abilities']}
    def current():return next(row for row in peer.call('roles?kind=custom')['data'] if row['id']==role)
    old=current()
    assert old['members']==1 and old['scoped'] and old['code']==f'role-{role}'
    path=f'roles/{role}'
    base=dict(name=old['name'],abilities=old['abilities'],original=snapshot(old),code='Review_QA')
    winner=race_updates(client,peer,path,[dict(base,description=note) for note in ('Reviewer','Editor')],200)
    changed,=peer.call('roles?search=REVIEW_QA&kind=custom')['data']
    assert changed['code']=='review_qa' and changed['description']==winner['description']
    assert not peer.call('roles?search=review_qa&kind=builtin')['data']
    revoked=dict(snapshot(changed),original=snapshot(changed),abilities=['admin.access'])
    client.call(path,'PUT',revoked)
    writer.call('media',expected=403)
    peer.call(path,'PUT',dict(snapshot(changed),original=snapshot(changed)),409)
    client.call(path,'PUT',dict(snapshot(changed),original=snapshot(current())))
    writer.call('media')
    group_scope=dict(resource='forum-topics',operation='write',mode='custom:group',departments=[])
    client.call(path+'/scopes','PUT',dict(group_scope,original=dict(mode='inherit',departments=[])),204)
    copy_path=path+'/copy'
    payload=dict(name='二审员',code='second_review',description='仅复核',original=snapshot(old))
    peer.call(copy_path,'POST',payload,409)
    payload['original']=snapshot(changed)
    writer.call(copy_path,'POST',payload,403)
    peer.call(copy_path,'POST',dict(payload,abilities=['admin.access']),422)
    peer.call(copy_path,'POST',dict(payload,code='REVIEW_QA'),409)
    peer.call(copy_path,'POST',dict(payload,code='role-108'),422)
    peer.call(copy_path,'POST',dict(payload,description='x'*501),422)
    winner=race_updates(client,peer,copy_path,[payload,dict(payload,name='另一复核员',code='SECOND_REVIEW')],201,'POST')
    copied,=peer.call('roles?search=second_review')['data']
    target=copied['id']
    assert copied['name']==winner['name'] and not copied['members'] and copied['abilities']==old['abilities'] and copied['scoped']
    rules=client.call('roles/scopes')['data']['rules']
    for scope in [policy,group_scope]:assert dict(role=target,**scope) in rules
    peer.call(f'roles/{target}','DELETE',expected=409)
    client.call(f'roles/{target}/scopes','PUT',dict(policy,mode='inherit',departments=[]),204)
    peer.call(f'roles/{target}','DELETE',expected=409)
    for key in (role,target):
        client.call(f'roles/{key}/scopes','PUT',dict(group_scope,mode='inherit',original=dict(mode='custom:group',departments=[])),204)
    peer.call(f'roles/{target}','DELETE',expected=204)
    rows=peer.call('audit?event=admin.api.roles.copy')['data']['items']
    assert any(row['status']==201 and row['role']==role and row['ids']==[target] for row in rows)
    print('Role details, stale edits, scoped copy, deletion protection and audit PASS')


def retired_scope(client,peer,writer,department,sql):
    role=client.call('roles','POST',dict(name='停用资源',abilities=['admin.access']),201)['data']['id']
    path=f'roles/{role}'
    clear=path+'/scopes/retired'
    data=dict(resource='legacy-reports',operation='read',original=dict(mode='selected',departments=[department]))
    sql(f"INSERT INTO admin_data_scopes(role_id,resource,operation,mode) VALUES ({role},'legacy-reports','read','selected')")
    sql(f"INSERT INTO admin_scope_departments(role_id,resource,operation,department_id) VALUES ({role},'legacy-reports','read',{department})")
    stale,=peer.call('roles/scopes')['data']['retired']
    assert stale==dict(role=role,resource='legacy-reports',operation='read',**data['original'])
    peer.call(path,'DELETE',expected=409)
    writer.call(clear,'DELETE',data,403)
    peer.call(clear,'DELETE',dict(data,resource='blog-articles'),409)
    peer.call(clear,'DELETE',dict(data,resource='LEGACY-REPORTS'),409)
    peer.call(clear,'DELETE',dict(data,original=dict(mode='selected',departments=[])),409)
    client.call(path+'/users/2','PUT',{},204)
    peer.call(clear,'DELETE',data,409)
    client.call(path+'/users/2','DELETE',expected=204)
    race_updates(client,peer,clear,[data,data],204,'DELETE')
    assert not client.call('roles/scopes')['data']['retired']
    assert not sql(f'SELECT role_id FROM admin_scope_departments WHERE role_id={role}')
    peer.call(path,'DELETE',expected=204)
    logs=client.call('audit?event=admin.api.scopes.retired')['data']['items']
    assert any(row.get('resource')=='legacy-reports' and row['role']==role and row['action']=='read.retired' and row['status']==204 for row in logs)
    print('Retired scopes, locked cleanup, member and live resource protection PASS')


def sync_permissions(client,peer,writer,role,sql):
    path=f'roles/{role}/permissions/sync'
    catalog=client.call('permissions')['data']
    me=client.call('me')['data']
    assert not catalog['stale'] and catalog['abilities']==me['abilities'] and catalog['permission_labels']==me['permission_labels']
    writer.call('permissions',expected=403)
    sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'legacy.article.publish'),({role},'legacy.article.edit')")
    stale,=peer.call('permissions')['data']['stale']
    assert stale.pop('role')==role and stale['inactive']==['legacy.article.edit','legacy.article.publish']
    writer.call(path,'POST',stale,403)
    client.call(path,'POST',dict(stale,inactive=[]),422)
    client.call(path,'POST',dict(stale,inactive=['admin.access']),409)
    client.call(path,'POST',dict(stale,name='old'),409)
    client.call(path,'POST',dict(stale,original=stale['inactive']),409)
    sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'admin.roles.manage')")
    assert not writer.call('permissions')['data']['stale']
    writer.call(path,'POST',stale,403)
    client.call(path,'POST',stale,409)
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.roles.manage'")
    writer.call('permissions',expected=403)
    race_updates(client,peer,path,[stale,stale],200,'POST')
    assert not peer.call('permissions')['data']['stale']
    assert sql(f'SELECT ability FROM admin_role_permissions WHERE role_id={role} ORDER BY ability')==['admin.access','admin.media.view']
    writer.call('media')
    events=peer.call('audit?event=admin.api.permissions.sync')['data']['items']
    assert any(r['role']==role and r['status']==200 and r['action']=='remove_inactive' for r in events)
    assert 'legacy.article' not in json.dumps(events)
    print('Permission catalog, protected grants, concurrent cleanup and audit PASS')


def reset_member_password(executable, root, env, sql, member):
    config=dict(env,SESSION_DRIVER='database',SESSION_ENCRYPT='true',CACHE_STORE='array')
    path=f'roles/members/{member}/password'
    with replica(executable,root,config) as first,replica(executable,root,config) as second:
        client=Client(first,'admin','/api')
        peer=Client(second,'admin','/api')
        old=Client(second,'new','/api')
        old.call('me')
        old.call(path,expected=403)
        client.call('roles/members/1/password',expected=403)
        client.call('roles/members/2/password',expected=403)
        admin,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
        sql(f"UPDATE users SET remember_token='before-reset' WHERE id={member}")
        def payload(manager,password):
            policy=manager.call(path)['data']
            assert set(policy)=={'revision','password_min','password_composition'}
            return dict(revision=policy['revision'],current_password='admin-session-fixture',password=password,password_confirmation=password)
        a=payload(client,'Updated-member-001')
        b=payload(peer,'Updated-member-002')
        assert a['revision']!=b['revision']
        peer.call(path,'PUT',a,409)
        client.call(path,'PUT',dict(a,current_password='bad'),422)
        client.call(path,'PUT',dict(a,password_confirmation='wrong'),422)
        client.call(path,'PUT',dict(a,password='short',password_confirmation='short'),422)
        # 打开表单后另一节点收紧密码策略，提交仍应采用最新规则。
        security='settings/ui_security'
        policy=client.call(security)['data']
        client.call(security,'PATCH',dict(original=policy['values'],revision=policy['revision'],values={'password_composition':'strong'}),204)
        peer.call(path,'PUT',dict(b,password='MissingSymbols12',password_confirmation='MissingSymbols12'),422)
        policy=client.call(security)['data']
        client.call(security+'/reset/password_composition','POST',dict(original=policy['values'],revision=policy['revision']),204)
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.users.reset_password'")
        peer.call(path,'PUT',b,403)
        assert 'can_reset_password' not in peer.call(f'roles/members?search={member}')['data']['items'][0]
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({admin},'admin.users.reset_password')")
        sql(f"INSERT INTO admin_role_users(role_id,user_id) VALUES({admin},{member})")
        peer.call(path,'PUT',b,403)
        sql(f"DELETE FROM admin_role_users WHERE role_id={admin} AND user_id={member}")
        old.call('me')
        winner=race_updates(client,peer,path,[a,b],204)
        client.call(path,'PUT',a,409)
        client.call('me/other-sessions','DELETE',dict(current_password=a['current_password']),429)
        assert sql(f'SELECT id FROM users WHERE id={member} AND remember_token IS NULL')==[str(member)]
        old.call('me',expected=401)
        client.call('me')
        guest=copy(old)
        guest.token=guest.call('session')['data']['csrf_token']
        credentials={'email':'new@example.test','password':'admin-session-fixture'}
        guest.call('login','POST',credentials,401)
        assert guest.call('login','POST',dict(credentials,password=winner['password']))['data']['allowed']
        events=client.call('audit?event=admin.api.members.password.reset')['data']['items']
        assert sum(r['status']==204 for r in events)==1 and all(r['actor']=='1' and r['user']==member for r in events)
        assert all(v not in json.dumps(events) for v in [*a.values(),*b.values()])
        print('Member password reset, stale proof, account protection and old sessions PASS')
        return winner['password']


def session_deadline(executable, root, env, sql):
    sessions = dict(env, SESSION_DRIVER='database', SESSION_ENCRYPT='false', CACHE_STORE='array')
    path='settings/ui_security'
    with replica(executable, root, sessions) as first, replica(executable, root, sessions) as second:
        manager = Client(first,'admin','/api')
        older = Client(second,'admin','/api')
        older.http.addheaders=[('User-Agent','Admin deadline fixture')]
        older.call('me')
        original,=sql("SELECT payload FROM sessions WHERE user_id=1 AND user_agent='Admin deadline fixture'")
        attrs=json.loads(base64.b64decode(original))
        attrs['admin']['session_start']['at']-=301
        attrs['login_secondary']=2
        payload=base64.b64encode(json.dumps(attrs).encode()).decode()
        sql(f"UPDATE sessions SET payload='{payload}' WHERE user_agent='Admin deadline fixture'")
        older.call('me')
        current=manager.call(path)['data']
        manager.call(path,'PATCH',dict(original=current['values'],revision=current['revision'],values={'session_minutes':5}),204)
        older.call('roles/groups','POST',dict(name='拒绝写入',code='expired',enabled=True),401)
        assert not sql("SELECT id FROM admin_user_groups WHERE code='expired'")
        assert not older.call('session')['data']['authenticated']
        after,=sql("SELECT payload FROM sessions WHERE user_agent='Admin deadline fixture'")
        assert json.loads(base64.b64decode(after))['login_secondary']==2
        event,=manager.call('audit?event=admin.api.session.expired')['data']['items']
        assert event['status']==401 and event['actor']=='1'
        refreshed=manager.call(path)['data']
        manager.call(path+'/reset/session_minutes','POST',dict(original=refreshed['values'],revision=refreshed['revision']),204)
        assert Client(second,'admin','/api').call(path)['data']['values']['session_minutes']==0


def maintenance(executable, root, env, sql, backend, store):
    config=dict(env,APP_MAINTENANCE_DRIVER=backend,APP_MAINTENANCE_STORE=store,CACHE_STORE=store,
                CACHE_PREFIX=f'admin_{backend}_{store}_',APP_STORAGE_PATH=str(root/('maintenance-'+backend+'-'+store)))
    path='maintenance'
    proof={'current_password':'admin-session-fixture'}
    with replica(executable,root,config) as first,replica(executable,root,config) as second:
        manager=Client(first,'admin','/api')
        peer=Client(second,'admin','/api')
        admin,=sql("SELECT id FROM admin_roles WHERE name='administrator'")
        def state():return manager.call(path)['data']
        assert state()==dict(driver=backend,active=False,control=True,operation=None)
        manager.call(path+'/prepare','POST',{'current_password':'wrong'},422)
        ticket=manager.call(path+'/prepare','POST',proof)['data']
        assert set(ticket)=={'ticket'}
        peer.call(path,'POST',ticket,409)
        jar=next(handler.cookiejar for handler in manager.http.handlers if hasattr(handler,'cookiejar'))
        bypass,=[c for c in jar if c.name=='maintenance_bypass']
        assert bypass.has_nonstandard_attr('httponly') or bypass.has_nonstandard_attr('HttpOnly')
        jar.clear(bypass.domain,bypass.path,bypass.name)
        manager.call(path,'POST',ticket,409)
        assert not state()['active']
        fresh=manager.call(path+'/prepare','POST',proof)['data']
        sql(f"DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.maintenance.control'")
        assert not state()['control']
        manager.call(path,'POST',fresh,403)
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({admin},'admin.maintenance.control')")
        manager.call(path,'POST',fresh,204)
        peer.call('me',expected=503)
        original_base=manager.base
        manager.base=peer.base
        live=state()
        assert live['active'] and live['control'] and 'secret' not in live
        manager.call(path,'DELETE',{'operation':'a'*40},409)
        peer.call('me',expected=503)
        manager.call(path,'DELETE',{'operation':live['operation']},204)
        manager.call(path,'POST',fresh,409)
        peer.call('me')
        logs=manager.call('audit?event=admin.api.maintenance.down')['data']['items']
        assert any(e['status']==204 and e['actor']=='1' for e in logs)
        assert all(s not in json.dumps(logs) for s in [proof['current_password'],fresh['ticket'],bypass.value])
        manager.base=original_base
        requests=[user.call(path+'/prepare','POST',proof)['data'] for user in (manager,peer)]
        # 后发请求可能在进入控制器前已由全局维护中间件拦截。
        winner=race_updates(manager,peer,path,requests,204,'POST',rejected=(409,503))
        owner,guest=(manager,peer) if winner==requests[0] else (peer,manager)
        assert owner.call(path)['data']['active']
        guest.call('me',expected=503)
        subprocess.run([executable,'artisan','up'],cwd=root,env=config,check=True,timeout=45)
        peer.call('me')
        assert not state()['active']
        print('Maintenance HTTP and Artisan recovery PASS',backend,store)
    if backend=='file':
        with replica(executable,root,dict(config,APP_MAINTENANCE_DRIVER='cache',APP_MAINTENANCE_STORE='array',CACHE_STORE='array')) as port:
            manager=Client(port,'admin','/api')
            assert not state()['control']
            manager.call(path+'/prepare','POST',proof,409)
            assert not state()['active']


def check_linked_summary(client, peer):
    # 仅隔离消费者声明摘要条件，普通博客不附加此业务规则。
    target='blog-articles'
    data=dict(title='Normal',content='Original')
    client.call(target,'POST',dict(data,title='Special'),422)
    key=str(client.call(target,'POST',data,201)['data']['id'])
    path=target+'/'+key
    def patch(version,status=200,**values):
        return client.call(path,'PATCH',dict(versions={key:version},**values),status)
    assert 'summary' in patch(1,422,title='Special')['errors']
    assert peer.call(path)['data']['title']=='Normal'
    patch(1,summary='Second field')
    patch(2,title='Special')
    assert 'summary' in patch(3,422,summary=None)['errors']
    assert peer.call(path)['data']['summary']=='Second field'
    patch(3,title='Ordinary',summary=None)
    assert peer.call(path)['data']['summary'] is None
    print('Linked fields on partial updates and unchanged revision after rejection PASS',flush=True)


def run(root, binary, driver, require_modules=False, redis_cache=False, protected_summary=False, linked_summary=False, require_member_export=False):
    params, sql, tables = database(driver, root)
    executable = root / binary.name
    shutil.copy2(binary, executable)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a' * 32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1',
               DB_CONNECTION=driver, DB_URL='', DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file',
               CACHE_STORE='file', QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4', **params)

    def artisan(*command):
        subprocess.run([executable, 'artisan', *command], cwd=root, env=env, check=True, timeout=45)

    expected = {'admin_media', 'admin_roles', 'admin_role_users', 'admin_role_permissions', 'admin_menus',
                'admin_departments', 'admin_positions', 'admin_assignments', 'admin_suspensions', 'admin_todos', 'admin_organizations'}
    expected.update({'admin_user_groups','admin_group_members','admin_data_scopes','admin_scope_departments'})
    if require_modules:expected.update({'blog_articles','blog_references','blog_tags','blog_categories','blog_article_tag','blog_article_revisions','forum_topics','forum_boards','forum_moderators','forum_replies'})
    assert not sql(tables)
    artisan('migrate','--force')
    artisan('migrate','--force')
    assert expected.issubset(sql(tables))
    sql("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data) VALUES ('00000000-0000-4000-8000-000000000001','host','users',1,'{}')")
    artisan('migrate:rollback','--force')
    assert expected.isdisjoint(sql(tables))
    artisan('migrate','--force')
    assert expected.issubset(sql(tables))
    assert sql('SELECT type FROM notifications') == ['host']
    # 单独回退本次新增的可空列，重放已有分组菜单的升级。只在本脚本隔离库执行。
    migration='2026_12_20_000026_add_admin_menu_options'
    steps,=sql(f"SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')")
    assert int(steps)>0
    rollback=['migrate:rollback','--force',f'--step={steps}',f'--path=vendor/openrust-admin/database/migrations/{migration}.rs']
    artisan(*rollback)
    assert not sql(f"SELECT migration FROM migrations WHERE migration='{migration}'")
    sql("INSERT INTO admin_menus(name) VALUES('菜单升级测试')")
    folder,=sql("SELECT id FROM admin_menus WHERE name='菜单升级测试'")
    sql(f"INSERT INTO admin_menus(name,resource,parent_id,position) VALUES ('附件升级测试','media',{folder},8)")
    artisan('migrate','--force')
    artisan('migrate','--force')
    assert sql(f"SELECT name FROM admin_menus WHERE resource='media' AND parent_id={folder} AND position=8 AND options IS NULL")==['附件升级测试']
    sql('''UPDATE admin_menus SET options='{"hidden":true}' WHERE resource='media' ''')
    blocked=subprocess.run([executable,'artisan',*rollback],cwd=root,env=env,capture_output=True,timeout=45)
    assert blocked.returncode!=0 and '清空个性化显示选项' in (blocked.stdout+blocked.stderr).decode(),blocked
    assert sql(f"SELECT migration FROM migrations WHERE migration='{migration}'")==[migration]
    assert json.loads(sql("SELECT options FROM admin_menus WHERE resource='media'")[0])==dict(hidden=True)
    sql("DELETE FROM admin_menus WHERE resource='media'")
    sql(f"DELETE FROM admin_menus WHERE id={folder}")
    print('Menu options upgrade, replay, guarded rollback and preserved parent PASS',flush=True)
    sql("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    artisan('admin:user','1')
    sql("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1")
    revoke_one_device(executable, root, env, sql)
    session_deadline(executable, root, env, sql)
    maintenance(executable,root,env,sql,'file','file')
    maintenance(executable,root,env,sql,'cache','database')
    if redis_cache:
        from cache.redis_cache_acceptance import redis
        with redis() as url:
            maintenance(executable,root,dict(env,REDIS_URL=url),sql,'cache','redis')
    with replica(executable, root, env) as port, replica(executable, root, env) as second:
        client = Client(port, 'admin', '/api')
        logins = client.call('audit?actor=1&event=admin.api.login')['data']['items']
        assert logins and all(row['actor']=='1' and row['event']=='admin.api.login' for row in logins)
        assert logins[0]['status']==200
        assert not client.call('audit?actor=999999&event=admin.api.login')['data']['items']
        assert client.call('me')['data']['personal_activity'] is True
        for invalid in ['actor=2','actor=1','actor=','module=login.bad','module=','before=0','created_before=7&created_from=7']:
            client.call('me/activity?'+invalid,expected=422)
        start=logins[0]['created_at']//1000
        query='me/activity?event=admin.api.login&status=200&module=login'
        own=client.call(query+f'&created_from={start}&created_before={start+1}')['data']['items']
        assert own[0]['id']==logins[0]['id'] and all(r['actor']=='1' and r['status']==200 for r in own),own
        assert not client.call(query+'&created_from='+str(start+1))['data']['items']
        assert not client.call(query.replace('module=login','module=media'))['data']['items']
        print('Actor and event audit filter on numeric IDs PASS')
        client.call('me/devices','DELETE',dict(device='0'*64,current_password='admin-session-fixture'),404)
        assert client.call('notifications')['data'] == []
        other = Client(second, 'admin', '/api')
        client.call('me/other-sessions', 'DELETE', {'current_password':'wrong'}, 422)
        other.call('me')
        idle = Client(second, 'admin', '/api')
        client.call('me/other-sessions', 'DELETE', {'current_password':'admin-session-fixture'}, 204)
        other.call('me', expected=401)
        other.call('me/activity',expected=401)
        idle.call('me', expected=401)
        Client(second, 'admin', '/api').call('me')
        assert 'admin.media.view' in client.call('me')['data']['abilities']
        role = client.call('roles', 'POST', {'name':'验收角色','abilities':['admin.access','admin.media.view']}, 201)['data']['id']
        account = dict(name='新成员', email='new@example.test', role_id=role,
                       password='admin-session-fixture', password_confirmation='admin-session-fixture')
        security = 'settings/ui_security'
        peer = Client(second, 'admin', '/api')
        menu_conflicts(client, peer, sql)
        policy = client.call(security)['data']
        assert policy['values']['allow_registration']
        client.call(security,'PATCH',dict(original=policy['values'],revision=policy['revision'],values={'allow_registration':False}),204)
        disabled=peer.call(security)['data']
        assert not disabled['values']['allow_registration']
        peer.call(security+'/reset/allow_registration','POST',dict(original=policy['values'],revision=policy['revision']),409)
        peer.call(security+'/reset/allow_registration','POST',dict(original=disabled['values'],revision=disabled['revision']),204)
        policy=client.call(security)['data']
        assert policy['values']['allow_registration']
        assert policy['values']['password_composition']=='length'
        assert peer.call('me')['data']['password_composition']=='length'
        client.call(security,'PATCH',dict(original=policy['values'],revision=policy['revision'],values={'password_composition':'strong'}),204)
        peer.call('roles/members','POST',account,422)
        assert peer.call('me')['data']['password_composition']=='strong'
        peer.call(security,'PATCH',dict(original=policy['values'],revision=policy['revision'],values={'attempts':3}),409)
        assert sql("SELECT COUNT(*) FROM users WHERE email='new@example.test'")==['0']
        changed=peer.call(security)['data']
        peer.call(security+'/reset/password_composition','POST',dict(original=changed['values'],revision=changed['revision']),204)
        member = client.call('roles/members', 'POST', account, 201)['data']['id']
        assert client.call('me')['data']['password_composition']=='length'
        assert sql('SELECT COUNT(*) FROM users WHERE created_at IS NOT NULL AND updated_at IS NOT NULL') == ['1']
        for sort in ['created_at', '-created_at']:
            directory = client.call('roles/members?sort=' + sort)['data']
            assert directory['has_created_at'] and directory['items'][0]['id'] == member
            assert directory['items'][0]['created_at'] and directory['items'][1]['created_at'] is None
        client.call('roles/members?sort=password', expected=422)
        page = client.call('roles/members?sort=-created_at&per_page=1&page=2')
        assert [row['id'] for row in page['data']['items']] == [2]
        assert [page['meta'][key] for key in ('page','per_page','total','total_pages')] == [2,1,2,2]
        assert client.call('roles/members?status=granted&per_page=1')['meta']['total'] == 1
        lookup = 'roles/members/lookup'
        login = {'login':account['email']}
        assert client.call(f'{lookup}?role={role}&status=granted', 'POST', login)['data']['items'][0]['id'] == member
        assert client.call(lookup + '?status=suspended', 'POST', login)['meta']['total'] == 0
        assert client.call(lookup, 'POST', {'login':'writer@example.test'})['meta']['total'] == 0
        client.call(lookup, 'POST', {'login':' '}, 422)
        client.call(lookup, 'POST', dict(login, field='password'), 422)
        for invalid in ['0','101','abc','1&page=18446744073709551615']:
            client.call('roles/members?per_page=' + invalid, expected=422)
        client.call('roles/members', 'POST', account, 409)
        created = Client(second, 'new', '/api')
        groups_and_scopes(client, Client(second, 'admin', '/api'), created, role, sql, require_modules)
        batch = 'roles/members/suspensions'
        targets = {'ids':[member,2]}
        for _ in range(2):
            client.call(batch, 'PUT', targets, 204)
        created.call('me', expected=403)
        assert client.call('roles/members?status=suspended')['meta']['total'] == 2
        can_export = 'admin.users.export' in client.call('me')['data']['abilities']
        if require_member_export:
            assert can_export, '当前制品或测试账号缺少 admin.users.export，无法验收成员导出'
        if can_export:
            export = 'roles/members/export'
            client.call(export, 'POST', {'ids':[1,member]}, 403)
            request = urllib.request.Request(client.base + export, json.dumps(targets).encode(),
                {'Content-Type':'application/json', 'X-CSRF-TOKEN':client.token})
            with client.http.open(request, timeout=5) as response:
                assert response.headers.get_filename() == 'members.xlsx'
                with ZipFile(BytesIO(response.read())) as book:
                    strings = book.read('xl/sharedStrings.xml').decode()
                    assert all(value in strings for value in ['Writer','新成员','验收角色','suspended'])
                    assert '@example.test' not in strings
            print('Admin member export PASS', driver, flush=True)
        client.call(batch, 'DELETE', {'ids':[member,1]}, 403)
        client.call(batch, 'DELETE', {'ids':[member,999]}, 404)
        assert client.call('roles/members?status=suspended')['meta']['total'] == 2
        for _ in range(2):
            client.call(batch, 'DELETE', targets, 204)
        assert client.call('roles/members?status=suspended')['meta']['total'] == 0
        created.call('me')
        client.call(f'roles/members/{member}', 'PATCH', {'name':'改名后'}, 204)
        assert created.call('me/profile')['data']['name'] == '改名后'
        updated=reset_member_password(executable,root,env,sql,member)
        created.call('me',expected=401)
        created.token=created.call('session')['data']['csrf_token']
        created.call('login','POST',dict(email=account['email'],password=updated))
        created.call('me')
        client.call(f'roles/{role}/users/{member}', 'DELETE', expected=204)
        assert client.call(lookup, 'POST', login)['meta']['total'] == 0
        created.call('me', expected=403)
        client.call(f'roles/{role}/users/2', 'PUT', {}, 204)
        writer = Client(port, 'writer', '/api')
        writer.base = f'http://localhost:{second}/api/admin/v1/'
        assert writer.call('me')['data']['id'] == 2
        assert client.call('roles/members/2/devices')['data']==dict(listed=False,items=[])
        revoke_team_devices(executable, root, env, sql)
        client.call('roles/members/2/suspension', 'PUT', {}, 204)
        writer.call('me', expected=403)
        filtered = client.call(f'roles/members?status=suspended&role={role}&search=Writer')
        assert filtered['meta']['total'] == 1 and filtered['data']['items'][0]['status'] == 'suspended'
        assert client.call('roles/members?status=granted')['meta']['total'] == 0
        assert client.call('roles/members?status=unassigned')['meta']['total'] == 1
        client.call('roles/members?status=unknown', expected=422)
        client.call('roles/members?role=1', expected=422)
        client.call('roles/members/2/suspension', 'DELETE', {}, 204)
        assert client.call(f'roles/members?status=granted&role={role}')['meta']['total'] == 1
        writer.call('media')
        writer.call('organization', expected=403)
        writer.call('organization/companies','POST',{'name':'公司'},403)
        assert client.call('organization/users?search=Writer')['data'] == [{'id': 2, 'name': 'Writer'}]
        for kind in ['departments', 'positions']:
            path = 'organization/' + kind
            client.call(path, 'POST', {'name': '编辑'}, 201)
            client.call(path, 'POST', {'name': '编辑'}, 409)
            client.call(path + '/1', 'PUT', {'name': '审核'})
        assignment = 'organization/members/2/1/1'
        for _ in range(2):
            client.call(assignment, 'PUT', {}, 204)
        assert client.call('organization?user=2')['data']['assignments'] == [{'department': 1, 'position': 1, 'primary': False}]
        client.call('organization/positions/1', 'DELETE', expected=409)
        client.call(assignment, 'DELETE', expected=204)
        for kind in ['departments', 'positions']:
            client.call('organization/' + kind + '/1', 'DELETE', expected=204)
        def create(kind, **data):
            return client.call('organization/'+kind,'POST',data,201)['data']['id']
        peer = Client(second, 'admin', '/api')
        first, second = [create('companies',name=name) for name in ['某某公司','另一公司']]
        dept, other = [create('departments',name='科技部',organization_id=org) for org in [first,second]]
        path = 'organization/departments'
        branch = create('departments', name='服务部', organization_id=first)
        left = create('departments', name='支持组', organization_id=first, parent_id=dept)
        right = create('departments', name='支持组', organization_id=first, parent_id=branch)
        sibling = dict(name='支持组', organization_id=first, parent_id=dept)
        writer.call(path, 'POST', sibling, 403)
        client.call(path, 'POST', dict(sibling, name=' 支持组 '), 409)
        client.call(f'{path}/{right}', 'PUT', dict(sibling, sort_order=22), 409)
        client.call(f'{path}/{branch}', 'PUT', dict(name='科技部'), 409)
        contested = dict(sibling, name='运营组')
        race_updates(client, peer, path, [contested, contested], 201, 'POST')
        nodes = {d['id']:d for d in peer.call('organization')['data']['departments']}
        assert sum(d['name']=='运营组' for d in nodes.values()) == 1
        assert nodes[right]['parent_id']==branch and nodes[right]['sort_order']==0
        assert nodes[left]['parent_id']==dept and nodes[branch]['name']=='服务部'
        disposable, = [d['id'] for d in nodes.values() if d['name']=='运营组']
        race_updates(client, peer, f'{path}/{disposable}', [{}, {}], 204, 'DELETE', 404)
        item = f'{path}/{right}'
        move = dict(name='支持组', organization_id=second, parent_id=0)
        if require_modules:
            policy = dict(resource='blog-articles', operation='read', mode='selected', departments=[right])
            client.call(f'roles/{role}/scopes', 'PUT', policy, 204)
            check_role_copy(client,peer,writer,role,policy)
            sync_permissions(client,peer,writer,role,sql)
            retired_scope(client,peer,writer,right,sql)
            client.call(item, 'PUT', move, 409)
            assert sql(f'SELECT organization_id FROM admin_departments WHERE id={right}') == [str(first)]
            assert sql(f'SELECT department_id FROM admin_scope_departments WHERE role_id={role}') == [str(right)]
            client.call(f'roles/{role}/scopes', 'PUT', dict(policy, mode='inherit', departments=[]), 204)
        client.call(item, 'PUT', move)
        peer.call(item, 'PUT', dict(sibling, parent_id=branch))
        audit = client.call('audit?event=admin.api.organization.rename')['data']['items']
        assert sum(e.get('action')=='move_department' and e['ids']==[right] for e in audit)==2
        assert any(e['status']==409 for e in audit)
        activity=client.call('me/activity?module=organization&status=409')['data']['items']
        assert activity and all(r['actor']=='1' and r['status']==409 and r['event'].startswith('admin.api.organization.') for r in activity)
        assert all(not {'department','destination','ids','user','mode','targets','results'}.intersection(r) for r in activity)
        items=client.call('me/activity')['data']
        assert len(items['items'])==20 and items['next']==items['items'][-1]['id']
        tail=client.call(f"me/activity?before={items['next']}")['data']['items']
        assert tail and all(item['id']<items['next'] and item['actor']=='1' for item in tail)
        print('Personal activity cursor, status, module and safe projection PASS',flush=True)
        positions = 'organization/positions'
        job = create('positions',name='开发主管',department_id=dept,code=' Lead_IT ')
        current = f'{positions}/{job}'
        writer.call(current, 'PUT', dict(name='开发主管',code='override'), 403)
        for invalid in ['pos-1','POS-custom','a'*65,'bad code','开发',123,True]:
            client.call(current,'PUT',dict(name='开发主管',code=invalid),422)
        client.call(path, 'POST', dict(sibling, name='非法编码', code='lead_it'), 422)
        client.call(positions,'POST',dict(name='开发主管',department_id=other,code='LEAD_IT'),409)
        alternative = create('positions',name='开发主管',department_id=other)
        def by_id():
            return {p['id']:p for p in peer.call('organization')['data']['positions']}
        assert by_id()[alternative]['code']==f'pos-{alternative}'
        client.call(current,'PUT',dict(name='开发主管'))
        assert by_id()[job]['code']=='lead_it'
        client.call(current,'PUT',dict(name='开发主管',code='team-lead'))
        client.call(f'{positions}/{alternative}','PUT',dict(name='新岗位',code='TEAM-LEAD'),409)
        assert by_id()[alternative]['name']=='开发主管'
        client.call(current,'PUT',dict(name='开发主管',code=None))
        assert by_id()[job]['code']==f'pos-{job}'
        client.call(current,'PUT',dict(name='开发主管',code='lead_it'))
        assert any(e.get('action')=='update_position' and e['ids']==[job] for e in peer.call('audit?event=admin.api.organization.rename')['data']['items'])
        client.call(f'organization/members/2/{other}/{job}','PUT',{},422)
        client.call(f'organization/members/2/{dept}/{job}','PUT',{},204)
        lead=f'organization/companies/{first}/leader'
        company_roster=f'organization/companies/{first}/members'
        nominate=dict(leader_id=2,original=0)
        writer.call(lead,'PUT',nominate,403)
        writer.call(company_roster,expected=403)
        client.call(f'organization/companies/{second}/leader','PUT',nominate,422)
        race_updates(client,peer,lead,[nominate,nominate],204)
        assert peer.call(company_roster)['data']==[{'id':2,'name':'Writer'}]
        # 跨组织任职不能替代本组织最后一岗；两个进程同时撤销不同部门的任职只能成功一次。
        outside=f'organization/members/2/{other}/{alternative}'
        main_job=f'organization/members/2/{dept}/{job}'
        secondary=create('positions',name='服务主管',department_id=branch)
        other_job=f'organization/members/2/{branch}/{secondary}'
        client.call(outside,'PUT',{},204)
        primary='organization/users/2/primary'
        first_post=dict(department=dept,position=job)
        alternate_post=dict(department=other,position=alternative)
        choices=[dict(original=None,primary=post) for post in (first_post,alternate_post)]
        writer.call(primary,'PUT',choices[0],403)
        winner=race_updates(client,peer,primary,choices,204)
        assert sql('SELECT COUNT(*) FROM admin_assignments WHERE user_id=2 AND is_primary=1')==['1']
        if winner['primary']!=first_post:
            peer.call(primary,'PUT',dict(original=alternate_post,primary=first_post),204)
        if require_modules:
            active_group=dict(name='支持分组',code='support-members',description='Team',enabled=True)
            group=client.call('roles/groups','POST',active_group,201)['data']['id']
            members=f'roles/groups/{group}/members'
            candidates=f'roles/groups/{group}/candidates'
            staff=[{'id':2,'name':'Writer'}]
            assert peer.call(candidates+f'?assignment=companies:{first}&search=2')['data']==staff
            peer.call(candidates+'?assignment=positions:0',expected=422)
            client.call(f'roles/groups/{group}/members','PUT',{'ids':[2]},204)
            assert not peer.call(candidates+f'?assignment=companies:{first}&search=2')['data']
            assert peer.call(members+f'?assignment=positions:{job}&per_page=1')['data']==staff
            assert not peer.call(members+f'?assignment=departments:{branch}')['data']
            sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'admin.users.manage')")
            try:
                assert writer.call(members)['data']==staff
                for endpoint in [members,candidates]:writer.call(endpoint+f'?assignment=companies:{first}',expected=403)
            finally:
                sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='admin.users.manage'")
            check=f'roles/scopes/preview/1?operation=read&resource=blog-articles&group_id={group}&primary=1&search=2'
            assert peer.call(check+f'&organization_id={first}&department_id={dept}')['meta']['total']==1
            assert not peer.call(check+f'&organization_id={second}')['data']
            check_move = department_access(client, peer, writer, role, dept, left, other, member, sql)
        peer.call(main_job,'DELETE',expected=409)
        target=dict(organization=first,department=branch,position=secondary)
        original_job=dict(organization=first,department=dept,position=job)
        writer.call(main_job,'PATCH',target,403)
        client.call(main_job,'PATCH',dict(target,organization=second),409)
        client.call(main_job,'PATCH',dict(target,position=job),422)
        race_updates(client,peer,main_job,[target,target],204,'PATCH')
        assert sql('SELECT position_id FROM admin_assignments WHERE user_id=2 AND is_primary=1')==[str(secondary)]
        if require_modules:
            check_move()
            assert not client.call(check+f'&department_id={dept}')['data']
            assert not peer.call(members+f'?assignment=positions:{job}')['data']
            assert peer.call(members+f'?assignment=departments:{branch}')['data']==staff
            print('Group membership and candidate assignment filters, stale positions and authorization PASS')
            assert peer.call(check+f'&department_id={branch}')['meta']['total']==1
            client.call(f'roles/groups/{group}','PUT',dict(active_group,enabled=False))
            assert not peer.call(check)['data']
        client.call(primary,'PUT',dict(original=first_post,primary=None),409)
        client.call(primary,'PUT',dict(original=dict(department=branch,position=secondary),primary=None),204)
        assert not client.call(f'organization/departments/{dept}/members')['data']
        assert peer.call(f'organization/departments/{branch}/members')['data']==[{'id':2,'name':'Writer'}]
        client.call(outside,'DELETE',expected=204)
        peer.call(other_job,'PATCH',dict(organization=second,department=other,position=alternative),409)
        assert client.call(company_roster)['data']==[{'id':2,'name':'Writer'}]
        client.call(outside,'PUT',{},204)
        client.call(main_job,'PUT',{},204)
        peer.call(other_job,'PATCH',original_job,409)
        assert len(client.call('organization?user=2')['data']['assignments'])==3
        race_updates(client,peer,[main_job,other_job],[{},{}],204,'DELETE')
        assert sql(f'SELECT COUNT(*) FROM admin_assignments WHERE user_id=2 AND department_id IN ({dept},{branch})')==['1']
        assert next(c for c in client.call('organization')['data']['companies'] if c['id']==first)['leader_id']==2
        client.call(lead,'PUT',dict(leader_id=0,original=2),204)
        client.call(main_job,'PUT',{},204)
        client.call(outside,'DELETE',expected=204)
        client.call(main_job,'PATCH',dict(organization=second,department=other,position=alternative),204)
        assert peer.call(f'organization/companies/{second}/members')['data']==[{'id':2,'name':'Writer'}]
        peer.call(outside,'PATCH',original_job,204)
        for endpoint in (other_job,f'{positions}/{alternative}',f'{positions}/{secondary}'):
            client.call(endpoint,'DELETE',expected=204)
        client.call(current,'PUT',dict(name='开发主管',department_id=other,code='changed'),409)
        client.call(f'organization/companies/{first}','DELETE',expected=409)
        client.call(f'organization/departments/{dept}','DELETE',expected=409)
        directory=client.call('organization?user=2')['data']
        assert directory['positions'][0]['department_id']==dept and directory['positions'][0]['code']=='lead_it'
        assert directory['assignments']==[dict(department=dept,position=job,primary=False)]
        client.call(f'roles/{role}', 'PUT', {'name':'验收角色','abilities':['admin.access']})
        if require_modules:
            preserved,=peer.call('roles?search=review_qa')['data']
            assert preserved['id']==role and preserved['description'] in ('Reviewer','Editor')
        writer.call('media', expected=403)
        png = base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=')
        uploads='settings/ui_uploads'
        policy=peer.call(uploads)['data']
        assert policy['values']['disk']=='local'
        writer.call(uploads,expected=403)
        client.call(uploads,'PATCH',dict(original=policy['values'],values=dict(disk='public')),422)
        client.call(uploads,'PATCH',dict(original=policy['values'],values=dict(png=False)),204)
        assert 'png' not in peer.call('media/policy')['data']['extensions']
        latest=peer.call(uploads)['data']
        peer.call(uploads+'/reset','POST',dict(original=latest['values']),204)
        assert 'png' in client.call('media/policy')['data']['extensions']
        payload = b'--fixture\r\nContent-Disposition: form-data; name="file"; filename="file.png"\r\nContent-Type: image/png\r\n\r\n'+png+b'\r\n--fixture--\r\n'
        headers = {'Content-Type':'multipart/form-data; boundary=fixture','X-CSRF-TOKEN':client.token,'Accept':'application/json'}
        with client.http.open(urllib.request.Request(client.base+'media',payload,headers),timeout=5) as response:
            assert response.status == 201
        assert client.call('media')['data'][0]['name']=='file.png'
        assert sql('SELECT disk FROM admin_media')==['local']
        avatar='me/avatar'
        link='avatars/1/1'
        change=dict(original=None,media_id=1)
        client.call(avatar,'PUT',dict(media_id=1),422)
        writer.call(avatar,'PUT',change,403)
        client.call(f'roles/{role}', 'PUT', {'name':'验收角色','abilities':['admin.access','admin.media.view']})
        writer.call(avatar,'PUT',change,404)
        race_updates(client,peer,avatar,[change,change],204)
        assert peer.call('me/profile')['data']['avatar_id']==1
        assert peer.call('media?user_id=1&usage=used')['data'][0]['references']==['@avatar.1']
        assert writer.call('media?user_id=2')['data']==[]
        peer.call('branding/1',expected=404)
        writer.call(link,expected=403)
        with peer.http.open(peer.base+link,timeout=5) as response:
            assert response.headers['Content-Type']=='image/png' and 'no-store' in response.headers['Cache-Control']
            assert response.read().startswith(b'\x89PNG')
        peer.call('media/1','DELETE',expected=409)
        client.call(avatar,'PUT',dict(original=1,media_id=None),204)
        peer.call(link,expected=404)
        events=client.call('audit?event=admin.api.avatar.update')['data']['items']
        assert {e.get('action') for e in events if e['status']==204}=={'set_avatar','clear_avatar'}
        if require_modules:
            check_private_media(client,peer,sql,payload,headers)
            check_trash(client,peer,sql)
            check_child_limits(client,peer,sql)
            check_children(client,peer,sql)
            check_tree_order(client,peer,sql)
            if 'cms_sections' in sql(tables):
                check_tree_order(client,peer,sql,'cms-sections')
            check_selects(client,peer,sql,driver)
            check_draft_history(client,peer,sql)
            check_search_columns(client,peer,sql)
        if linked_summary:check_linked_summary(client,peer)
        if protected_summary:check_summary_fields(client,peer,sql)
        client.call(f'roles/{role}/users/2', 'DELETE', expected=204)
        writer.call('me', expected=403)
        client.call('media/1','DELETE',expected=204)
        assert sql('SELECT COUNT(*) FROM admin_media')==['0']
        sql('DELETE FROM admin_role_users')
        client.call('me',expected=403)
    # 旧索引无法容纳跨分支重名。回滚失败后记录和新约束必须仍然有效。
    migration = '2026_12_19_000020_unique_admin_department_siblings'
    steps, = sql(f"SELECT COUNT(*) FROM migrations WHERE id >= (SELECT id FROM migrations WHERE migration='{migration}')")
    assert int(steps)>0
    rollback = ['migrate:rollback','--force',f'--step={steps}',f'--path=vendor/openrust-admin/database/migrations/{migration}.rs']
    result = subprocess.run([executable, 'artisan', *rollback], cwd=root, env=env, capture_output=True, timeout=45)
    assert result.returncode != 0 and sql(f"SELECT migration FROM migrations WHERE migration='{migration}'")==[migration]
    preserved = sql("SELECT id FROM admin_departments WHERE name='支持组' ORDER BY id")
    assert preserved==[str(left),str(right)], (preserved, left, right, sql('SELECT name FROM admin_departments'))
    assert sql(f'SELECT code FROM admin_positions WHERE id={job}')==['lead_it']
    # 回滚验收使用独立缓存，避免沿用跨进程认证场景已用满的访客登录配额。
    with replica(executable, root, dict(env,CACHE_STORE='array')) as port:
        artisan('admin:user','1')
        admin = Client(port, 'admin', '/api')
        admin.call(path, 'POST', sibling, 409)
        admin.call(item, 'PUT', dict(name='客户支持组'))
    artisan(*rollback)
    assert not sql(f"SELECT migration FROM migrations WHERE migration='{migration}'")
    artisan('migrate','--force')
    assert sql(f'SELECT parent_id FROM admin_departments WHERE id={right}') == [str(branch)]
    print('Admin database PASS',driver)


if __name__ == '__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--driver',choices=['sqlite','mysql','pgsql'],required=True)
    parser.add_argument('--redis-cache',action='store_true',help='使用隔离 Redis 验证维护模式与缓存锁')
    parser.add_argument('--require-member-export',action='store_true',help='要求实际验收成员导出和越权拒绝')
    parser.add_argument('--require-modules',action='store_true',help='强制验收博客、论坛的自定义分组数据权限')
    parser.add_argument('--linked-summary',action='store_true',help='隔离应用的摘要规则包含 required_if:title,Special')
    parser.add_argument('--protected-summary',action='store_true',help='用于在博客 Articles 声明 PROTECTED_FIELDS 为 &["summary"] 的隔离应用')
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='admin-database-') as directory:
        run(Path(directory),args.binary,args.driver,args.require_modules,args.redis_cache,args.protected_summary,args.linked_summary,args.require_member_export)
