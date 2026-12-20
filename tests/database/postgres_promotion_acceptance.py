"""在隔离的数据库主备上验收同一地址的 HTTP 会话和 Artisan 迁移。"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import argparse
from functools import partial
import json
import os
import secrets
import socket
import subprocess
import tempfile
import time
from contextlib import ExitStack
from http.client import HTTPConnection
from http.cookies import SimpleCookie

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from scripts.fixtures import mysql_acceptance, postgres_acceptance
from scripts.fixtures.postgres_acceptance import DATABASE, LABEL, cleanup, docker
from support.backend_gate import BackendGate, serve_in_thread


def wait_for(predicate, timeout_message):
    for _ in range(60):
        if predicate():
            return
        time.sleep(0.5)
    raise RuntimeError(timeout_message)


def postgres_sql(container, statement):
    return docker("exec", container, "psql", "-U", "acceptance", "-d", DATABASE,
                  "-v", "ON_ERROR_STOP=1", "-Atc", statement)


def mysql_sql(container, statement):
    result = subprocess.run(
        ["docker", "exec", container, "sh", "-ec",
         'MYSQL_PWD="$MYSQL_ROOT_PASSWORD" mysql -uroot -Ns "$MYSQL_DATABASE" -e "$1"',
         "mysql", statement], capture_output=True, text=True, timeout=25,
    )
    if result.returncode:
        # 只显示错误号，避免 MySQL 在语法诊断中打印复制凭据。
        error = next((line.split(" ", 2)[1] for line in result.stderr.splitlines()
                      if line.startswith("ERROR ")), "未知")
        raise RuntimeError(f"MySQL 夹具查询失败，错误号 {error}")
    return result.stdout.strip()


def port(container, private_port):
    host, number = docker("port", container, f"{private_port}/tcp").split(":")
    assert host == "127.0.0.1"
    return int(number)


def get(http_port, path, headers=None):
    http = HTTPConnection("127.0.0.1", http_port, timeout=12)
    try:
        http.request("GET", path, headers=headers or {})
        response = http.getresponse()
        response.read()
        return response.status, response.headers
    finally:
        http.close()


def stop_http(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)


def start_postgres(common, network, image):
    primary = docker("run", *common, "--name", network + "-primary", "--network-alias", "primary",
                     image, timeout=60)
    postgres_acceptance.ready(primary, lambda: False)
    docker("exec", primary, "sh", "-ec",
           'echo "host replication acceptance all scram-sha-256" >> "$PGDATA/pg_hba.conf"')
    assert postgres_sql(primary, "SELECT pg_reload_conf()") == "t"
    standby = docker("run", *common, "--name", network + "-standby", image, "bash", "-ec",
                     'install -d -o postgres -g postgres -m 700 "$PGDATA"; '
                     'gosu postgres pg_basebackup -d "host=primary user=acceptance password=$POSTGRES_PASSWORD" '
                     '-D "$PGDATA" -R -X stream -c fast; '
                     'exec gosu postgres postgres -c listen_addresses=\'*\'', timeout=60)
    postgres_acceptance.ready(standby, lambda: False)
    assert postgres_sql(standby, "SELECT pg_is_in_recovery()") == "t"
    return primary, standby


def start_mysql(common, network, image):
    primary = docker("run", *common, "--name", network + "-primary", "--network-alias", "primary",
                     image, "--server-id=1", "--gtid-mode=ON", "--enforce-gtid-consistency=ON", timeout=60)
    standby = docker("run", *common, "--name", network + "-standby", image, "--server-id=2",
                     "--gtid-mode=ON", "--enforce-gtid-consistency=ON", timeout=60)
    for container in (primary, standby):
        mysql_acceptance.ready(container, lambda: False)
    # 两边由镜像初始化同名空库，复制从这条基线之后开始。
    initial = mysql_sql(primary, "SELECT @@GLOBAL.gtid_executed")
    if initial:
        mysql_sql(standby, f"SET GLOBAL gtid_purged = '+{initial}'")
    replication_password = secrets.token_hex(16)
    mysql_sql(primary, f"CREATE USER 'replica'@'%' IDENTIFIED BY '{replication_password}'; "
                       "GRANT REPLICATION SLAVE ON *.* TO 'replica'@'%'")
    mysql_sql(standby, f"CHANGE REPLICATION SOURCE TO SOURCE_HOST='primary', SOURCE_USER='replica', "
                       f"SOURCE_PASSWORD='{replication_password}', SOURCE_AUTO_POSITION=1, SOURCE_SSL=1; "
                       "SET GLOBAL super_read_only=ON; START REPLICA")
    assert mysql_sql(standby, "SELECT @@GLOBAL.super_read_only") == "1"
    return primary, standby


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=("postgres", "mysql"), default="postgres")
    backend = parser.parse_args().backend
    mysql = backend == "mysql"
    if mysql:
        tag, data_dir, private_port = "mysql:8.4", mysql_acceptance.DATA_DIR, 3306
        image_env = ("MYSQL_ROOT_PASSWORD", "MYSQL_ROOT_HOST=%", f"MYSQL_DATABASE={DATABASE}")
        scheme, user, sql, start = "mysql", "root", mysql_sql, start_mysql
    else:
        tag, data_dir, private_port = "postgres:18", postgres_acceptance.DATA_DIR, 5432
        image_env = ("POSTGRES_PASSWORD", "POSTGRES_USER=acceptance", f"POSTGRES_DB={DATABASE}")
        scheme, user, sql, start = "postgresql", "acceptance", postgres_sql, start_postgres
    run_id = secrets.token_hex(12)
    password = secrets.token_hex(24)
    network = "openrust-promotion-" + run_id
    label = f"{LABEL}={run_id}"
    image, = json.loads(docker("image", "inspect", tag))
    if set(image["Config"].get("Volumes") or {}) != {data_dir}:
        raise RuntimeError(f"{tag} 镜像声明的数据目录与验收夹具不符")
    binary = Path(os.environ["CARGO_TARGET_DIR"]).resolve() / "debug/main"
    if os.name == "nt":
        binary = binary.with_suffix(".exe")
    if not binary.is_file():
        raise RuntimeError("请先使用同一构建守卫编译默认应用的 main 二进制")
    print(f"{tag} 主备验收批次 {label}", flush=True)
    with ExitStack() as stack:
        docker("network", "create", "--label", label, network)
        stack.callback(docker, "network", "rm", network)
        stack.callback(cleanup, run_id)
        common = ["--detach", "--rm", "--label", label, "--tmpfs", f"{data_dir}:rw,size=1g",
                  "--publish", f"127.0.0.1::{private_port}", "--network", network,
                  "--env", f"{image_env[0]}={password}", "--env", image_env[1], "--env", image_env[2]]
        primary, standby = start(common, network, image["Id"])
        mapped_port = partial(port, private_port=private_port)
        gate = stack.enter_context(BackendGate(mapped_port(primary)))
        serve_in_thread(stack, gate)
        stack.callback(gate.disconnect)
        app = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        for directory in ("database", "storage/logs", "bootstrap/cache"):
            (app / directory).mkdir(parents=True, exist_ok=True)
        env = dict(os.environ, APP_BASE_PATH=str(app), APP_ENV="testing", APP_KEY="k" * 32,
                   APP_LOCALE="en", APP_FALLBACK_LOCALE="en", DB_CONNECTION=backend,
                   SESSION_DRIVER="database", SESSION_COOKIE="promotion_session",
                   CACHE_STORE="array", QUEUE_CONNECTION="sync",
                   APP_DISABLED_RUNNERS="queue,schedule,grpc,reverb", APP_HOME_URL="/up",
                   DATABASE_URL=f"{scheme}://{user}:{password}@127.0.0.1:{gate.server_address[1]}/{DATABASE}")

        def artisan(*arguments):
            output = subprocess.run([binary, "artisan", *arguments], cwd=app, env=env,
                                    capture_output=True, text=True, timeout=40)
            print(output.stdout.replace(password, "[fixture]"), end="", flush=True)
            if output.returncode:
                raise RuntimeError(output.stderr.replace(password, "[fixture]"))

        artisan("migrate", "--force", "--no-interaction")
        initial_migrations = int(sql(primary, "SELECT count(*) FROM migrations"))
        assert initial_migrations > 0
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            http_port = listener.getsockname()[1]
        http_log = stack.enter_context((app / "http.log").open("wb"))
        process = subprocess.Popen(
            [binary], cwd=app, stdout=http_log, stderr=subprocess.STDOUT,
            env=dict(env, APP_HOST="127.0.0.1", APP_PORT=str(http_port)),
        )
        stack.callback(stop_http, process)

        def http_ready():
            if process.poll() is not None:
                raise RuntimeError(f"HTTP 进程启动失败，退出码 {process.returncode}")
            try:
                return get(http_port, "/up")[0] == 200
            except ConnectionRefusedError:
                return False

        wait_for(http_ready, "等待 HTTP 应用启动超时")
        status, headers = get(http_port, "/", {"User-Agent": "before-promotion"})
        assert status == 302, status
        cookies = SimpleCookie()
        for header in headers.get_all("Set-Cookie", []):
            cookies.load(header)
        cookie = "promotion_session=" + cookies["promotion_session"].coded_value
        sql(primary, "CREATE TABLE promotion_probe (id integer PRIMARY KEY); INSERT INTO promotion_probe VALUES (7)")
        session_id = sql(primary, "SELECT id FROM sessions WHERE user_agent = 'before-promotion'")
        assert session_id
        if mysql:
            gtid = sql(primary, "SELECT @@GLOBAL.gtid_executed")
            assert sql(standby, f"SELECT WAIT_FOR_EXECUTED_GTID_SET('{gtid}', 20)") == "0"
        else:
            lsn = sql(primary, "SELECT pg_current_wal_lsn()")
            wait_for(lambda: sql(standby, f"SELECT pg_last_wal_replay_lsn() >= '{lsn}'::pg_lsn") == "t",
                     "等待备库重放 WAL 超时")
        assert sql(standby, "SELECT id FROM promotion_probe") == "7"
        assert sql(standby, "SELECT id FROM sessions WHERE user_agent = 'before-promotion'") == session_id
        print("备库已重放应用写入和迁移", flush=True)
        with gate.interrupted():
            docker("stop", primary, timeout=35)
            if mysql:
                sql(standby, "STOP REPLICA; RESET REPLICA ALL; SET GLOBAL read_only=OFF")
                assert sql(standby, "SELECT @@GLOBAL.read_only, @@GLOBAL.super_read_only") == "0\t0"
            else:
                assert sql(standby, "SELECT pg_promote(true, 15)") == "t"
                assert sql(standby, "SELECT pg_is_in_recovery()") == "f"
            with gate.mutex:
                gate.upstream = ("127.0.0.1", mapped_port(standby))
        assert process.poll() is None
        status, _ = get(http_port, "/", {"Cookie": cookie, "User-Agent": "after-promotion"})
        assert status == 302, status
        assert sql(standby, "SELECT id FROM sessions WHERE user_agent = 'after-promotion'") == session_id
        print("同一 HTTP 进程已在新主库更新原 Cookie 对应的会话", flush=True)
        artisan("migrate:status")
        artisan("migrate:rollback", "--step=1", "--force", "--no-interaction")
        assert int(sql(standby, "SELECT count(*) FROM migrations")) == initial_migrations - 1
        artisan("migrate", "--force", "--no-interaction")
        assert int(sql(standby, "SELECT count(*) FROM migrations")) == initial_migrations
        assert sql(standby, "SELECT id FROM promotion_probe") == "7"
        print("Artisan 已在同一写端地址完成迁移状态读取、回滚及重跑", flush=True)


if __name__ == "__main__":
    main()
