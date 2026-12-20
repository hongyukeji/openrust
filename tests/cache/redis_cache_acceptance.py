"""仅供尚未迁移的 Admin 用例分配隔离 Redis。驱动验收见 driver_runtime.rs。"""

from contextlib import contextmanager
import subprocess
import time

IMAGE = "redis@sha256:e490f9a6ba3361161b216cfd6f2fc4126c6e41d63b4c3611fb36dd3f14757030"


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True, timeout=90).strip()


@contextmanager
def redis():
    container = docker("run", "--detach", "--rm", "--publish", "127.0.0.1::6379",
                       "--tmpfs", "/data:rw,size=128m", "--label", "org.openrust.acceptance.scope=cache", IMAGE)
    try:
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            ping = subprocess.run(["docker", "exec", container, "redis-cli", "PING"],
                                  capture_output=True, text=True, timeout=5)
            if ping.stdout.strip() == "PONG":
                break
            time.sleep(.1)
        else:
            raise RuntimeError(docker("logs", container))
        yield "redis://" + docker("port", container, "6379/tcp")
    finally:
        docker("rm", "-f", container)
