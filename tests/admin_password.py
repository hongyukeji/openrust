"""在隔离库和伪终端中验证本地管理员凭据恢复。"""
import argparse
import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from admin_articles import Client
from admin_databases import database, replica

SECRET = b'New!Admin7843'


def dialogue(binary, root, env, user, steps, expected, success=False, before_confirm=None):
    import fcntl
    import pty
    import select
    import termios

    def terminal():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    master, slave = pty.openpty()
    try:
        with subprocess.Popen([binary, 'artisan', 'admin:reset-password', str(user)],
                              cwd=root, env=env, stdin=slave, stdout=slave, stderr=slave,
                              preexec_fn=terminal) as child:
            initial = termios.tcgetattr(slave)
            secrets = [answer for _, answer in steps if len(answer) > 3]

            def receive(label=None):
                deadline = time.monotonic()+30
                result = b''
                while True:
                    if select.select([master], [], [], 0.1)[0]:
                        chunk = os.read(master, 65536)
                        if not chunk:
                            child.wait(timeout=5)
                            assert label is None, label
                            return result
                        result += chunk
                        assert all(secret not in result for secret in secrets)
                    elif child.poll() is not None:
                        assert label is None, label
                        return result
                    if label and label.encode() in result and result.endswith(b' > '):
                        return result
                    if time.monotonic() > deadline:
                        raise TimeoutError(label)

            try:
                for label, answer in steps:
                    receive(label)
                    if label in ('密码', '确认密码'):
                        assert not termios.tcgetattr(slave)[3] & termios.ECHO
                    if before_confirm and label == '重置管理员':
                        before_confirm()
                    os.write(master, answer+b'\r')
                result = receive()
                assert (child.returncode == 0) == success, (user, expected, child.returncode)
                assert expected.encode() in result, expected
                assert termios.tcgetattr(master) == initial
            finally:
                if child.poll() is None:
                    child.kill()
    finally:
        os.close(slave)
        os.close(master)


