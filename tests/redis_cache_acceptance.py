"""在两台隔离 Redis 上验证缓存、标签、并发额度和锁清理。"""

from contextlib import contextmanager
import os
import subprocess
import sys
import time

IMAGE = "redis@sha256:e490f9a6ba3361161b216cfd6f2fc4126c6e41d63b4c3611fb36dd3f14757030"
CASES = (
    "redis_cache_shares_values_and_owner_checked_locks",
    "redis_tags_physically_flush_values_and_prune_stale_indexes",
    "artisan_redis_lock_flush_uses_selected_database_and_preserves_tagged_values",
    "redis_lock_flush_distinguishes_servers_from_aliases",
    "scoped_lock_callbacks_release_redis_ownership",
    "cache_concurrency_shares_redis_slots_between_applications",
)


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


def main(binary):
    with redis() as cache, redis() as locks:
        env = dict(os.environ, TEST_FAILOVER_REDIS_URL=cache, TEST_LOCK_REDIS_URL=locks,
                   REQUIRE_REDIS_LOCK_SERVERS="1", REQUIRE_CACHE_REDIS="1", REQUIRE_CACHE_FAILOVER="1",
                   CACHE_CALLBACK_FIXTURE_REQUIRED="1", CACHE_CONCURRENCY_FIXTURES_REQUIRED="1")
        result = subprocess.run([binary, "--exact", "--test-threads=1", *CASES], env=env,
                                timeout=180, stdout=subprocess.PIPE, text=True)
        print(result.stdout, flush=True)
        result.check_returncode()
        assert f"test result: ok. {len(CASES)} passed;" in result.stdout


if __name__ == "__main__":
    main(sys.argv[1])
