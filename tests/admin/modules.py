"""在隔离宿主验证模块命令、模块迁移范围和生成器写入位置。"""
import base64
import hashlib
import json
import secrets
import os
import urllib.request
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tarfile
import tempfile
import tomllib


def token_clients(browser, peer, db, client, call, item):
    """独立服务和触屏浏览器使用不同主体，复查另一进程撤权和撤销。"""
    spec = json.loads(call('admin:openapi', '--bearer'))
    base, = spec['servers']
    assert base['url'] == '/api/admin/token/v1'
    assert '/shop-catalog' not in spec['paths'] and '/roles' not in spec['paths']
    read = spec['paths']['/products']['get']['x-ability']
    scopes = ['admin.access', read]
    with sqlite3.connect(db) as connection:
        connection.execute("INSERT INTO users(id,name,email,password) VALUES (2,'Service','service@example.test','unused')")
    role = client.call('roles','POST',dict(name='Service', abilities=scopes),201)['data']['id']
    grant = f'roles/{role}/users/2'
    client.call(grant, 'PUT', expected=204)

    def issue(owner, abilities):
        secret = secrets.token_hex(32)
        digest = hashlib.sha256(secret.encode()).hexdigest()
        with sqlite3.connect(db) as connection:
            key = connection.execute(
                "INSERT INTO personal_access_tokens(tokenable_type,tokenable_id,name,token,abilities,created_at,updated_at)"
                " VALUES ('app::models::User',?,'Shop',?,?,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
                (owner, digest, json.dumps(abilities))).lastrowid
        return key, f'Bearer {key}|{secret}'

    service_id, service = issue(2, ['*'])
    mobile_id, mobile = issue(1, scopes)
    url = f'http://localhost:{peer}' + base['url'] + '/products'

    def query(method, status):
        request = urllib.request.Request(url, method=method, headers={'Accept':'application/json','Authorization':service})
        try:
            response = urllib.request.urlopen(request,timeout=10)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == status and not response.headers.get('Set-Cookie'), response.status
            if status == 200:
                assert [row['id'] for row in json.load(response)['data']] == [1]

    query('GET',200)
    query('POST',403)
    page = browser.new_page(is_mobile=True,has_touch=True,viewport={'width':390,'height':844})
    try:
        page.goto(f'http://localhost:{peer}/up')
        def fetch(method):
            return page.evaluate("""async ([url,token,method]) => {
                const response = await fetch(url,{method,credentials:'omit',headers:{
                    Authorization:token,Accept:'application/json'
                }})
                return [response.status,response.ok ? (await response.json()).data.map(row=>row.id) : []]
            }""",[url,mobile,method])
        assert fetch('GET') == [200,[item]]
        assert fetch('POST') == [403,[]]
        client.call(grant,'DELETE',expected=204)
        query('GET',403)
        assert fetch('GET') == [200,[item]]
        with sqlite3.connect(db) as connection:
            assert connection.execute("DELETE FROM personal_access_tokens WHERE id IN (?,?)",
                                      (mobile_id,service_id)).rowcount == 2
        query('GET',401)
        assert fetch('GET') == [401,[]]
    finally:
        page.close()
    print('Shop independent service and mobile Chromium scope, role removal and revocation PASS')


