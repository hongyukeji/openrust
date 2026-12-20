"""回调关联夹具使用的凭据、签名与独占目录。独立回调验收已转到 Rust。"""

import hashlib
import hmac
import os
from pathlib import Path
import runpy
import time


ROOT = Path(__file__).resolve().parents[2]
DATABASE = runpy.run_path(str(ROOT / "tests/notifications/sms_worker.py"))
HTTP = runpy.run_path(str(ROOT / "tests/webhooks/acceptance.py"))
JOB = "moderation-callback-fixture"
OLD = "casec_fixture_previous_key_V1"
CURRENT = "casec_fixture_active_key_V2"
OTHER = "casec_fixture_other_account"
SECRETS = (OLD, CURRENT, OTHER)


def scratch_directory():
    project_tmp = (ROOT / "target/tmp").resolve()
    scratch = Path(os.environ.get("TMPDIR", project_tmp)).resolve()
    return scratch if scratch.is_relative_to(project_tmp) else project_tmp


def callback_header(body, key, timestamp=None):
    timestamp = str(int(time.time()) if timestamp is None else timestamp)
    digest = hmac.new(key.encode(), timestamp.encode() + b"." + body, hashlib.sha256).hexdigest()
    return f"t={timestamp},v1={digest}"
