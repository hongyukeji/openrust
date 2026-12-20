"""腾讯点播仍依赖的 TC3 供应商验签夹具。文本入口见 Rust moderation_protocol。"""

from datetime import datetime, timezone
import hashlib
import hmac
import http.client
import http.server
import json
from pathlib import Path
import re
import runpy


ROOT = Path(__file__).resolve().parents[2]
HTTP = runpy.run_path(str(ROOT / "tests/webhooks/acceptance.py"))
PRIVATE_MARKER = "fixture-keyword-must-stay-private"
CREDENTIALS = {
    "fixture-tencent-id": ("fixture-tencent-secret", "fixture-tencent-token"),
    "rotated-tencent-id": ("rotated-tencent-secret", "rotated-tencent-token"),
}


class Supplier(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.server.unexpected.append(self.path)
        self.send_error(405)

    def verify(self, action, service, version="2020-12-29"):
        assert self.path == "/"
        body = self.rfile.read(int(self.headers["Content-Length"]))
        media = "application/json; charset=utf-8"
        assert self.headers["Content-Type"] == media
        assert self.headers["X-TC-Action"] == action
        assert self.headers["X-TC-Version"] == version
        assert self.headers["X-TC-Region"] == "ap-guangzhou"
        timestamp = int(self.headers["X-TC-Timestamp"])
        day = datetime.fromtimestamp(timestamp, timezone.utc).strftime("%Y-%m-%d")
        auth = re.fullmatch(
            r"TC3-HMAC-SHA256 Credential=([^/]+)/([^,]+), SignedHeaders=content-type;host, Signature=([a-f0-9]{64})",
            self.headers["Authorization"],
        )
        assert auth
        access_id, scope, signature = auth.groups()
        secret, token = CREDENTIALS[access_id]
        assert self.headers["X-TC-Token"] == token
        assert scope == f"{day}/{service}/tc3_request"
        canonical = (f"POST\n/\n\ncontent-type:{media}\nhost:{self.headers['Host']}\n\ncontent-type;host\n"
                     + hashlib.sha256(body).hexdigest())
        to_sign = f"TC3-HMAC-SHA256\n{timestamp}\n{scope}\n" + hashlib.sha256(canonical.encode()).hexdigest()
        key_date = hmac.digest(("TC3" + secret).encode(), day.encode(), "sha256")
        key_service = hmac.digest(key_date, service.encode(), "sha256")
        key_signing = hmac.digest(key_service, b"tc3_request", "sha256")
        assert hmac.compare_digest(signature, hmac.new(key_signing, to_sign.encode(), hashlib.sha256).hexdigest())

        return json.loads(body), access_id
