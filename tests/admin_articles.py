"""通过本机文章预览服务验证独立客户端的会话隔离和发布流程。"""
import argparse
import http.cookiejar
import json
import statistics
import time
import urllib.error
import urllib.parse
import urllib.request


class Client:
    def __init__(self, port, name, prefix='/service'):
        self.base = f'http://localhost:{port}{prefix}/admin/v1/'
        self.http = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.token = self.call('session')['data']['csrf_token']
        session = self.call('login', 'POST', {'email': f'{name}@example.test', 'password': 'admin-session-fixture'})
        assert session['data']['allowed']
        self.token = session['data']['csrf_token']

    def call(self, path, method='GET', body=None, expected=200):
        headers = {'Accept': 'application/json', 'Content-Type': 'application/json'}
        if method != 'GET':
            headers['X-CSRF-TOKEN'] = self.token
        req = urllib.request.Request(self.base + path, None if body is None else json.dumps(body).encode(), headers, method=method)
        try:
            response = self.http.open(req, timeout=5)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == expected, (method, path, response.status, expected)
            return json.load(response) if response.status != 204 else None


def run(port, prefix='/service'):
    admin = Client(port, 'admin', prefix)
    roles = {item['name']: item['id'] for item in admin.call('roles')['data']}
    for name, users, actions in [('作者', [7, 9], ['create', 'update', 'delete']), ('编辑', [10], ['publish'])]:
        abilities = ['admin.access', 'article.view_any', 'article.view'] + ['article.' + action for action in actions]
        if name not in roles:
            roles[name] = admin.call('roles', 'POST', {'name': name, 'abilities': abilities}, 201)['data']['id']
        for user in users:
            admin.call(f'roles/{roles[name]}/users/{user}', 'PUT', {}, 204)
    author, other, editor = (Client(port, name, prefix) for name in ('author', 'other', 'editor'))
    draft = {'title': '联调草稿', 'content': '正文仅详情可读'}
    result = author.call('articles', 'POST', dict(draft, title=''), 422)
    assert 'title' in result['errors']
    record = author.call('articles', 'POST', draft, 201)['data']['id']
    path = f'articles/{record}'
    action = path + '/actions/publish'
    listing = author.call('articles?search=' + urllib.parse.quote(draft['title']) + '&filter[status]=draft&sort=-title&per_page=1')
    assert listing['meta']['total'] == 1
    assert listing['data'] == [{'title': draft['title'], 'id': record, 'status': 'draft', 'author': 'author'}]
    assert other.call('articles')['meta']['total'] == 0
    other.call(path, expected=404)
    other.call(path, 'PATCH', {'title': '越权'}, 404)
    other.call(path, 'DELETE', expected=404)
    author.call(path, 'PATCH', {'status': 'published'}, 422)
    author.call(path, 'PATCH', {'title': '联调修改'})
    assert editor.call(path)['data']['title'] == '联调修改'
    assert editor.call(path)['data']['content'] == draft['content']
    author.call(action, 'POST', {}, 403)
    editor.call(action, 'POST', {})
    assert author.call(path)['data']['status'] == 'published'
    bulk = 'articles/bulk/publish'
    pending = [author.call('articles', 'POST', dict(draft, title=title), 201)['data']['id']
               for title in ['批量草稿甲', '批量草稿乙']]
    author.call(bulk, 'POST', {'ids': pending}, 403)
    editor.call(bulk, 'POST', {'ids': [pending[0], 999999]}, 404)
    assert author.call(f'articles/{pending[0]}')['data']['status'] == 'draft'
    assert editor.call(bulk, 'POST', {'ids': pending})['data']['ids'] == pending
    for item in pending:
        assert author.call(f'articles/{item}')['data']['status'] == 'published'
        author.call(f'articles/{item}', 'DELETE')
    role = next(item for item in admin.call('roles')['data'] if item['name'] == '编辑')
    original = {'name': role['name'], 'abilities': role['abilities']}
    target = 'roles/' + str(role['id'])
    reduced = [ability for ability in role['abilities'] if ability != 'article.publish']
    assert len(reduced) < len(role['abilities'])
    admin.call(target, 'PUT', dict(original, abilities=reduced))
    try:
        editor.call('articles/1/actions/publish', 'POST', {}, 403)
        editor.call(bulk, 'POST', {'ids': [1]}, 403)
        assert author.call('articles/1')['data']['status'] == 'draft'
    finally:
        admin.call(target, 'PUT', original)
    author.call(path, 'DELETE')
    author.call(path, expected=404)
    for client in [admin, author, other, editor]:
        client.call('logout', 'POST', {}, 204)
        client.call('me', expected=401)
    print('Admin article HTTP PASS')


def benchmark(port):
    author = Client(port, 'author')
    listing = 'articles?per_page=20'
    assert author.call(listing)['meta']['total'] == 1
    for path in [listing, 'articles/1']:
        author.call(path)
        samples = []
        for _ in range(30):
            start = time.perf_counter_ns()
            author.call(path)
            samples.append((time.perf_counter_ns() - start) / 1_000_000)
        print(f'{path} n=30 median={statistics.median(samples):.2f}ms p95={sorted(samples)[28]:.2f}ms')
    author.call('logout', 'POST', {}, 204)


def pagination(port):
    author = Client(port, 'author')
    other = Client(port, 'other')
    for index in range(12):
        author.call('articles', 'POST', {'title': f'Page {index:02}', 'content': '原正文'}, 201)
    hidden = other.call('articles', 'POST', {'title': 'Page 99', 'content': '其他作者正文'}, 201)['data']['id']
    query = 'search=Page&filter[status]=draft&sort=-title&page=2&per_page=10'
    result = author.call('articles?' + query)
    assert result['meta']['total'] == 12
    assert [row['title'] for row in result['data']] == ['Page 01', 'Page 00']
    author.call(f'articles/{hidden}', expected=404)
    for client in [author, other]:
        client.call('logout', 'POST', {}, 204)
    print(f'http://localhost:{port}/admin/articles?{query}', '其他作者编号', hidden)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--port', required=True, type=int)
    parser.add_argument('--benchmark', action='store_true', help='联调后测量单条文章列表和详情的本机响应时间')
    parser.add_argument('--pagination', action='store_true', help='准备浏览器分页、编辑及跨账号隔离夹具')
    args = parser.parse_args()
    if args.benchmark:
        deadline = time.monotonic() + 120
        while True:
            try:
                with urllib.request.urlopen(f'http://localhost:{args.port}/service/admin/v1/session', timeout=5):
                    break
            except urllib.error.URLError as error:
                if not isinstance(error.reason, ConnectionRefusedError) or time.monotonic() >= deadline:
                    raise
                time.sleep(0.25)
    run(args.port)
    if args.benchmark:
        benchmark(args.port)
    if args.pagination:
        pagination(args.port)
