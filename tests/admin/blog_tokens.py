"""在临时宿主显式开放文章令牌，生产模块仍默认只支持会话。"""
import hashlib
import json
import secrets
import sqlite3
import urllib.error
import urllib.request


def verify_tokens(browser, peer, db, client, call):
    """独立服务和触屏浏览器使用不同主体，复查另一进程撤权和撤销。"""
    spec = json.loads(call('admin:openapi', '--bearer'))
    base, = spec['servers']
    assert base['url'] == '/api/admin/token/v1'
    assert not any(p in spec['paths'] for p in ('/blog-tags','/forum-topics','/roles','/products'))
    read = spec['paths']['/blog-articles']['get']['x-ability']
    scopes = ['admin.access', read]
    with sqlite3.connect(db) as connection:
        connection.execute("INSERT INTO users(id,name,email,password) VALUES (2,'Service','service@example.test','unused')")
        other = connection.execute(
            "INSERT INTO blog_articles(author_id,title,content) VALUES(2,'Service draft','body')"
        ).lastrowid
    item = client.call('blog-articles','POST',dict(title='Editor draft',content='body'),201)['data']['id']
    assert item != other
    role = client.call('roles','POST',dict(name='Service', abilities=scopes),201)['data']['id']
    grant = f'roles/{role}/users/2'
    client.call(grant, 'PUT', expected=204)

    def issue(owner, abilities):
        secret = secrets.token_hex(32)
        digest = hashlib.sha256(secret.encode()).hexdigest()
        with sqlite3.connect(db) as connection:
            key = connection.execute(
                "INSERT INTO personal_access_tokens(tokenable_type,tokenable_id,name,token,abilities,created_at,updated_at)"
                " VALUES ('app::models::User',?,'Blog',?,?,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
                (owner, digest, json.dumps(abilities))).lastrowid
        return key, f'Bearer {key}|{secret}'

    service_id, service = issue(2, ['*'])
    mobile_id, mobile = issue(1, scopes)
    url = f'http://localhost:{peer}' + base['url'] + '/blog-articles'

    def query(method, status):
        request = urllib.request.Request(url, method=method, headers={'Accept':'application/json','Authorization':service})
        try:
            response = urllib.request.urlopen(request,timeout=10)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == status and not response.headers.get('Set-Cookie'), response.status
            if status == 200:
                assert [row['id'] for row in json.load(response)['data']] == [other]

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
    print('Blog independent service and mobile Chromium scope, role removal and revocation PASS')
