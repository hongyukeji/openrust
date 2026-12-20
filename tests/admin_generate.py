"""从已编译的文章模型生成管理资源，在隔离源码里重编并验证实际 HTTP。"""

import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request

from admin_articles import Client, run as review_articles


def customize(root, resource, db):
    # 保留生成器的模块、登记、路径和表单规则，复用文章夹具的范围及审核行为。
    fixture = (root / 'vendor/openrust-admin/tests/access.rs').read_text()
    behavior = fixture.split('    const BELONGS_TO:', 1)[1].split('\n}', 1)[0]
    source = resource.read_text().split('    // 授权前', 1)[0]
    # 定制表格移除正文，改用审核夹具的标题搜索。
    source = source.split('    const SEARCH:', 1)[0] + '    const FIELDS:' + source.split('    const FIELDS:', 1)[1]
    source = source.replace('database::query::Builder', 'database::query::{Builder, Values}')
    source = source.replace('Field::new("title", "title")', 'Field::new("title", "标题").sortable()')
    source = source.replace('Field::new("status", "status").kind(FieldType::Textarea)',
                            'Field::new("status", "状态").filterable()')
    source = source.replace('Field::new("author_id", "author_id").kind(FieldType::Integer)',
                            'Field::new("author", "作者")')
    resource.write_text(source + '    const BELONGS_TO:' + behavior + '\n}\n')
    with sqlite3.connect(db) as connection:
        for user, name in [(7, 'author'), (9, 'other'), (10, 'editor')]:
            connection.execute('INSERT INTO users(id,name,email,password) SELECT ?,?,?,password FROM users WHERE id=1',
                               (user, name, name + '@example.test'))
        connection.execute("INSERT INTO articles(id,title,content,author_id) VALUES(1,'入门','正文',7)")


def check_typescript(root, origin, spec):
    client = Path(os.environ['ADMIN_CLIENT_DIR']).resolve()
    assert client.is_relative_to(Path.cwd() / 'target/tmp')
    (client / 'admin.json').write_text(json.dumps(spec))
    source = (root / 'tests/admin_client.mts').read_text()
    (client / 'admin_client.mts').write_text(source.replace('http://localhost:18753/service', origin + '/api'))
    for command in [['node_modules/.bin/openapi-typescript', 'admin.json', '-o', 'schema.d.ts'],
                    ['node_modules/.bin/tsc', '--strict', '--noEmit', '--module', 'nodenext', '--target', 'es2022', 'admin_client.mts'],
                    ['node', 'admin_client.mts']]:
        subprocess.run(command, cwd=client, check=True)


def preview_resource(root,port,origin,db,local,ui):
    before={p:p.read_bytes() for p in (root/'app').rglob('*.rs')}
    client=Client(port,'admin',prefix='/api')
    path='dashboard/generator'
    entry=client.call('dashboard/pages/T01')['data']
    assert entry['connected']==local,entry
    if not local:
        client.call(path,'POST',dict(model='Article'),404)
        print('Generator preview disabled outside local PASS',flush=True)
        return
    assert entry['target']=='@generator'
    for invalid in [dict(model='../Article'),dict(model='--help'),dict(model='Article',module='../Shop'),
                    dict(model='Article',command='list'),dict(model='Article',search=['--global']),
                    dict(model='Article',exclude=['id']),dict(model='Article',exclude=['api_key']),dict(model='Article',search=['api_key']),
                    dict(model='Article',exclude=['title'],search=['title']),dict(model='Absent')]:
        client.call(path,'POST',invalid,422)
    normal=client.call(path,'POST',dict(model='Article',exclude=['content'],search=[]))['data']
    assert normal['status']=='conflict' and normal['line']>0 and normal['table']=='articles'
    assert normal['command']=='./artisan make:admin-resource Article --generate --exclude=content --no-search'
    assert 'abort(403)' in normal['source'] and 'Field::new("content"' not in normal['source']
    assert not any(name in json.dumps(normal) for name in ['api_key','internal','undeclared',str(root)])
    item=client.call(path,'POST',dict(model='Product'))['data']
    assert item['status']=='identical' and item['line'] is None
    assert item['source']==(root/item['path']).read_text()
    with sqlite3.connect(db) as c:
        role,=c.execute("SELECT id FROM admin_roles WHERE name='administrator'").fetchone()
        c.execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='admin.generator.view'",(role,))
    try:
        client.call(path,'POST',dict(model='Product'),403)
        assert not client.call('dashboard/pages/T01')['data']['connected']
    finally:
        with sqlite3.connect(db) as c:
            c.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES(?,'admin.generator.view')",(role,))
    if ui:
        from playwright.sync_api import sync_playwright,expect
        with sync_playwright() as runtime:
            browser=runtime.chromium.launch()
            page=browser.new_page(locale='en-US',permissions=['clipboard-read','clipboard-write'])
            page.goto(origin+'/admin?locale=en')
            page.locator('[autocomplete=username]').fill('admin@example.test')
            page.locator('[autocomplete=current-password]').fill('admin-session-fixture')
            page.keyboard.press('Enter')
            expect(page.locator('.last-login a').first).to_be_visible(timeout=10000)
            page.goto(origin+'/admin?locale=en&tab=page-T01')
            panel=page.locator('.resource-generator')
            panel.get_by_label('Model',exact=True).fill('Article')
            run=panel.get_by_role('button',name='Preview source')
            run.click()
            expect(panel.locator('pre')).to_contain_text('Field::new("content"')
            panel.locator('#exclude').click()
            page.locator('.ant-select-item-option:visible').filter(has_text='content').click()
            page.keyboard.press('Escape')
            expect(panel.locator('pre')).not_to_be_visible()
            run.click()
            expect(panel.locator('pre')).to_contain_text('abort(403)')
            expect(panel.locator('pre')).not_to_contain_text('Field::new("content"')
            panel.locator('.ant-descriptions .ant-typography-copy').click()
            assert page.evaluate('navigator.clipboard.readText()')=='./artisan make:admin-resource Article --generate --exclude=content --search=title'
            page.set_viewport_size(dict(width=390,height=844))
            page.wait_for_function("document.documentElement.scrollWidth <= innerWidth")
            assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
            with page.expect_download() as download:
                panel.locator('button:has(.anticon-download)').click()
            assert download.value.suggested_filename=='article_resource.rs'
            assert download.value.path().read_text()==panel.locator('pre').text_content()
            browser.close()
        print('Browser model preview, exclusion, clipboard, narrow screen and download PASS',flush=True)
    assert before=={p:p.read_bytes() for p in (root/'app').rglob('*.rs')}
    print('Generator preview, invalid arguments, hidden fields, conflict and revocation PASS',flush=True)


