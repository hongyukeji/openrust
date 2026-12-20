"""用两个进程和生成的 TypeScript 客户端核对清理授权与成员变动。"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from databases import Client, replica
from modes import check, install
from typescript import verify


def run(binary, driver, root):
    client = Path(os.environ['ADMIN_CLIENT_DIR']).resolve()
    assert client.is_relative_to(Path(os.environ['CARGO_TARGET_DIR']).resolve().parents[1])
    host = install(root, driver)
    check(binary, host, ['blog', 'forum'], {})
    root, env, sql, _ = host
    sql("INSERT INTO users(name,email,password) SELECT 'Peer','peer@example.test',password FROM users WHERE id=1")
    with replica(binary, root, env) as first, replica(binary, root, env) as second:
        admin = Client(first, 'admin', '/api')
        role = admin.call('roles', 'POST', dict(name='Review desk', abilities=['admin.access']), 201)['data']['id']
        sql(f"INSERT INTO admin_role_permissions(role_id,ability) VALUES ({role},'old.review')")
        spec = subprocess.check_output([binary, 'artisan', 'admin:openapi'], cwd=root, env=env, timeout=30)
        for account in (1,2):
            sql("INSERT INTO notifications(id,type,notifiable_type,notifiable_id,data,created_at) "
                f"""VALUES ('00000000-0000-4000-8000-{account:012d}','client.fixture','openrust.admin',{account},'{{"title":"Inbox"}}','2026-12-20 00:00:00')""")
        verify(client, second, spec, 'inbox_client.mts')
        assert not admin.call('notifications?unread=1&type=client.fixture')['data']
        assert sql("SELECT notifiable_id FROM notifications WHERE type='client.fixture' AND read_at IS NULL") == ['2']
        admin.call('me/activity?actor=2',expected=422)
        verify(client, second, spec, 'dictionary_client.mts')
        dictionary, = admin.call('dashboard/dictionaries')['data']['items']
        discussion, question = dictionary['entries']
        assert dictionary['revision'] == 2 and discussion['value'] == 'discussion'
        assert not question['enabled'] and question['hant'] == '問答' and question['color'] == '#006688'
        schema = admin.call('schemas/forum-topics?locale=en')['data']
        assert schema['form']['properties']['kind']['enum'] == ['discussion']
        assert schema['form']['properties']['kind']['x-enum-labels'] == ['Community']
        admin.call('forum-topics', 'POST', dict(title='Rejected', content='Example', kind='question'), 422)
        verify(client, second, spec, 'organization_client.mts')
        directory = admin.call('organization')['data']
        assert len(directory['companies']) == 1 and directory['companies'][0]['is_default']
        assert not directory['departments'] and not directory['positions']
        assert not sql('SELECT user_id FROM admin_assignments')
        assert not sql('SELECT role_id FROM admin_role_users WHERE user_id=2')
        builtin, = sql("SELECT id FROM admin_roles WHERE name='administrator'")
        assert sql(f'SELECT user_id FROM admin_role_users WHERE role_id={builtin}') == ['1']
        verify(client, second, spec, 'role_client.mts')
        assert sql(f'SELECT ability FROM admin_role_permissions WHERE role_id={role}') == ['admin.access']
        added = Client(second, 'added', '/api')
        added.call('roles/members', expected=403)
        record, = admin.call('roles/members/lookup', 'POST', dict(login='added@example.test'))['data']['items']
        assert record['name'] == 'Added' and record['status'] == 'granted'
        member = record['id']
        # 只有一名内置管理员。本人和受限账号都不能撤掉其最后一项授权。
        for actor in (admin, added):
            actor.call(f'roles/{builtin}/users/1', 'DELETE', expected=403)
            actor.call(f'roles/{builtin}', 'DELETE', expected=403)
        admin.call('roles/members/1/suspension','PUT',expected=403)
        assert sql(f'SELECT user_id FROM admin_role_users WHERE role_id={builtin}') == ['1']
        admin.call('me')
        sql(f"INSERT INTO blog_articles(author_id,title,content) VALUES({member},'Author draft','Note')")
        sql(f"INSERT INTO forum_topics(author_id,title,content,kind) VALUES({member},'My topic','Reply','discussion')")
        admin.call(f'roles/{role}/users/{member}', 'DELETE', expected=204)
        added.call('me', expected=403)
        assert not admin.call('roles/members/lookup', 'POST', dict(login='added@example.test'))['meta']['total']
        assert not sql(f'SELECT user_id FROM admin_role_users WHERE role_id={role}')
        assert sql(f'SELECT email FROM users WHERE id={member}') == ['added@example.test']
        for table,title,content in [('blog_articles','Author draft','Note'),('forum_topics','My topic','Reply')]:
            assert sql(f"SELECT title FROM {table} WHERE author_id={member} AND content='{content}'") == [title]
        print('Last administrator protection and retained Blog and Forum authorship PASS', driver)
        assert admin.call('permissions')['data']['stale'] == []
        admin.call(f'roles/{role}', 'DELETE', expected=204)
        print('Peer verification PASS', driver)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as tmp:
        run(Path(sys.argv[1]).resolve(), sys.argv[2], Path(tmp) / 'site')
