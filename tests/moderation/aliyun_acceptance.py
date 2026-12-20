"""阿里云点播仍依赖的 ACS3 供应商验签夹具。文本入口见 Rust moderation_protocol。"""

import hashlib
import hmac
import http.client
import http.server
import json
from pathlib import Path
import re
import runpy
from urllib.parse import parse_qs


ROOT = Path(__file__).resolve().parents[2]
HTTP = runpy.run_path(str(ROOT / "tests/webhooks/acceptance.py"))
CREDENTIALS = {
    "initial-access-identity": ("initial-isolated-key", "initial-isolated-token"),
    "rotated-access-identity": ("rotated-isolated-key", "rotated-isolated-token"),
}


class Supplier(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.server.unexpected.append(self.path)
        self.send_error(405)

    def verification(self, action, service):
        assert self.path == "/"
        body = self.rfile.read(int(self.headers["Content-Length"]))
        assert self.headers["Content-Type"] == "application/x-www-form-urlencoded"
        digest = hashlib.sha256(body).hexdigest()
        assert self.headers["x-acs-content-sha256"] == digest
        assert self.headers["x-acs-action"] == action
        assert self.headers["x-acs-version"] == "2022-03-02"
        assert re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ", self.headers["x-acs-date"])
        nonce = self.headers["x-acs-signature-nonce"]
        auth = re.fullmatch(
            r"ACS3-HMAC-SHA256 Credential=([^,]+),SignedHeaders=([^,]+),Signature=([a-f0-9]{64})",
            self.headers["Authorization"],
        )
        assert auth
        access_id, signed, signature = auth.groups()
        secret, token = CREDENTIALS[access_id]
        assert self.headers["x-acs-security-token"] == token
        names = signed.split(";")
        assert names == ["content-type", "host", "x-acs-action", "x-acs-content-sha256", "x-acs-date",
                         "x-acs-security-token", "x-acs-signature-nonce", "x-acs-version"]
        canonical = "POST\n/\n\n" + "".join(f"{name}:{self.headers[name]}\n" for name in names)
        canonical += f"\n{signed}\n{digest}"
        to_sign = "ACS3-HMAC-SHA256\n" + hashlib.sha256(canonical.encode()).hexdigest()
        assert hmac.compare_digest(signature, hmac.new(secret.encode(), to_sign.encode(), hashlib.sha256).hexdigest())

        form = parse_qs(body.decode(), strict_parsing=True)
        assert set(form) == {"Service", "ServiceParameters"} and form["Service"] == [service]
        parameters = json.loads(form["ServiceParameters"][0])
        with self.server.lock:
            assert nonce not in self.server.nonces
            self.server.nonces.add(nonce)
        return parameters, access_id
