"""Webhook 路由旧用例仍依赖的临时库读取函数。短信回归见 sms_delivery.rs。"""
import os, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

def run(args, env=None, expected_error=None):
    result = subprocess.run(args, cwd=ROOT, env=env, capture_output=True, text=True, timeout=45)
    if expected_error is not None:
        assert result.returncode != 0 and expected_error in result.stderr, result.stderr
        return result.stdout
    if result.returncode:
        raise AssertionError(f"{args[-4:]} exited {result.returncode}\n{result.stdout}{result.stderr}")
    return result.stdout


def database_container():
    if os.environ.get("TEST_SMS_SQLITE") == "1":
        return os.environ["SMS_SQLITE_PATH"]
    name = "ACCEPTANCE_POSTGRES_CONTAINER" if os.environ.get("TEST_POSTGRES_URL") else "ACCEPTANCE_MYSQL_CONTAINER"
    return os.environ[name]


def database_settings():
    postgres = os.environ.get("TEST_POSTGRES_URL")
    mysql = os.environ.get("TEST_MYSQL_URL")
    sqlite = os.environ.get("TEST_SMS_SQLITE") == "1"
    if sum(map(bool, (postgres, mysql, sqlite))) != 1:
        raise RuntimeError("Select exactly one isolated PostgreSQL/MySQL wrapper or temporary SQLite test")
    if sqlite:
        return "sqlite", None
    if postgres:
        assert os.environ.get("REQUIRE_POSTGRES") == "1"
        return "pgsql", postgres
    assert os.environ.get("REQUIRE_MYSQL") == "1"
    return "mysql", mysql


def database_rows(container, query, *, write=False):
    if os.environ.get("TEST_SMS_SQLITE") == "1":
        import sqlite3
        from contextlib import closing
        # SQLite WAL 读取可能需要在此隔离目录建立共享内存。rw 不创建缺失的库。
        with closing(sqlite3.connect(f"file:{container}?mode=rw", uri=True)) as connection:
            if not write:
                connection.execute("PRAGMA query_only=ON")
            rows = []
            for statement in query.split(";"):
                if statement.strip():
                    rows.extend("\t".join("" if value is None else str(value) for value in row)
                                for row in connection.execute(statement))
            if write:
                connection.commit()
            return "\n".join(rows)
    if os.environ.get("TEST_POSTGRES_URL"):
        return run([
            "docker", "exec", container, "sh", "-ec",
            'PGPASSWORD="$POSTGRES_PASSWORD" psql -h 127.0.0.1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" -At -F "\t" -c "$1"',
            "openrust-sms-test", query,
        ]).removesuffix("\n")
    return run([
        "docker", "exec", container, "sh", "-ec",
        'MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -uroot --default-character-set=utf8mb4 --batch --raw --skip-column-names "$MYSQL_DATABASE" -e "$1"',
        "sh", query,
    ]).removesuffix("\n")
