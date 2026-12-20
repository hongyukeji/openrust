"""用应用 User 模型及空白夹具验证生成预览和源码保护。"""
from pathlib import Path
import argparse
import os
import subprocess
import tempfile

from databases import database


def check(root, binary, driver):
    params, sql, tables = database(driver, root)
    assert not sql(tables)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV='testing', APP_KEY='x'*32,
               DB_CONNECTION=driver, DB_URL='', DATABASE_URL='', DB_PREFIX='',
               SESSION_DRIVER='file', CACHE_STORE='array', **params)

    def command(*args, success=True):
        result = subprocess.run([binary, 'artisan', 'make:admin-resource', 'User', '--generate', *args],
                                cwd=root, env=env, capture_output=True, text=True, timeout=30)
        assert (result.returncode == 0) == success, (args, result.returncode, result.stdout, result.stderr)
        return result.stdout

    app = root/'app'
    app.mkdir()
    entry = app/'mod.rs'
    entry.write_text('pub(crate) mod models;\n')
    column = 'name VARCHAR(34)'
    if driver == 'mysql':
        column += """ COMMENT '显示名称'"""
    identity = {'sqlite': 'INTEGER', 'mysql': 'BIGINT AUTO_INCREMENT', 'pgsql': 'BIGSERIAL'}[driver]
    sql(f'CREATE TABLE users(id {identity} PRIMARY KEY, {column}, email VARCHAR(240) NOT NULL, password TEXT, remember_token TEXT)')
    if driver == 'pgsql':
        sql("COMMENT ON COLUMN users.name IS '显示名称'")
    sql("INSERT INTO users(id,name,email) VALUES (7,'Before','owner@example.test')")
    before = entry.read_bytes()
    preview = command('--dry-run','--exclude=email')
    assert 'user_resource.rs' in preview and 'mod user_resource;' in preview, preview
    assert 'sometimes|nullable|string|max:34' in preview, preview
    if driver != 'sqlite':
        assert '显示名称' in preview, preview
    for column in ('password','remember_token','email'):
        assert f'"{column}"' not in preview
    command('--exclude=id',success=False)
    command('--exclude=unknown',success=False)
    assert entry.read_bytes() == before and not (app/'admin').exists()

    resource = app/'admin/resources/user_resource.rs'
    command('--exclude=email')
    generated = resource.read_text()
    assert generated in preview and '内容相同' in command('--exclude=email','--dry-run')
    resource.write_text('// custom guard\n'+generated)
    custom = resource.read_bytes()
    conflict = command('--dry-run')
    assert '冲突' in conflict and 'custom guard' not in conflict and '"email"' in conflict
    command(success=False)
    assert resource.read_bytes() == custom
    # 预览和写入都不能跟随目标软链接。
    if os.name != 'nt':
        original = resource.with_suffix('.saved')
        resource.rename(original)
        resource.symlink_to(original)
        command('--dry-run', success=False)
        command(success=False)
        assert original.read_bytes() == custom and resource.is_symlink()
    assert sql('SELECT name FROM users WHERE id=7') == ['Before']
    print(driver, 'resource preview, exclusions, nullable columns, conflict and customization PASS')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--driver', choices=['sqlite','mysql','pgsql'],required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as folder:
        check(Path(folder),args.binary.resolve(),args.driver)
