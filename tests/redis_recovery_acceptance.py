"""用同一容器内的 Redis 主节点和只读副本验收连接恢复。"""

import os
from pathlib import Path
import subprocess
import time

from redis_cache_acceptance import IMAGE, docker


def main():
    container = docker(
        "run", "--detach", "--rm", "--tmpfs", "/data:rw,size=128m",
        "--publish", "127.0.0.1::6379", "--publish", "127.0.0.1::6380",
        "--entrypoint", "/bin/sh", IMAGE, "-ec", '''
        mkdir /data/replica
        redis-server --port 6379 --save "" --repl-diskless-sync-delay 0 &
        exec redis-server --port 6380 --dir /data/replica --save "" --replicaof 127.0.0.1 6379
        ''',
    )
    try:
        deadline = time.monotonic() + 20
        while time.monotonic() < deadline:
            state = subprocess.run(
                ["docker", "exec", container, "redis-cli", "-p", "6380", "INFO", "replication"],
                capture_output=True, text=True, timeout=5,
            ).stdout.splitlines()
            if "master_link_status:up" in state and "master_sync_in_progress:0" in state:
                break
            time.sleep(.1)
        else:
            raise RuntimeError(docker("logs", container))
        primary = "redis://" + docker("port", container, "6379/tcp")
        replica = "redis://" + docker("port", container, "6380/tcp")
        subprocess.run(
            ["cargo", "test", "--locked", "-p", "openrust-framework", "--features", "redis",
             "--test", "alignment_services", "--", "--include-ignored", "redis_"],
            cwd=Path(__file__).resolve().parents[1], check=True,
            env=dict(os.environ, TEST_REDIS_RECOVERY_URL=primary,
                     TEST_REDIS_REPLICA_URL=replica, ALIGNMENT_REDIS_URL=primary),
        )
    finally:
        docker("rm", "-f", container)


if __name__ == "__main__":
    main()
