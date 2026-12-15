"""通过 build_guard.py 验证 MySQL 双向 TLS 与 Artisan 快照。"""
import argparse
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import tempfile
import time


def docker(*args, data=None):
    return subprocess.run(
        ["docker", *args], input=data, check=True, stdout=subprocess.PIPE, timeout=60
    ).stdout.decode().strip()


def verify(stage, container, password, client_bin):
    def execute(*args, data=None):
        return docker("exec", "-i", "-u", "mysql", "-w", "/var/lib/mysql", container,
                      *args, data=data)

    admin = ["docker", "exec", "-i", "-e", "MYSQL_PWD", container, "mysql", "-uroot"]
    auth = dict(os.environ, MYSQL_PWD=password)
    for _ in range(90):
        if subprocess.run([*admin, "-h127.0.0.1", "-e", "SELECT 1"], env=auth,
                          capture_output=True, timeout=10).returncode == 0:
            break
        time.sleep(0.5)
    else:
        raise TimeoutError("MySQL 启动超时")

    # 保留容器自动生成的 CA 和客户端身份，只为回环地址重新签发服务端证书。
    execute("tee", "extensions", data=b"subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n")
    execute("openssl", "req", "-new", "-key", "server-key.pem", "-subj", "/CN=server",
            "-out", "server.csr")
    execute("openssl", "x509", "-req", "-in", "server.csr", "-CA", "ca.pem", "-CAkey",
            "ca-key.pem", "-CAcreateserial", "-days", "1", "-extfile", "extensions",
            "-out", "server-cert.pem")
    subprocess.run(admin, env=auth, check=True, timeout=30,
                   input=b"ALTER INSTANCE RELOAD TLS; ALTER USER 'root'@'%' REQUIRE X509;")
    for name in ["ca.pem", "client-cert.pem", "client-key.pem"]:
        (stage / name).write_bytes((execute("cat", name) + "\n").encode("ascii"))
        (stage / name).chmod(0o600)
    port = docker("port", container, "3306/tcp").rsplit(":", 1)[1]
    env = dict(os.environ, REQUIRE_MYSQL_TYPED_TLS="1",
               TEST_MYSQL_TYPED_TLS_URL=f"mysql://root:{password}@127.0.0.1:{port}/fixture",
               TEST_MYSQL_TYPED_CA=str(stage / "ca.pem"),
               TEST_MYSQL_TYPED_CERT=str(stage / "client-cert.pem"),
               TEST_MYSQL_TYPED_KEY=str(stage / "client-key.pem"),
               PATH=str(client_bin) + os.pathsep + os.environ["PATH"])
    subprocess.run(["cargo", "+1.99.0", "test", "--locked", "--config", "profile.dev.debug=0",
                    "-p", "openrust-framework", "--test", "database_sql",
                    "mysql_typed_options_reach_queries_and_artisan_over_mutual_tls"], check=True, env=env)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--client-bin", required=True, type=Path)
    client_bin = parser.parse_args().client_bin.resolve(strict=True)
    for program in ("mysql", "mysqldump"):
        if not shutil.which(program, path=str(client_bin)):
            parser.error(f"指定的客户端目录缺少 {program}")
    tmp = Path(__file__).resolve().parents[1] / "target/tmp"
    if not Path(os.environ["CARGO_TARGET_DIR"]).resolve().is_relative_to(tmp):
        raise RuntimeError("请通过项目构建守卫运行")
    with tempfile.TemporaryDirectory(dir=tmp, prefix="mysql-tls-") as stage:
        password = secrets.token_hex(16)
        container = docker("run", "--rm", "-d", "--tmpfs", "/var/lib/mysql",
                           "-p", "127.0.0.1::3306", "-e", "MYSQL_ROOT_HOST=%",
                           "-e", "MYSQL_DATABASE=fixture", "-e", f"MYSQL_ROOT_PASSWORD={password}",
                           "mysql:8.4")
        try:
            verify(Path(stage), container, password, client_bin)
        finally:
            docker("stop", container)
