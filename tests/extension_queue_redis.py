"""通过独立 Redis 容器核对停用前的队列检查，保留全部任务键。"""
import os
from pathlib import Path
import secrets
import sqlite3
import subprocess
import tempfile
import time


def main():
    target = Path(os.environ["CARGO_TARGET_DIR"])
    binary = target / "debug" / ("main.exe" if os.name == "nt" else "main")
    container = "extension-queue-" + secrets.token_hex(6)

    def docker(*args):
        result = subprocess.run(["docker", *args], timeout=30, capture_output=True, text=True)
        assert result.returncode == 0, result.stderr
        return result.stdout.strip()

    def redis(*args):
        return docker("exec", container, "redis-cli", *args)

    docker("run", "--detach", "--rm", "--name", container,
           "--label", "org.openrust.acceptance.scope=extension-queue",
           "--tmpfs", "/data:rw,size=128m", "--publish", "127.0.0.1::6379", "redis:8")
    try:
        deadline = time.monotonic() + 15
        while True:
            ping = subprocess.run(["docker", "exec", container, "redis-cli", "PING"],
                                  capture_output=True, text=True, timeout=5)
            if ping.stdout.strip() == "PONG":
                break
            assert time.monotonic() < deadline
            time.sleep(.1)
        assert "redis_version:8." in redis("INFO", "server")
        port = docker("port", container, "6379/tcp").rsplit(":", 1)[1]
        with tempfile.TemporaryDirectory(prefix="extension-redis-", dir=os.environ["TMPDIR"]) as work:
            root = Path(work)
            manifest = root / "Cargo.toml"
            original = '[package]\nname="probe"\nversion="0.1.0"\n[features]\ndefault=["sms"]\nsms=[]\n'
            manifest.write_text(original)
            (root / ".env").write_text("APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\n")
            db = root / "extension.sqlite"
            with sqlite3.connect(db) as connection:
                connection.execute("CREATE TABLE preserved (data TEXT)")
                connection.execute("INSERT INTO preserved VALUES ('keep')")
            env = os.environ | {
                "APP_BASE_PATH": work, "DB_CONNECTION": "sqlite", "DB_DATABASE": str(db),
                "QUEUE_CONNECTION": "redis", "REDIS_HOST": "127.0.0.1", "REDIS_PORT": port,
                "REDIS_PREFIX": "probe[scope]:", "REDIS_DB": "0", "CACHE_STORE": "array",
                "SESSION_DRIVER": "array", "CARGO": str(root / "missing-cargo"),
            }
            for key in ("DB_URL", "DATABASE_URL", "REDIS_URL"):
                env.pop(key, None)

            def reject(reason):
                result = subprocess.run(
                    [binary, "artisan", "uninstall:sms", "--offline", "--no-interaction"],
                    env=env, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30,
                )
                assert result.returncode == 1 and reason in result.stderr, result
                assert manifest.read_text() == original

            prefix = "probe[scope]:queues:nondefault"
            redis("RPUSH", prefix + ":notify", "1")
            for action, key, values in [
                ("RPUSH", prefix, ["fixture"]),
                ("ZADD", prefix + ":delayed", ["9999999999999", "fixture"]),
                ("ZADD", prefix + ":reserved", ["1", "fixture"]),
            ]:
                redis(action, key, *values)
                reject("仍有待消费、延迟或在途任务")
                assert redis("EXISTS", key) == "1"
                redis("DEL", key)
            # 通知令牌不属于业务任务，放行到隔离编译阶段后注入 Cargo 启动失败。
            reject("无法核对隔离应用的依赖树")
            assert redis("EXISTS", prefix + ":notify") == "1"
        print("PASS Redis 非默认队列的未消费、延迟和在途任务均阻止停用，通知令牌保留")
    finally:
        docker("stop", container)


if __name__ == "__main__":
    main()
