"""在一次性容器中终止主进程，由真实 Sentinel 自动提升副本。"""
import os
from contextlib import ExitStack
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


def main(binary, count):
    name = f"openrust-sentinel-{uuid.uuid4().hex}"
    with ExitStack() as stack:
        sockets = [stack.enter_context(socket.socket()) for _ in range(count + 2)]
        for sock in sockets:
            sock.bind(("127.0.0.1", 0))
        primary, replica, *sentinels = [str(sock.getsockname()[1]) for sock in sockets]
    ports = [arg for p in (primary, replica, *sentinels) for arg in ("-p", f"127.0.0.1:{p}:{p}")]
    image = docker("image", "inspect", "redis:8", "--format", "{{.Id}}")
    docker("run", "--rm", "-d", "--name", name, *ports, image, "sleep", "300")

    def cli(port, *args):
        return docker("exec", name, "redis-cli", "--raw", "-p", port, *args)

    try:
        for port, options in [(primary, []), (replica, ["--replicaof", "127.0.0.1", primary])]:
            docker("exec", "-d", name, "redis-server", "--port", port, "--protected-mode", "no",
                   "--dbfilename", f"{port}.rdb", "--repl-diskless-sync-delay", "0", *options)
        wait(lambda: "master_link_status:up" in cli(replica, "info", "replication"))
        for port in sentinels:
            config = (f"port {port}\nprotected-mode no\nsentinel monitor orders 127.0.0.1 {primary} {count // 2 + 1}\n"
                      "sentinel down-after-milliseconds orders 1000\nsentinel failover-timeout orders 10000\n")
            path = f"/data/sentinel-{port}.conf"
            docker("exec", "-i", name, "tee", path, stdin=config)
            docker("exec", "-d", name, "redis-server", path, "--sentinel")
        for port in sentinels:
            wait(lambda: replica in cli(port, "sentinel", "replicas", "orders").splitlines())
            wait(lambda: all(peer in cli(port, "sentinel", "sentinels", "orders").splitlines()
                             for peer in sentinels if peer != port))
        if count == 3:
            pid = next(line.split(":")[1] for line in cli(sentinels[0], "info", "server").splitlines()
                       if line.startswith("process_id:"))
            docker("exec", name, "sh", "-c", 'kill -STOP "$1"', "sh", str(int(pid)))
        env = os.environ | {"TEST_SENTINEL_URL": ",".join(f"redis://127.0.0.1:{p}" for p in sentinels)}
        with subprocess.Popen([str(binary), "--ignored", "--exact", "sentinel_takeover", "--nocapture"],
                              text=True, env=env, stdin=subprocess.PIPE) as child:
            try:
                wait(lambda: cli(replica, "-n", "4", "get", "checkpoint") == "before")
                cli(primary, "shutdown", "nosave")
                for port in sentinels[-(count // 2 + 1):]:
                    wait(lambda: cli(port, "sentinel", "get-master-addr-by-name", "orders").splitlines()[-1:] == [replica])
                child.stdin.write("promoted\n")
                child.stdin.flush()
                if count == 3:
                    wait(lambda: cli(replica, "-n", "4", "get", "ready-for-minority") == "yes")
                    cli(sentinels[1], "shutdown", "nosave")
                    child.stdin.write("minority\n")
                    child.stdin.flush()
                child.wait(timeout=25)
                assert child.returncode == 0
                assert cli(replica, "-n", "4", "exists", "minority") == "0"
                assert cli(replica, "-n", "4", "get", "after") == "new-primary"
                assert cli(replica, "get", "after") == ""
            finally:
                if child.poll() is None:
                    child.kill()
    finally:
        docker("rm", "-f", name)


if __name__ == "__main__":
    for count in (1, 3):
        main(Path(sys.argv[1]).resolve(strict=True), count)
