"""在一次性容器中终止主进程，由真实 Sentinel 自动提升副本。"""
import os
from pathlib import Path
import socket
import subprocess
import sys
import time
import uuid


def docker(*args, stdin=None):
    return subprocess.run(["docker", *args], input=stdin, text=True, capture_output=True,
                          check=True, timeout=30).stdout.strip()


def wait(predicate):
    deadline = time.monotonic() + 45
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(.2)
    raise TimeoutError("Redis 拓扑未在期限内就绪")


def main(binary):
    name = f"openrust-sentinel-{uuid.uuid4().hex}"
    with socket.socket() as a, socket.socket() as b, socket.socket() as c:
        for sock in (a, b, c):
            sock.bind(("127.0.0.1", 0))
        primary, replica, sentinel = [str(sock.getsockname()[1]) for sock in (a, b, c)]
    ports = [arg for p in (primary, replica, sentinel) for arg in ("-p", f"127.0.0.1:{p}:{p}")]
    image = docker("image", "inspect", "redis:8", "--format", "{{.Id}}")
    docker("run", "--rm", "-d", "--name", name, *ports, image, "sleep", "300")

    def cli(port, *args):
        return docker("exec", name, "redis-cli", "--raw", "-p", port, *args)

    try:
        for port, options in [(primary, []), (replica, ["--replicaof", "127.0.0.1", primary])]:
            docker("exec", "-d", name, "redis-server", "--port", port, "--protected-mode", "no",
                   "--dbfilename", f"{port}.rdb", "--repl-diskless-sync-delay", "0", *options)
        wait(lambda: "master_link_status:up" in cli(replica, "info", "replication"))
        config = (f"port {sentinel}\nprotected-mode no\nsentinel monitor orders 127.0.0.1 {primary} 1\n"
                  "sentinel down-after-milliseconds orders 1000\nsentinel failover-timeout orders 10000\n")
        docker("exec", "-i", name, "tee", "/data/sentinel.conf", stdin=config)
        docker("exec", "-d", name, "redis-server", "/data/sentinel.conf", "--sentinel")
        wait(lambda: replica in cli(sentinel, "sentinel", "replicas", "orders").splitlines())
        env = os.environ | {"TEST_SENTINEL_URL": f"redis://127.0.0.1:{sentinel}"}
        with subprocess.Popen([str(binary), "--ignored", "--exact", "sentinel_takeover", "--nocapture"],
                              text=True, env=env, stdin=subprocess.PIPE) as child:
            try:
                wait(lambda: cli(replica, "-n", "4", "get", "checkpoint") == "before")
                cli(primary, "shutdown", "nosave")
                wait(lambda: cli(sentinel, "sentinel", "get-master-addr-by-name", "orders").splitlines()[-1] == replica)
                child.communicate("promoted\n", timeout=25)
                assert child.returncode == 0
                assert cli(replica, "-n", "4", "get", "after") == "new-primary"
                assert cli(replica, "get", "after") == ""
            finally:
                if child.poll() is None:
                    child.kill()
    finally:
        docker("rm", "-f", name)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve(strict=True))