def run(root, binary, driver, host):
    params, sql, _ = database(driver, root)
    executable = root / binary.name
    shutil.copy2(binary, executable)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='a'*32,
               APP_URL='http://localhost', APP_HOST='127.0.0.1', DB_CONNECTION=driver,
               DB_URL='', DATABASE_URL='', DB_PREFIX='', SESSION_DRIVER='file',
               CACHE_STORE='file', QUEUE_CONNECTION='sync', BCRYPT_ROUNDS='4', **params)

    def artisan(*args, fail=False, **options):
        cmd = subprocess.run([executable, 'artisan', *args], cwd=root, env=env,
                             capture_output=True, timeout=45, **options)
        assert (cmd.returncode != 0) == fail, args
        return cmd.stdout + cmd.stderr

    assert b'admin:reset-password' in artisan('help', 'admin:reset-password')
    artisan('migrate', '--force')
    sql("INSERT INTO users(name,email,password,remember_token) VALUES"
        " ('Fixture','admin@example.test','$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2','old')")
    sql("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1")
    artisan('admin:user', '1')
    snapshot = 'SELECT password FROM users WHERE id=1'
    original = sql(snapshot)
    prefix = (executable, root, env)
    if host:
        dialogue(*prefix, 1, [], '由宿主接管')
        assert sql(snapshot) == original
        print('Host login recovery ownership PASS')
        return
    artisan('admin:reset-password', '0', fail=True)
    artisan('admin:reset-password', '1', '--no-interaction', fail=True)
    artisan('admin:reset-password', '1', fail=True, input=SECRET+b'\n')
    for user in (2, 999):
        dialogue(*prefix, user, [], '未停用的内置管理员')
    sql("INSERT INTO admin_suspensions(user_id) VALUES (1)")
    dialogue(*prefix, 1, [], '未停用的内置管理员')
    sql("DELETE FROM admin_suspensions WHERE user_id=1")
    dialogue(executable, root, dict(env, AUTH_PASSWORD_RESET_TOKEN_TABLE='custom_reset'),
             1, [], '自定义密码重置服务')
    assert sql(snapshot) == original
    dialogue(*prefix, 1, [('密码', b'abc')], '密码至少')
    dialogue(*prefix, 1, [('密码', SECRET), ('确认密码', b'Mismatch!674')], '两次输入')

    def answers(value, confirm=b'yes'):
        return [('密码', value), ('确认密码', value), ('重置管理员', confirm)]

    dialogue(*prefix, 1, answers(SECRET, b'no'), '已取消')
    dialogue(*prefix, 1, answers(b'admin-session-fixture'), '原密码不同')
    sql("INSERT INTO password_reset_tokens(email,token) VALUES ('admin@example.test','!active')")
    dialogue(*prefix, 1, answers(SECRET), '重置请求在处理中')
    assert sql(snapshot) == original and sql('SELECT token FROM password_reset_tokens') == ['!active']
    sql("UPDATE password_reset_tokens SET token='pending'")
    assert sql("SELECT remember_token FROM users WHERE id=1") == ['old']

    # 令牌已撤销后令用户更新失败，验证两者仍由同一事务保护。
    if driver == 'sqlite':
        sql("CREATE TRIGGER reject_reset BEFORE UPDATE OF password ON users "
            "BEGIN SELECT RAISE(ABORT, 'fixture'); END")
    elif driver == 'mysql':
        sql("CREATE TRIGGER reject_reset BEFORE UPDATE ON users FOR EACH ROW "
            "SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='fixture'")
    else:
        sql("CREATE FUNCTION reset_failure() RETURNS trigger LANGUAGE plpgsql "
            "AS $$ BEGIN RAISE EXCEPTION 'fixture'; END; $$")
        sql("CREATE TRIGGER reject_reset BEFORE UPDATE OF password ON users "
            "FOR EACH ROW EXECUTE FUNCTION reset_failure()")
    dialogue(*prefix, 1, answers(SECRET), '重置失败')
    assert sql(snapshot) == original and sql('SELECT token FROM password_reset_tokens') == ['pending']
    sql('DROP TRIGGER reject_reset' + (' ON users' if driver == 'pgsql' else ''))
    if driver == 'pgsql':
        sql('DROP FUNCTION reset_failure()')

    with replica(executable, root, env) as port, replica(executable, root, env) as other:
        first, second = Client(port, 'admin', '/api'), Client(other, 'admin', '/api')

        def change():
            dialogue(*prefix, 1, answers(SECRET), '已重置管理员用户', True)

        dialogue(*prefix, 1, answers(b'Stale!456Fixture'), '密码已被其他操作修改', before_confirm=change)
        assert sql(snapshot) != original
        assert sql("SELECT password FROM users WHERE id=2") == original
        assert sql("SELECT id FROM users WHERE id=1 AND remember_token IS NULL") == ['1']
        assert not sql("SELECT email FROM password_reset_tokens")
        for client in (first, second):
            client.call('me', expected=401)
        first.token = first.call('session')['data']['csrf_token']
        first.call('login', 'POST', dict(email='admin@example.test', password='admin-session-fixture'), 401)
        result = first.call('login', 'POST', dict(email='admin@example.test', password=SECRET.decode()))
        assert result['data']['allowed']
        first.call('audit?event=admin.console.arbitrary', expected=422)
        events = first.call('audit?event=admin.console.password.reset')['data']['items']
        assert len(events) == 1 and events[0]['user'] == 1 and events[0]['actor'] is None
        assert events[0]['event'] == 'admin.console.password.reset' and events[0]['status'] == 200
        assert SECRET.decode() not in str(events)
    print('CLI reset, cancel, hidden input, claim, concurrent reset, two sessions and audit PASS', driver)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('binary', type=Path)
    parser.add_argument('--driver', choices=['sqlite','mysql','pgsql'], default='sqlite')
    parser.add_argument('--host', action='store_true')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='admin-password-') as directory:
        run(Path(directory), args.binary.resolve(), args.driver, args.host)
