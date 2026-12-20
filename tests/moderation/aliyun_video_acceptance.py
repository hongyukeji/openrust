"""回调关联测试使用的点播供应商夹具。独立点播回归见 Rust moderation_protocol。"""

import json
import os
from pathlib import Path
import runpy
import subprocess
import time
from urllib.parse import parse_qs, urlsplit

ROOT = Path(__file__).resolve().parents[2]
ALIYUN = runpy.run_path(str(ROOT / "tests/moderation/aliyun_acceptance.py"))
OBJECTS = runpy.run_path(str(ROOT / "tests/moderation/aliyun_image_acceptance.py"))
ORIGIN, KEY = OBJECTS["ORIGIN"], "versions/clip.mp4"
PRIVATE = "private-ocr-or-transcript-marker"
TASK = "clip-fixture"


class Supplier(ALIYUN["Supplier"]):
    def do_POST(self):
        action = self.headers["x-acs-action"]
        assert action in {"VideoModeration", "VideoModerationResult"}
        parameters, access = self.verification(action, "videoDetection")
        assert access == next(iter(ALIYUN["CREDENTIALS"]))
        if action == "VideoModeration":
            if expected := getattr(self.server, "expected_callback", None):
                assert (parameters.pop("callback"), parameters.pop("seed")) == expected
                assert parameters.pop("cryptType") == "SHA256"
            assert set(parameters) == {"url"}
            source = urlsplit(parameters["url"])
            assert f"{source.scheme}://{source.netloc}" == ORIGIN and source.path.endswith("/" + KEY)
            fields = parse_qs(source.query, strict_parsing=True)
            version, = fields["versionId"]
            assert "X-Amz-Signature" in fields and 0 < int(fields["X-Amz-Expires"][0]) <= 300
            status, payload = OBJECTS["download_media"](self.server, source)
            assert status == 200
            with self.server.lock:
                mode = self.server.submit_mode
                self.server.submissions.append((version, payload))
            if gate := getattr(self.server, "gate", None):
                reached, release = gate
                reached.set()
                assert release.wait(12), "回调夹具未释放受理凭据"
            if mode == "lost-response":
                time.sleep(.8)
            code = {"accepted": 200, "nearline": 288, "quota": 480, "lost-response": 200,
                    "unknown": 200}.get(mode)
            result = {"TaskId": TASK} if mode != "unknown" else {}
        else:
            assert set(parameters) == {"taskId"}
            task = parameters["taskId"]
            with self.server.lock:
                self.server.queries.append(task)
            code = {"pending": "288", "running": 280, "expired": 409, "failed": 407,
                    "quota": 403, "unauthorized": 408, "server-failure": 500}.get(task, 200)
            result = {"TaskId": task}
            if code in {200, 280}:
                result["RiskLevel"] = "none"
                result["FrameResult"] = {"FrameNum": 2, "FrameSummarys": [], "Frames": [], "RiskLevel": "none"}
                if task == TASK:
                    result["FrameResult"] = {
                        "FrameNum": 2, "RiskLevel": "medium",
                        "FrameSummarys": [{"Label": "violent_explosion"}, {"Label": "logo_brand_lib"}],
                        "Frames": [{"Offset": 1.125, "RiskLevel": "medium", "TempUrl": PRIVATE,
                                    "Results": [{"Service": "baselineCheck", "TextInImage": {"OcrDatas": [PRIVATE]},
                                                 "Result": [{"Label": "violent_explosion", "Confidence": 88.25}]}]}],
                    }
                    result["AudioResult"] = {"RiskLevel": "medium", "SliceDetails": [
                        {"StartTime": .125, "EndTime": .75, "Labels": "sexual_content", "RiskLevel": "high",
                         "Text": PRIVATE, "Url": PRIVATE, "Extend": PRIVATE},
                    ]}
                elif task == "wrong-task":
                    result["TaskId"] = "foreign-task"
                elif task == "missing-risk":
                    del result["RiskLevel"]
                elif task == "reversed-time":
                    result["AudioResult"] = {"SliceDetails": [
                        {"StartTime": 2, "EndTime": 1, "Labels": "sexual_content"}]}
                elif task == "manual-review":
                    result["ManualTaskId"] = "manual-work-remains"
            if task in {"pending", "expired", "failed"}:
                result = None
        body = json.dumps({"Code": code, "Data": result, "RequestId": "aliyun-video-reference",
                           "Message": PRIVATE}).encode()
        try:
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            assert action == "VideoModeration" and mode == "lost-response"


def generate(directory, name, color, audio):
    path = directory / name
    arguments = ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error",
                 "-f", "lavfi", "-i", f"color={color}:s=64x64:r=8:d=2"]
    if audio:
        arguments += ["-f", "lavfi", "-i", "sine=frequency=220:duration=2", "-c:a", "aac", "-shortest"]
    subprocess.run(arguments + ["-c:v", "mpeg4", str(path)], check=True, timeout=10)
    result = subprocess.check_output(["ffprobe", "-v", "error", "-show_entries", "stream=codec_type",
                                      "-of", "json", str(path)], timeout=10)
    streams = {stream["codec_type"] for stream in json.loads(result)["streams"]}
    assert streams == ({"video", "audio"} if audio else {"video"})
    return path.read_bytes()


def video_samples(root, original_color, revised_color):
    if directory := os.environ.get("TEST_MODERATION_VIDEO_DIR"):
        first = (Path(directory) / "video-with-audio.mp4").read_bytes()
        revised = (Path(directory) / "video-visual-only.mp4").read_bytes()
        assert first and revised and first != revised
        return first, revised
    return (generate(root, "video-with-audio.mp4", original_color, True),
            generate(root, "video-visual-only.mp4", revised_color, False))
