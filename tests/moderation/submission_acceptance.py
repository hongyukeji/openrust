"""取消和回调关联验收仍使用的点播响应闸门。送审和查单测试已迁入 Rust。"""

from pathlib import Path
import runpy


ROOT = Path(__file__).resolve().parents[2]
VIDEO = runpy.run_path(str(ROOT / "tests/moderation/sightengine_video_acceptance.py"))
DATABASE = runpy.run_path(str(ROOT / "tests/notifications/sms_worker.py"))
HTTP = VIDEO["HTTP"]
COMMAND = "drivers:moderation-review"


class PausedSupplier(VIDEO["Supplier"]):
    def respond(self, status, payload):
        gate = self.server.gate if self.command == "POST" else self.server.query_gate
        if gate:
            reached, release = gate
            reached.set()
            assert release.wait(timeout=20)
        if self.command == "GET" and status == 200:
            if self.server.query_mode == "wait":
                payload["output"]["data"]["status"] = "ongoing"
            elif self.server.query_mode in ("quota", "unavailable"):
                status = 429 if self.server.query_mode == "quota" else 503
                payload = {"status": "failure", "error": {"message": VIDEO["PRIVATE"]}}
        try:
            super().respond(status, payload)
        except (BrokenPipeError, ConnectionResetError):
            if not gate:
                raise


    def end_headers(self):
        if self.command == "GET":
            for value in getattr(self.server, "retry_after_headers", ()):
                self.send_header("Retry-After", value)
        super().end_headers()
