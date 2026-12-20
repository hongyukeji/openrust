"""通过隔离的 SeaweedFS 服务运行 S3 磁盘、预签名和权限测试。"""

import os
from pathlib import Path
import runpy
import subprocess
import sys


def main(binary):
    helpers = runpy.run_path(str(Path(__file__).parents[1] / "webhooks/topology_acceptance.py"))
    with helpers["object_storage"](True) as (storage, _):
        env = os.environ.copy()
        for prefix in ("TEST_S3", "TEST_S3_ACL", "TEST_S3_NO_ACL"):
            env[f"{prefix}_ENDPOINT"] = storage["AWS_ENDPOINT"]
            env[f"{prefix}_ACCESS_KEY"] = storage["AWS_ACCESS_KEY_ID"]
            env[f"{prefix}_SECRET_KEY"] = storage["AWS_SECRET_ACCESS_KEY"]
        result = subprocess.run([binary], env=env, timeout=240, stdout=subprocess.PIPE, text=True)
        print(result.stdout, flush=True)
        result.check_returncode()
        assert "test result: ok. 8 passed;" in result.stdout


if __name__ == "__main__":
    main(sys.argv[1])