def shop_http(root, binary, env, db, call):
    from articles import Client
    from databases import replica

    call('migrate', '--force')
    with sqlite3.connect(db) as connection:
        connection.execute("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test',"
                           "'$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
        connection.execute("INSERT INTO products(author_id,title,stock) VALUES (2,'其他商户',1)")
        connection.execute("CREATE TABLE shop_catalog(id INTEGER PRIMARY KEY, seller_id INTEGER NOT NULL, "
                           "above INTEGER NOT NULL DEFAULT 0, sort_key INTEGER NOT NULL DEFAULT 1000000, caption TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1)")
        connection.execute("CREATE INDEX catalog_parent ON shop_catalog(seller_id,above,id)")
        hidden_catalog=connection.execute("INSERT INTO shop_catalog(seller_id,caption) VALUES(2,'Kitchen')").lastrowid
        connection.execute("ALTER TABLE products ADD COLUMN removed_at INTEGER")
        connection.execute("ALTER TABLE products ADD COLUMN collection_id INTEGER REFERENCES shop_catalog(id)")
        connection.execute("CREATE INDEX products_by_collection ON products(collection_id)")
        connection.execute("CREATE TABLE shop_variants(id INTEGER PRIMARY KEY, owner_id INTEGER NOT NULL, owner_type TEXT COLLATE NOCASE NOT NULL, sort_order INTEGER NOT NULL, sku TEXT NOT NULL, price INTEGER NOT NULL)")
        connection.execute("INSERT INTO shop_variants VALUES(1,2,'other',0,'Private',1)")
        connection.execute("CREATE TABLE shop_product_tag(product_id INTEGER NOT NULL REFERENCES products(id), "
                           "tag_id INTEGER NOT NULL REFERENCES blog_tags(id), "
                           "PRIMARY KEY(product_id,tag_id))")
        connection.execute("CREATE INDEX shop_tag_product ON shop_product_tag(tag_id,product_id)")
        other = connection.execute("INSERT INTO blog_tags(author_id,name) VALUES(2,'External')").lastrowid
    call('admin:user', '1')
    with replica(binary, root, dict(env, APP_HOST='127.0.0.1', APP_ENV='local')) as port:
        client = Client(port, 'admin', '/api')
        preview=client.call('dashboard/generator','POST',dict(model='Product',module='Shop'))['data']
        assert preview['path']=='modules/shop/src/admin/resources/product_resource.rs'
        assert preview['status']=='conflict' and 'LowStock' not in preview['source']
        assert preview['command']=='./artisan make:admin-resource Product --generate --module=Shop'
        assert preview['source']==json.loads(call('make:admin-resource','Product','--module=Shop',
                                                  '--generate','--dry-run','--json'))['source']
        print('Shop CLI and authenticated preview parity PASS')
        menu = {r['resource']:r for r in client.call('menus')['data']}
        assert menu['low-stock']['dashboard_order'] == 20
        assert 'warehouse-page' in menu and 'inventory-page' in menu
        assert menu['restock-widget']['dashboard_order']==100
        for key,title in [('inventory-page','Inventory'),('restock-widget','Restock')]:
            block,=client.call('schemas/'+key)['data']['blocks']
            assert block==dict(type='text',title=title,body=title+' custom content'),block
        assert menu['low-stock']['group'] == menu['products']['group'] == '商城'

        def low_stock():
            return client.call('schemas/low-stock')['data']['blocks'][0]['value']

        assert low_stock() == '0'
        client.call('products/1', expected=404)
        client.call('products', 'POST', {'title':'B', 'stock':-1}, 422)
        client.call('products', 'POST', {'title':'B', 'stock':1, 'author_id':2}, 422)
        assert client.call('products')['meta']['total'] == 0
        tag = client.call('blog-tags','POST',dict(name='Kitchen'),201)['data']['id']
        options = 'products/options/tag_ids'
        labels = [dict(id=tag,label='Kitchen')]
        assert client.call(options)['data'] == labels
        png = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        def upload(name):
            body = (f'--shop\r\nContent-Disposition: form-data; name="file"; filename="{name}.png"\r\n'
                    'Content-Type: image/png\r\n\r\n').encode()+png+b'\r\n--shop--\r\n'
            headers = {'Content-Type':'multipart/form-data; boundary=shop',
                       'X-CSRF-TOKEN':client.token,'Accept':'application/json'}
            with client.http.open(urllib.request.Request(client.base+'media',body,headers),timeout=5) as response:
                assert response.status==201
                return json.load(response)['data']['id']
        front, back = upload('front'), upload('back')
        def category(caption,above=0):
            return client.call('shop-catalog','POST',dict(caption=caption,above=above),201)['data']['id']
        kitchen=category('Kitchen')
        cups=category('Cups',kitchen)
        branch='products/options/collection_id?parent='
        assert client.call(branch+'0')['data']==[dict(id=kitchen,label='Kitchen',has_children=True)]
        assert client.call(branch+str(kitchen))['data']==[dict(id=cups,label='Cups',has_children=False)]
        client.call(branch+str(hidden_catalog),expected=404)
        client.call('shop-catalog','POST',dict(caption='Out of scope',above=hidden_catalog),422)
        client.call(f'shop-catalog/{kitchen}','PATCH',dict(above=cups,versions={str(kitchen):1}),422)
        client.call(f'shop-catalog/{kitchen}','DELETE',dict(versions={str(kitchen):1}),409)
        cup = dict(collection_id=cups,gallery=[back,front],portrait=front,title='  茶杯  ',stock=2,variants=[dict(sku='Blue',price=990)],tag_ids=[tag])
        client.call('products','POST',dict(cup,collection_id=hidden_catalog),422)
        client.call('products','POST',dict(cup,tag_ids=[other]),422)
        client.call('products','POST',dict(cup,variants=cup['variants']+[dict(sku='Red',price=0)]),422)
        for invalid in [dict(gallery=[front,front]),dict(gallery=[back,front,999]),dict(portrait=[front])]:
            client.call('products','POST',dict(cup,**invalid),422)
        assert all(not row['references'] for row in client.call('media')['data'])
        assert client.call('products')['meta']['total']==0
        record = client.call('products', 'POST', cup, 201)['data']['id']
        # 父编号相同，列排序规则也认为类型相同，但业务类型标识必须精确区分。
        with sqlite3.connect(db) as connection:
            connection.execute("INSERT INTO shop_variants VALUES(3,2,'Product',0,'Case',1)")
            assert connection.execute("SELECT COUNT(*) FROM shop_variants WHERE owner_type='product'").fetchone()==(2,)
        path = f'products/{record}'
        item = client.call(path)['data']
        assert item['collection_id']==cups and client.call(path)['related']['collection_id']==[dict(id=cups,label='Cups')]
        assert client.call(f'products?related[collection_id]={cups}')['meta']['total']==1
        assert client.call(f'products?related[collection_id]={kitchen}')['meta']['total']==0
        client.call(f'shop-catalog/{cups}','DELETE',dict(versions={str(cups):1}),409)
        assert item['gallery']==[front,back] and item['portrait']==front
        client.call(f'media/{back}','DELETE',expected=409)
        client.call(f'branding/{front}',expected=404)
        assert item['title'] == '茶杯' and item['revision'] == 1
        assert item['stock']==2 and item['$display']=={'stock':'库存 2'}
        assert client.call('products')['data'][0]['$display']==item['$display']
        assert [a['name'] for a in client.call('schemas/products')['data']['custom']]==['approve','restock']
        client.call(path+'/actions/approve','POST',{'versions':{str(record):1}},403)
        assert client.call(path)['data']==item
        client.call(f'blog-tags/{tag}','DELETE',dict(versions={str(tag):1}),409)
        assert client.call(path)['data'] == item
        assert item['tag_ids'] == [tag] and client.call(path)['related']['tag_ids'] == labels
        client.call(path,'PATCH',dict(versions={'2':1},tag_ids=[other],stock=99,variants=[]),422)
        assert client.call(path)['data'] == item
        with sqlite3.connect(db) as connection:
            role, = connection.execute("SELECT id FROM admin_roles WHERE name='administrator'").fetchone()
            connection.execute("DELETE FROM admin_role_permissions WHERE role_id=? AND ability='blog.tag.view_any'",(role,))
        client.call(options,expected=403)
        hidden = client.call(path)
        assert 'tag_ids' not in hidden['data'] and 'tag_ids' not in hidden['related']
        assert set(hidden['related'])=={'collection_id','gallery','portrait'}
        assert [s['name'] for s in client.call('schemas/products')['data']['selects']]==['collection_id','gallery','portrait']
        client.call(path,'PATCH',dict(versions={'2':1},tag_ids=[],variants=[]),403)
        with sqlite3.connect(db) as connection:
            connection.execute("INSERT INTO admin_role_permissions(role_id,ability) VALUES(?,'blog.tag.view_any')",(role,))
        assert client.call(path)['data']==item
        assert record==2 and item['variants']==[dict(id=2,sku='Blue',price=990)]
        client.call(path,'PATCH',dict(stock=999,versions={'2':1},variants=[dict(id=1,sku='Private',price=2)]),422)
        client.call(path,'PATCH',dict(stock=999,versions={'2':1},variants=[dict(id=3,sku='Case',price=2)]),422)
        assert client.call(path)['data']==item
        assert low_stock() == '1'
        client.call(path, 'PATCH', {'stock':20,'gallery':[front], 'versions':{str(record):1}})
        client.call(path, 'DELETE', {'versions':{str(record):1}}, 409)
        assert low_stock() == '0'
        client.call(f'media/{back}','DELETE',expected=204)
        client.call(f'media/{front}','DELETE',expected=409)
        client.call(path, 'DELETE', {'versions':{str(record):2}})
        assert client.call('products')['meta']['total'] == 0
        client.call(path,expected=404)
        assert client.call('products/trash')['data'][0]['$display']=={'stock':'库存 20'}
        client.call(f'media/{front}','DELETE',expected=409)
        client.call(path+'/restore','POST',dict(versions={str(record):2}),409)
        client.call(path+'/restore','POST',dict(versions={str(record):3}))
        restored=client.call(path+'?blocks=1')
        assert restored['data']['variants']==item['variants']
        assert restored['data']['tag_ids']==[tag] and restored['data']['gallery']==[front]
        assert restored['data']['portrait']==front and restored['data']['collection_id']==cups
        assert restored['history'][0]['event']=='admin.api.products.restore_deleted'
        client.call(path,'DELETE',dict(versions={str(record):4}))
        client.call(path+'/force','DELETE',dict(versions={str(record):5}))
        assert client.call('products/trash')['meta']['total']==0
        print('Shop custom display, trash, restore, history and final purge PASS')
        client.call(f'media/{front}','DELETE',expected=204)
        bowls=category('Bowls',kitchen)
        client.call('shop-catalog/reorder','POST',dict(parent=kitchen,ids=[bowls,cups],versions={str(cups):1,str(bowls):1}))
        rows=client.call('shop-catalog?tree=1')['data']
        assert [r['caption'] for r in rows if r['above']==kitchen]==['Bowls','Cups']
        for key in [cups,bowls,kitchen]:
            client.call(f'shop-catalog/{key}','DELETE',dict(versions={str(key):1 if key==kitchen else 2}))
        if '--typescript' in sys.argv:
            from typescript import verify
            from playwright.sync_api import expect, sync_playwright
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
                    page.goto(base+'/products?locale=en&edit=new')
                    page.locator('#title').fill('Shop browser')
                    page.locator('#stock').fill('17')
                    page.locator('[data-child="variants"]').get_by_role('button',name='Add row').click()
                    page.locator('#variants_0_sku').fill('Box')
                    page.locator('#variants_0_price').fill('12')
                    with page.expect_response('**/products') as created:
                        page.locator('.editor-actions button[type=submit]').click()
                    assert created.value.status==201,created.value.text()
                    # 保存后独立页会跳转。通过列表核对持久化并取回新主键。
                    saved,=client.call('products?search=Shop%20browser')['data']
                    assert saved['title']=='Shop browser' and saved['stock']==17
                    item=saved['id']
                    with replica(binary,root,dict(env,APP_HOST='127.0.0.1',APP_ENV='local')) as peer:
                        token_clients(browser,peer,db,client,call,item)
                        verify(Path(os.environ['ADMIN_CLIENT_DIR']),peer,call('admin:openapi').encode(),
                               'shop_client.mts',item)
                    page.goto(base+f'/products?locale=en&edit={item}')
                    expect(page.locator('#title')).to_have_value('Shop client')
                    expect(page.locator('#stock')).to_have_value('23')
                    expect(page.locator('#variants_0_sku')).to_have_value('Bundle')
                    expect(page.locator('#variants_0_price')).to_have_value('25')
                    client.call(f'products/{item}','DELETE',dict(versions={str(item):3}))
                    client.call(f'products/{item}/force','DELETE',dict(versions={str(item):4}))
                    print('Shop browser create, independent client edit and browser read back PASS')
                finally:
                    browser.close()
            assert client.call('products')['meta']['total']==0
        print('Shop custom parent, scoped selection, forged ID, filter and cycle protection PASS')
        print('Shop multi-image and portrait limits, reuse, removal and release PASS')
    with sqlite3.connect(db) as connection:
        assert connection.execute("SELECT COUNT(*) FROM shop_product_tag").fetchone() == (0,)
        assert connection.execute("SELECT name FROM blog_tags ORDER BY id").fetchall() == [('External',),('Kitchen',)]
        assert connection.execute('SELECT owner_type,sku FROM shop_variants ORDER BY id').fetchall()==[('other','Private'),('Product','Case')]
        assert connection.execute('SELECT author_id,title FROM products').fetchall() == [(2,'其他商户')]
    print('Shop using Blog tag options, scopes, revocation and detach PASS')
    print('Shop generated CRUD, ownership, hooks, inventory dashboard PASS')


def make_components(root,src,call):
    for reserved in ('Update','ViewAnyAction','ForceDelete','Import','Export'):
        call('make:admin-action',reserved,'--module=Shop',fail=True)
    for kind,directory,name,slug in [
        ('page','pages','Inventory','inventory_page'),
        ('widget','widgets','Restock','restock_widget'),
        ('action','actions','Approve','approve_action'),
    ]:
        command='make:admin-'+kind
        assert '--module' in call('help',command) and '--dry-run' in call('help',command)
        call(command,'../Bad',fail=True)
        call(command,'Other/Nested',fail=True)
        call(command,name,'--module=Unknown',fail=True)
        args=(command,name,'--module=Shop')
        file=src/'admin'/directory/(slug+'.rs')
        prior={p:p.read_bytes() for p in src.rglob('*.rs')}
        preview=call(*args,'--dry-run')
        assert file.name in preview and prior=={p:p.read_bytes() for p in src.rglob('*.rs')}
        call(*args)
        assert file.is_file() and '内容相同' in call(*args,'--dry-run')
        assert file.name in call(command,name+kind.title(),'--module=Shop','--dry-run')
        source=file.read_text()
        if kind!='action':
            source=source.replace('请按当前用户的数据范围加载区块内容。',name+' custom content')
        file.write_text(source+'\n// 商城保留定制\n')
        after={p:p.read_bytes() for p in src.rglob('*.rs')}
        conflict=call(*args,'--dry-run')
        assert '冲突' in conflict and '商城保留定制' not in conflict
        call(*args,fail=True)
        assert after=={p:p.read_bytes() for p in src.rglob('*.rs')}
    call('make:admin-page','Warehouse')
    assert (root/'app/admin/pages/warehouse_page.rs').is_file()


def run(root, binary):
    for file in ['Cargo.toml', 'Cargo.lock', 'vendor/openrust-admin/Cargo.toml',
                 'modules/blog/Cargo.toml', 'modules/forum/Cargo.toml']:
        (root / file).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(file, root / file)
    db = root / 'app.sqlite'
    db.touch()
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a' * 32,
               DB_CONNECTION='sqlite', DB_DATABASE=str(db), DB_URL='', DATABASE_URL='',
               CACHE_STORE='file', SESSION_DRIVER='file', QUEUE_CONNECTION='sync')

    def call(*args, fail=False):
        proc = subprocess.run([binary, 'artisan', *args], env=env, cwd=root, capture_output=True,
                              text=True, timeout=900 if args[0]=='install:admin' else 30)
        assert (proc.returncode != 0) == fail, (args, proc.stdout, proc.stderr)
        return proc.stdout

    manifest = root / 'Cargo.toml'
    initial = manifest.read_bytes()
    for feature in ['admin', 'blog', 'forum']:
        assert feature in call('install:' + feature, '--dry-run')
    capabilities = set(tomllib.loads(initial.decode())['features']) - {'default', 'standalone', 'blog', 'forum'}
    for mode in [[], ['--api-only']]:
        plan = call('install:admin', *mode, '--dry-run')
        planned = set(plan.strip().removesuffix('。').split()[-1].split('、'))
        expected = capabilities - {'admin'} if mode else capabilities
        assert planned == expected, (expected ^ planned, plan)
    call('make:module', '../Bad', fail=True)
    call('make:module', 'Default', fail=True)
    call('make:module', 'Admin', fail=True)
    call('module:enable', 'Settings', '--dry-run', fail=True)
    assert manifest.read_bytes() == initial
    call('make:module', 'Shop')
    updated = manifest.read_bytes()
    assert tomllib.loads(updated.decode())['features']['shop'] == ['admin-api', 'dep:module-shop']
    modules = call('module:list')
    assert 'shop:' in modules and 'admin:' not in modules, modules
    for action in ['install', 'enable', 'disable']:
        assert 'shop' in call('module:' + action, 'Shop', '--dry-run')
    call('make:module', 'Shop', fail=True)
    assert manifest.read_bytes() == updated
    call('make:model', 'Product', '--module=Shop')
    call('make:controller', 'ProductController', '--module=Shop')
    src = root / 'modules/shop/src'
    assert (src / 'providers/mod.rs').is_file()
    assert (src.parent / 'build.rs').is_file()
    migrations = src.parent / 'database/migrations'
    assert (migrations / '.gitkeep').is_file()
    dependencies = tomllib.loads((src.parent / 'Cargo.toml').read_text())['dependencies']
    assert dependencies['openrust-admin'] == {'path': '../../vendor/openrust-admin', 'default-features': False}
    assert (src / 'models/product.rs').is_file()
    assert (src / 'http/controllers/product_controller.rs').is_file()
    assert not (root / 'app').exists()
    call('module:migrate', 'Shop', fail=True)
    call('module:seed', 'Blog', '--force', fail=True)
    call('module:migrate', 'Blog', '--force')
    with sqlite3.connect(db) as connection:
        tables = {row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        assert {'blog_articles','blog_article_revisions'} <= tables and not tables.intersection({'admin_roles', 'users', 'forum_topics'}), tables
    call('module:migrate', 'Forum', '--force')
    call('module:migrate', 'Blog', '--force')
    if '--compile' in sys.argv:
        revision = os.environ.get('ADMIN_UPGRADE_TARGET', 'HEAD')
        with subprocess.Popen(['git', 'archive', revision, '.', ':(exclude)Cargo.toml'], stdout=subprocess.PIPE) as archive:
            with tarfile.open(fileobj=archive.stdout, mode='r|') as snapshot:
                snapshot.extractall(root, filter='data')
            assert archive.wait() == 0
        assert manifest.read_bytes() == updated
        assert not (root / 'modules/admin').exists()
        subprocess.run(['cargo', 'tree', '-q', '--offline', '--features', 'shop'], cwd=root,
                       stdout=subprocess.DEVNULL, check=True)
        instructions = call('install:admin')
        assert 'make:module' in instructions and 'vendor/openrust-admin' in instructions
        installed = manifest.read_bytes()
        call('install:admin')
        assert manifest.read_bytes() == installed
        call('install:api','--without-migration-prompt','--no-interaction')
        assert 'User, sanctum' in (root / 'config/auth.rs').read_text()
        (src / 'models/product.rs').write_text('''use openrust::model::model;

#[model(fillable = ["title", "stock"])]
pub struct Product {
    pub id: u64,
    pub title: String,
    pub stock: i64,
    pub revision: i64,
}
''')
        with (src / 'lib.rs').open('a') as lib:
            lib.write('''
pub mod models { pub mod product; }
pub mod http { pub mod controllers { pub mod product_controller; } }
#[openrust::database::seeder(default)]
async fn seed_shop() -> openrust::support::ProviderResult {
    openrust::support::facades::Db::connection(None)?
        .statement("CREATE TABLE shop_marker (id INTEGER)", &[]).await?;
    Ok(())
}
''')
        # 明确启用依赖模块，使其同时参与应用级发现。Shop 单独持有中间表。
        shop_manifest = src.parent / 'Cargo.toml'
        shop_manifest.write_text(shop_manifest.read_text().replace(
            '[dependencies]', '[dependencies]\nmodule-blog = { path = "../blog" }'))
        assert manifest.read_text().count('"dep:module-shop"') == 1
        manifest.write_text(manifest.read_text().replace('"dep:module-shop"', '"dep:module-shop", "blog"'))
        assert 'blog' in tomllib.loads(manifest.read_text())['features']['shop']
        build = ['cargo', 'build', '-q', '--offline', '-p', 'openrust', '--features', 'shop']
        subprocess.run(build, cwd=root, check=True)
        binary = Path(os.environ['CARGO_TARGET_DIR']) / 'debug' / ('main.exe' if os.name == 'nt' else 'main')
        assert call('package:discover').split().count('openrust-admin') == 1
        status = call('install:list')
        for feature in capabilities - {'admin-excel'}:
            assert f'{feature}: 已启用，当前二进制已编译' in status, (feature, status)
        assert 'admin.api.session' in call('route:list')
        call('module:seed', 'Shop', '--force')
        with sqlite3.connect(db) as connection:
            connection.execute('SELECT id FROM shop_marker')
        # 空目录已编译过，新增文件后无需手工修改 Provider 或清理缓存。
        article, = (root / 'modules/blog/database/migrations').glob('*_create_blog_articles.rs')
        (migrations / '2026_12_19_000000_create_products.rs').write_text(
            article.read_text().replace('"blog_articles"', '"products"')
            .replace('table.long_text("content");', 'table.big_integer("stock");'))
        subprocess.run([*build, '--locked'], cwd=root, check=True)
        call('module:migrate', 'Shop', '--force')
        make = ('make:admin-resource', 'Product', '--module=Shop', '--generate')
        prior = {p:p.read_bytes() for p in src.rglob('*.rs')}
        preview=call(*make,'--dry-run','--exclude=stock')
        assert 'product_resource.rs' in preview and 'Field::new("stock"' not in preview
        call(*make,'--exclude=id',fail=True)
        assert prior == {p:p.read_bytes() for p in src.rglob('*.rs')}
        call(*make)
        assert '内容相同' in call(*make,'--dry-run')
        product = src / "admin/resources/product_resource.rs"
        assert 'Err(openrust::abort(403).into())' in product.read_text()
        assert 'Db::table(' not in product.read_text()
        # 保留生成器提供的字段、注册及表单规则，仅由模块补充范围、业务约束和工作台。
        prefix = product.read_text().split('    // 授权前', 1)[0]
        assert 'Field::new("stock"' in prefix and 'Field::new("summary"' not in prefix
        extension = Path(__file__).parents[1] / 'fixtures/admin/shop.stub'
        make_components(root,src,call)
        product.write_text(prefix + "    const ACTIONS: &'static [openrust_admin::Action] = &[crate::admin::actions::approve_action::ACTION, RESTOCK];\n" + extension.read_text())
        customized = {p:p.read_bytes() for p in src.rglob('*.rs')}
        preview = call(*make,'--dry-run')
        assert '冲突' in preview and 'LowStock' not in preview
        call(*make, fail=True)
        assert customized == {p:p.read_bytes() for p in src.rglob('*.rs')}
        subprocess.run([*build, '--locked'], cwd=root, check=True)
        assert '/products' in call('admin:openapi')
        for _ in range(2):
            call('module:migrate', 'Shop', '--force')
        with sqlite3.connect(db) as connection:
            tables = {row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")}
            assert {'products', 'shop_marker', 'blog_articles', 'forum_topics'} <= tables, tables
            assert not tables.intersection({'admin_roles', 'users'}), tables
        shop_http(root, binary, env, db, call)
    print('Admin modules PASS')


if __name__ == '__main__':
    # 安装预检会在宿主内创建独立 Cargo 目录，不能嵌入守卫的可弃置测试输出目录。
    parent = Path.cwd() / 'target/tmp' if '--compile' in sys.argv else os.environ['TMPDIR']
    with tempfile.TemporaryDirectory(dir=parent, prefix='admin-modules-') as folder:
        run(Path(folder).resolve(), Path(sys.argv[1]).resolve())
