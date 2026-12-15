"""通过 build_guard.py 运行一次性 PostgreSQL 双向 TLS 验收。"""
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time


def docker(*args, data=None):
    return subprocess.run(
        ["docker", *args], input=data, check=True, stdout=subprocess.PIPE, timeout=60
    ).stdout.decode().strip()


def verify(stage, container, password):
    pgdata = docker("exec", container, "printenv", "PGDATA")

    def execute(*args, data=None):
        return docker("exec", "-i", "-u", "postgres", "-w", pgdata, container, *args, data=data)

    for _ in range(60):
        try:
            execute("pg_isready", "-h", "127.0.0.1", "-U", "fixture")
            break
        except subprocess.CalledProcessError:
            time.sleep(0.5)
    else:
        raise TimeoutError("PostgreSQL 启动超时")

    # CA 私钥仅保留在容器的临时数据卷。
    execute("openssl", "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
            "-nodes", "-days", "1", "-subj", "/CN=test-ca", "-keyout", "ca.key", "-out", "ca.crt")
    for name, cn, extensions in [
        ("server", "server", b"subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n"),
        ("client", "typed-client", b"extendedKeyUsage=clientAuth\n"),
    ]:
        execute("tee", "extensions", data=extensions)
        execute("openssl", "req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
                "-nodes", "-subj", f"/CN={cn}", "-keyout", f"{name}.key", "-out", f"{name}.csr")
        execute("openssl", "x509", "-req", "-in", f"{name}.csr", "-CA", "ca.crt", "-CAkey",
                "ca.key", "-CAcreateserial", "-days", "1", "-extfile", "extensions", "-out", f"{name}.crt")
    for name in ["ca.crt", "client.crt", "client.key"]:
        (stage / name).write_bytes((execute("cat", name) + "\n").encode("ascii"))
        (stage / name).chmod(0o600)
    execute("tee", "pg_hba.conf", data=(
        b"local all all trust\nhostnossl all all all reject\n"
        b"hostssl all all all scram-sha-256 clientcert=verify-ca\n"
    ))
    execute("psql", "-U", "fixture", "-v", "ON_ERROR_STOP=1",
            "-c", "ALTER SYSTEM SET ssl_ca_file = 'ca.crt'",
            "-c", "ALTER SYSTEM SET ssl = on", "-c", "SELECT pg_reload_conf()")
    port = docker("port", container, "5432/tcp").rsplit(":", 1)[1]
    env = dict(os.environ, REQUIRE_POSTGRES_TYPED_OPTIONS="1",
               TEST_POSTGRES_TYPED_OPTIONS_URL=f"postgres://fixture:{password}@127.0.0.1:{port}/fixture",
               TEST_POSTGRES_TYPED_CA=str(stage / "ca.crt"),
               TEST_POSTGRES_TYPED_CERT=str(stage / "client.crt"),
               TEST_POSTGRES_TYPED_KEY=str(stage / "client.key"))
    subprocess.run(["cargo", "+1.99.0", "test", "--locked", "--config", "profile.dev.debug=0",
                    "-p", "openrust-framework", "--test", "database_sql",
                    "postgres_typed_options_apply_tls_and_startup_settings"], check=True, env=env)


if __name__ == "__main__":
    root = Path(__file__).resolve().parents[1]
    tmp = root / "target/tmp"
    if not Path(os.environ["CARGO_TARGET_DIR"]).resolve().is_relative_to(tmp):
        raise RuntimeError("请通过项目构建守卫运行")
    with tempfile.TemporaryDirectory(dir=tmp, prefix="pg-tls-") as stage:
        password = secrets.token_hex(16)
        container = docker("run", "--rm", "-d", "--tmpfs", "/var/lib/postgresql",
                           "-p", "127.0.0.1::5432", "-e", "POSTGRES_USER=fixture",
                           "-e", f"POSTGRES_PASSWORD={password}", "postgres:18")
        try:
            verify(Path(stage), container, password)
        finally:
            docker("stop", container)
