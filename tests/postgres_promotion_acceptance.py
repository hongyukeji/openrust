"""在隔离的 PostgreSQL 主备上验收同一地址的 HTTP 会话和 Artisan 迁移。"""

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
from pathlib import Path

from postgres_acceptance import DATA_DIR, DATABASE, LABEL, cleanup, docker, ready
from support.backend_gate import BackendGate, serve_in_thread


def wait_for(predicate, timeout_message):
    for _ in range(60):
        if predicate():
            return
        time.sleep(0.5)
    raise RuntimeError(timeout_message)


def sql(container, statement):
    return docker("exec", container, "psql", "-U", "acceptance", "-d", DATABASE,
                  "-v", "ON_ERROR_STOP=1", "-Atc", statement)


def port(container):
    host, number = docker("port", container, "5432/tcp").split(":")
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


def main():
    run_id = secrets.token_hex(12)
    password = secrets.token_hex(24)
    network = "openrust-promotion-" + run_id
    label = f"{LABEL}={run_id}"
    image, = json.loads(docker("image", "inspect", "postgres:18"))
    if set(image["Config"].get("Volumes") or {}) != {DATA_DIR}:
        raise RuntimeError("PostgreSQL 镜像声明的数据目录与验收夹具不符")
    binary = Path(os.environ["CARGO_TARGET_DIR"]).resolve() / "debug/main"
    if os.name == "nt":
        binary = binary.with_suffix(".exe")
    if not binary.is_file():
        raise RuntimeError("请先使用同一构建守卫编译默认应用的 main 二进制")
    print(f"PostgreSQL 主备验收批次 {label}", flush=True)
    with ExitStack() as stack:
        docker("network", "create", "--label", label, network)
        stack.callback(docker, "network", "rm", network)
        stack.callback(cleanup, run_id)
        common = ["--detach", "--rm", "--label", label, "--tmpfs", f"{DATA_DIR}:rw,size=1g",
                  "--publish", "127.0.0.1::5432", "--env", f"POSTGRES_PASSWORD={password}",
                  "--env", "POSTGRES_USER=acceptance", "--env", f"POSTGRES_DB={DATABASE}"]
        primary = docker("run", *common, "--name", network + "-primary", "--network", network,
                         "--network-alias", "primary", image["Id"], timeout=60)
        ready(primary, lambda: False)
        docker("exec", primary, "sh", "-ec",
               'echo "host replication acceptance all scram-sha-256" >> "$PGDATA/pg_hba.conf"')
        assert sql(primary, "SELECT pg_reload_conf()") == "t"
        gate = stack.enter_context(BackendGate(port(primary)))
        serve_in_thread(stack, gate)
        stack.callback(gate.disconnect)
        app = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        for directory in ("database", "storage/logs", "bootstrap/cache"):
            (app / directory).mkdir(parents=True, exist_ok=True)
        env = dict(os.environ, APP_BASE_PATH=str(app), APP_ENV="testing", APP_KEY="k" * 32,
                   APP_LOCALE="en", APP_FALLBACK_LOCALE="en", DB_CONNECTION="postgres",
                   SESSION_DRIVER="database", SESSION_COOKIE="promotion_session",
                   CACHE_STORE="array", QUEUE_CONNECTION="sync",
                   APP_DISABLED_RUNNERS="queue,schedule,grpc,reverb", APP_HOME_URL="/up",
                   DATABASE_URL=f"postgresql://acceptance:{password}@127.0.0.1:{gate.server_address[1]}/{DATABASE}")

        def artisan(*arguments):
            output = subprocess.run([binary, "artisan", *arguments], cwd=app, env=env,
                                    capture_output=True, text=True, timeout=40)
            print(output.stdout.replace(password, "[fixture]"), end="", flush=True)
            if output.returncode:
                raise RuntimeError(output.stderr.replace(password, "[fixture]"))

        artisan("migrate", "--force", "--no-interaction")
        initial_migrations = int(sql(primary, "SELECT count(*) FROM migrations"))
        assert initial_migrations > 0
        standby = docker("run", *common, "--name", network + "-standby", "--network", network,
                         image["Id"], "bash", "-ec",
                         'install -d -o postgres -g postgres -m 700 "$PGDATA"; '
                         'gosu postgres pg_basebackup -d "host=primary user=acceptance password=$POSTGRES_PASSWORD" '
                         '-D "$PGDATA" -R -X stream -c fast; '
                         'exec gosu postgres postgres -c listen_addresses=\'*\'', timeout=60)
        ready(standby, lambda: False)
        assert sql(standby, "SELECT pg_is_in_recovery()") == "t"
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
        lsn = sql(primary, "SELECT pg_current_wal_lsn()")
        wait_for(lambda: sql(standby, f"SELECT pg_last_wal_replay_lsn() >= '{lsn}'::pg_lsn") == "t",
                 "等待备库重放 WAL 超时")
        assert sql(standby, "SELECT id FROM promotion_probe") == "7"
        assert sql(standby, "SELECT id FROM sessions WHERE user_agent = 'before-promotion'") == session_id
        print("备库已重放基础备份之后产生的 WAL", flush=True)
        with gate.interrupted():
            docker("stop", primary, timeout=35)
            assert sql(standby, "SELECT pg_promote(true, 15)") == "t"
            assert sql(standby, "SELECT pg_is_in_recovery()") == "f"
            with gate.mutex:
                gate.upstream = ("127.0.0.1", port(standby))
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
