"""同一隔离站点交替从内置后台和独立 API 使用文章接口。"""

import sys
import tempfile
from pathlib import Path

from admin_articles import Client
from admin_databases import replica
from admin_modes import check, install


def compare(full, pure, sql):
    resource = 'blog-articles'
    role, = sql("SELECT id FROM admin_roles WHERE name='administrator'")
    sql("INSERT INTO users(name,email,password) SELECT 'Other','other@example.test',password FROM users WHERE id=1")
    other, = sql("SELECT id FROM users WHERE email='other@example.test'")
    sql(f"INSERT INTO admin_role_users(role_id,user_id) VALUES({role},{other})")
    clients = [Client(port, 'admin', '/api') for port in (full, pure)]
    outsiders = [Client(port, 'other', '/api') for port in (full, pure)]
    # 两端都只用公开的业务接口，不以 Schema 作为请求前置条件。
    def draft(client, title):
        return client.call(resource, 'POST', dict(title=title, content='Body'), 201)['data']['id']

    error = dict(title='', content='Body')
    failures = [c.call(resource, 'POST', error, 422)['errors'] for c in clients]
    assert failures[0] == failures[1] and 'title' in failures[0]
    key = draft(clients[0], 'Parity A')
    second = draft(clients[1], 'Parity B')
    hidden = draft(outsiders[0], 'Parity C')
    listing = resource + '?search=Parity&sort=title&per_page=1&page='
    for page, expected in enumerate([key, second], 1):
        left, right = [client.call(listing + str(page)) for client in clients]
        assert left['meta'] == right['meta'] == dict(page=page, per_page=1, total=2, total_pages=2), left
        assert left['data'] == right['data'] and [i['id'] for i in left['data']] == [expected]
    path = f'{resource}/{key}'
    restore = path + '/actions/restore'

    def version(n):
        return dict(versions={str(key):n})

    for c in clients:
        c.call(f'{resource}/{hidden}', expected=404)
    for c in outsiders:
        own = c.call(listing+'1')
        assert own['meta']['total'] == 1 and own['data'][0]['id'] == hidden
        c.call(path, expected=404)
        c.call(path, 'PATCH', dict(version(1), title='Forbidden'), 404)
        c.call(restore, 'POST', dict(version(1), source_revision=1), 404)

    clients[1].call(path, 'PATCH', dict(version(1), title='Modified'))
    for c in clients:
        assert c.call(path)['data']['title'] == 'Modified'
        c.call(path, 'PATCH', dict(version(1), title='Stale'), 409)
    body = dict(version(2), source_revision=1)
    sql(f"DELETE FROM admin_role_permissions WHERE role_id={role} AND ability='blog.article.restore'")
    try:
        for c in clients:
            c.call(restore, 'POST', body, 403)
            assert c.call(path)['data']['revision'] == 2
    finally:
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES({role},'blog.article.restore')")
    clients[0].call(restore, 'POST', body)
    clients[1].call(restore, 'POST', body, 409)
    a,b = [c.call(path+'?blocks=1') for c in clients]
    assert a['data'] == b['data'] and a['data']['title'] == 'Parity A' and a['data']['revision'] == 3
    assert a['history'] == b['history'] and len(a['history']) == 3
    assert a['history'][0]['action'] == 'restore'
    print('Full and API-only clients agree on validation, pagination, scopes, actions, revocation and audit PASS', flush=True)

    # 最后独立核对可选元数据，避免业务消费者无意间依赖界面请求。
    for name in ['blog-articles', 'forum-topics']:
        a, b = [c.call('schemas/'+name)['data'] for c in clients]
        assert a == b and a['version'] == 1 and a['version_column'] == 'revision', name
    print('Optional UI schema version and authorized projection agree PASS', flush=True)


if __name__ == '__main__':
    full, pure, driver = sys.argv[1:]
    with tempfile.TemporaryDirectory() as tmp:
        host = install(Path(tmp)/'consumer', driver)
        root, env, sql, _ = host
        check(Path(full), host, ['admin','blog','forum'], {})
        with replica(Path(full),root,env) as ui, replica(Path(pure),root,env) as api:
            compare(ui, api, sql)
