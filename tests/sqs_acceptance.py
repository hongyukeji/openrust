"""用独立 ElasticMQ 队列验证 HTTP 派发、Worker 重试与批次过期。"""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.request import urlopen

IMAGE = "softwaremill/elasticmq-native@sha256:ed1504d2c43eb5dda2613c5a9c06b4632ea637470f0000fe32493bb271511bb4"
QUEUES = ("default", "retried", "expired", "redelivery", "retry-window-batch")


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True, timeout=90).strip()


def main(binary):
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "elasticmq.conf"
        config.write_text('include classpath("application.conf")\n' + ''.join(
            f'queues.{name} {{}}\n' for name in QUEUES
        ), encoding="utf-8")
        container = docker("run", "--rm", "--detach", "--publish", "127.0.0.1::9324",
                           "--label", "org.openrust.acceptance.scope=sqs",
                           "--volume", f"{config}:/opt/elasticmq.conf:ro", IMAGE)
        try:
            endpoint = "http://" + docker("port", container, "9324/tcp")
            deadline = time.monotonic() + 30
            while True:
                try:
                    with urlopen(endpoint + "/?Action=ListQueues", timeout=3) as response:
                        body = response.read().decode()
                    if all(f"/{name}<" in body for name in QUEUES):
                        break
                except OSError:
                    pass
                if time.monotonic() >= deadline:
                    raise RuntimeError(docker("logs", container))
                time.sleep(.2)
            env = dict(os.environ, TEST_RETRY_SQS_ENDPOINT=endpoint, REQUIRE_QUEUE_RETRY_SQS="1")
            result = subprocess.run([binary, "--exact", "sqs_relative_retry_window_over_http"],
                                    env=env, timeout=90, stdout=subprocess.PIPE, text=True)
            print(result.stdout, flush=True)
            result.check_returncode()
            assert "test result: ok. 1 passed;" in result.stdout
        finally:
            docker("rm", "-f", container)


if __name__ == "__main__":
    main(sys.argv[1])