def run():
    root = Path(__file__).resolve().parents[1]
    assert root.is_relative_to(Path.cwd() / 'target/tmp') and root.name == 'admin-generator-host'
    binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / ('main.exe' if os.name == 'nt' else 'main')
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    origin = f'http://localhost:{port}'
    db = root / 'fixture.sqlite'
    db.touch(exist_ok=False)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='b' * 32,
               APP_URL=origin, APP_HOST='127.0.0.1', APP_PORT=str(port), DB_CONNECTION='sqlite',
               DB_DATABASE=str(db), DB_URL='', DB_PREFIX='', SESSION_DRIVER='file', CACHE_STORE='array')

    def build(feature):
        cmd = ['cargo', 'build', '-q', '--locked', '-p', 'openrust']
        if feature:
            cmd.extend(['--features', feature])
        subprocess.run(cmd, cwd=root, env=env, check=True)

    def artisan(*args, success=True):
        result = subprocess.run([binary, 'artisan', *args], cwd=root, env=env, capture_output=True,
                                text=True, timeout=30)
        assert (result.returncode == 0) == success, (args, result.stdout, result.stderr)
        return result.stdout

    models = root / 'app/models'
    with (models / 'mod.rs').open('a') as modules:
        modules.write('\npub(crate) mod article;\npub(crate) mod product;\n')
    (models / 'article.rs').write_text('''use openrust::model::model;

#[model(fillable = ["title", "content", "api_key", "status", "author_id"], hidden = ["internal"])]
pub struct Article {
    pub id: u64,
    pub title: String,
    pub content: String,
    pub status: String,
    pub author_id: u64,
    pub api_key: Option<String>,
    pub internal: Option<String>,
}
''')
    (models / 'product.rs').write_text((models / 'article.rs').read_text().replace('struct Article', 'struct Product'))
    build('admin-api')
    artisan('migrate', '--force')
    generate = ['make:admin-resource', 'Article', '--generate', '--global']
    artisan(*generate, success=False)
    artisan('make:admin-resource', '../Article', success=False)
    assert not (root / 'app/admin').exists()
    with sqlite3.connect(db) as connection:
        connection.execute("""CREATE TABLE articles (id INTEGER PRIMARY KEY, title VARCHAR(100) NOT NULL,
            content TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'draft', author_id INTEGER NOT NULL DEFAULT 1,
            api_key TEXT, internal TEXT, undeclared TEXT)""")
        connection.execute("CREATE TABLE products (id INTEGER PRIMARY KEY, title VARCHAR(100), content TEXT)")
        connection.execute('INSERT INTO users(name,email,password) VALUES (?,?,?)',
                           ('Fixture', 'admin@example.test', '$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2'))
    artisan(*generate,'--json',success=False)
    report=json.loads(artisan(*generate,'--dry-run','--json'))
    assert report['status']=='new' and report['line'] is None and report['declarations']
    assert report['path']=='app/admin/resources/article_resource.rs'
    before = {p:p.read_bytes() for p in (root / 'app').rglob('*.rs')}
    preview=artisan(*generate,'--dry-run','--exclude=content,status','--exclude=author_id')
    assert 'article_resource.rs' in preview and 'mod article_resource;' in preview
    assert 'Field::new("title"' in preview
    assert not any(f'Field::new("{name}"' in preview for name in ['content','status','author_id','api_key','internal'])
    assert ' = &["title"];' in preview
    for field in ["author_id", "api_key", "internal", "undeclared", "title,title", "unknown", "title,"]:
        artisan(*generate, "--search="+field, success=False)
    artisan(*generate, "--search=content", "--exclude=content", success=False)
    artisan("make:admin-resource", "Article", "--search=title", success=False)
    for invalid in ['id','unknown','title,missing']:
        artisan(*generate,'--exclude='+invalid,success=False)
    assert not (root / 'app/admin').exists()
    assert before=={p:p.read_bytes() for p in (root/'app').rglob('*.rs')}
    generate.extend(['--search=title', '--search=content'])
    assert ' = &["title", "content"];' in artisan(*generate, '--dry-run')
    artisan(*generate)
    assert '内容相同' in artisan(*generate,'--dry-run')
    artisan('make:admin-resource', 'Product', '--generate')
    product=(root/'app/admin/resources/product_resource.rs').read_text()
    assert 'Field::new("content"' in product and 'sometimes|nullable|string' in product
    resource = root / 'app/admin/resources/article_resource.rs'
    source = resource.read_text()
    assert all(name not in source for name in ['api_key', 'internal', 'undeclared'])
    before = {p: p.read_bytes() for p in (root / 'app').rglob('*.rs')}
    artisan(*generate, success=False)
    assert before == {p: p.read_bytes() for p in (root / 'app').rglob('*.rs')}
    for feature, review in [('admin-api', False), ('admin', False), ('admin', True), ('admin-api', True)]:
        if review and feature == 'admin':
            customize(root, resource, db)
            before = {p:p.read_bytes() for p in (root/'app').rglob('*.rs')}
            preview=artisan(*generate,'--dry-run')
            assert '冲突' in preview and 'ArticleResource' in preview and 'BELONGS_TO' not in preview
            artisan(*generate,success=False)
            assert before=={p:p.read_bytes() for p in (root/'app').rglob('*.rs')}
        build(feature)
        spec = json.loads(artisan('admin:openapi'))
        paths = spec['paths']
        schema = paths['/articles']['post']['requestBody']['content']['application/json']['schema']
        assert set(schema['properties']) == {'title', 'content'}
        assert schema['properties']['title']['maxLength'] == 100
        artisan('admin:user', '1')
        runtime=dict(env,APP_ENV='production' if review else 'local',APP_DEBUG='false')
        with subprocess.Popen([binary], cwd=root, env=runtime) as server:
            try:
                for _ in range(100):
                    try:
                        with urllib.request.urlopen(origin + '/up', timeout=3) as response:
                            assert response.status == 200
                        break
                    except urllib.error.URLError:
                        assert server.poll() is None
                        time.sleep(0.1)
                preview_resource(root,port,origin,db,not review,feature=='admin')
                if review:
                    review_articles(port, '/api')
                    if 'ADMIN_CLIENT_DIR' in os.environ:
                        check_typescript(root, origin, spec)
                    continue
                client = Client(port, 'admin', prefix='/api')
                draft = {'title': '生成器', 'content': '独立客户端'}
                # 即使管理员已经拥有资源能力，未选数据范围时也不能读取或创建。
                client.call('products', expected=403)
                client.call('products', 'POST', dict(draft,unknown='invalid'), 422)
                client.call('products', 'POST', draft, 403)
                with sqlite3.connect(db) as connection:
                    assert connection.execute('SELECT COUNT(*) FROM products').fetchone() == (0,)
                invalid = client.call('articles', 'POST', dict(draft, title='字' * 101), 422)
                assert invalid['errors']['title']
                client.call('articles', 'POST', dict(draft, status='published'), 422)
                record = client.call('articles', 'POST', draft, 201)['data']['id']
                path = f'articles/{record}'
                assert client.call('articles')['meta']['total'] == 1
                query = urllib.parse.urlencode({'search':'生成', 'match[content]':'独立', 'match[title]':'成器'})
                assert client.call('articles?'+query)['meta']['total']==1
                assert client.call('articles?'+query+'x')['meta']['total']==0
                client.call('articles?match[api_key]=value',expected=422)
                assert client.call(path)['data'] == dict(draft, id=record, status='draft', author_id=1)
                client.call(path, 'PATCH', {'title': '修改后'})
                assert client.call(path)['data']['title'] == '修改后'
                client.call(path, 'DELETE')
                client.call(path, expected=404)
            finally:
                server.terminate()
                server.wait(timeout=15)
    build(None)
    assert 'make:admin-resource' not in artisan('list')
    assert 'admin/v1/articles' not in artisan('route:list')
    print('Admin resource generator PASS')


if __name__ == '__main__':
    run()
