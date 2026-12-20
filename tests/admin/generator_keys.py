"""仅在空白隔离库验证生成器不会把复合主键误认成单行标识。"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from databases import database


def run(binary, driver):
    with tempfile.TemporaryDirectory(prefix="admin-keys-") as directory:
        root = Path(directory)
        params, sql, tables = database(driver, root)
        assert not sql(tables), "请使用空白隔离库"
        env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV="testing", APP_KEY="k"*32,
                   DB_CONNECTION=driver, DB_URL="", DATABASE_URL="", DB_PREFIX="",
                   SESSION_DRIVER="file", CACHE_STORE="array", QUEUE_CONNECTION="sync", **params)
        (root/"app").mkdir()
        module = root/"app/mod.rs"
        module.write_text("// 保留\n")

        def generate(*args):
            return subprocess.run([binary, "artisan", "make:admin-resource", "User", *args], env=env, cwd=root, text=True,
                                  capture_output=True, timeout=35)

        identity = {"sqlite":"INTEGER", "mysql":"BIGINT AUTO_INCREMENT", "pgsql":"BIGSERIAL"}[driver]
        for pk in [f"id {identity}, tenant INTEGER, PRIMARY KEY(id,tenant)",
                   "id VARCHAR(80) PRIMARY KEY", "id BIGINT NOT NULL PRIMARY KEY"]:
            sql(f"CREATE TABLE users (name VARCHAR(128), {pk})")
            for flags in [("--generate", "--dry-run"), ("--generate",), ("--global",), ("--global", "--generate")]:
                proc=generate(*flags)
                assert proc.returncode==1 and "自增整数" in proc.stdout+proc.stderr, (pk,proc)
                assert not (root/"app/admin").exists() and module.read_text()=="// 保留\n"
            sql("DROP TABLE users")
        # 不依赖命名约定。只读保护要覆盖复合外键的每一列，不能误伤其他可写列。
        sql("CREATE TABLE directory_entries (name VARCHAR(80), email VARCHAR(80), PRIMARY KEY(name,email), UNIQUE(email))")
        for local in ["email", "name,email"]:
            sql(f"CREATE TABLE users (id {identity} PRIMARY KEY, name VARCHAR(80), email VARCHAR(80), "
                f"FOREIGN KEY ({local}) REFERENCES directory_entries({local}))")
            candidate = generate("--generate", "--dry-run")
            assert candidate.returncode == 0, candidate
            for key in ["email", "name"]:
                fields = [line for line in candidate.stdout.splitlines() if f'Field::new("{key}"' in line]
                assert len(fields) == 1, candidate.stdout
                assert (".writable(" in fields[0]) == (key not in local.split(",")), fields[0]
            assert not (root/"app/admin").exists() and module.read_text()=="// 保留\n"
            sql("DROP TABLE users")
        print("Admin natural and composite foreign keys read-only PASS", driver)
        sql(f"CREATE TABLE users (id {identity} PRIMARY KEY, name VARCHAR(128), password TEXT)")
        preview=generate("--global","--generate","--dry-run")
        assert preview.returncode==0 and 'Field::new("name"' in preview.stdout, preview
        assert 'Field::new("password"' not in preview.stdout
        assert not (root/"app/admin").exists() and module.read_text()=="// 保留\n"
        assert ' = &["name"];' in preview.stdout
        for flags in [("--search=password",), ("--search=name,name",), ("--search=id",),
                      ("--search=missing",), ("--search=name", "--exclude=name"),
                      ("--search=name", "--no-search")]:
            proc=generate("--generate", *flags)
            assert proc.returncode!=0 and "--search" in proc.stderr+proc.stdout, proc
            assert not (root/"app/admin").exists() and module.read_text()=="// 保留\n"
        candidate=generate("--generate","--dry-run","--json")
        assert candidate.returncode==0,candidate
        data=json.loads(candidate.stdout)
        assert data['status']=='new' and data['line'] is None
        assert data['path']=='app/admin/resources/user_resource.rs'
        assert 'password' not in candidate.stdout and str(root) not in candidate.stdout
        assert data['search']==['name'] and any(f['name']=='name' for f in data['fields'])
        assert not (root/"app/admin").exists()
        off=generate("--generate","--no-search","--dry-run")
        assert off.returncode==0 and "const SEARCH: &'static [&'static str] = &[];" in off.stdout, off
        created=generate("--generate","--global","--search=name")
        assert created.returncode==0, created
        source=(root/"app/admin/resources/user_resource.rs").read_text()
        assert 'Field::new("name"' in source and 'Field::new("password"' not in source
        assert ' = &["name"];' in source
        same=generate("--generate","--global","--search=name","--dry-run","--json")
        assert same.returncode==0 and json.loads(same.stdout)['status']=='identical',same
        conflict=generate("--generate","--dry-run","--json")
        assert conflict.returncode==0 and json.loads(conflict.stdout)['status']=='conflict',conflict
        assert (root/'app/admin/resources/user_resource.rs').read_text()==source
        print("Generator structured preview PASS",driver)
        print("Admin single identity and primary key rejection PASS", driver)


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary",type=Path)
    parser.add_argument("driver",choices=["sqlite","mysql","pgsql"])
    args=parser.parse_args()
    run(args.binary.resolve(),args.driver)
