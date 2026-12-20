"""Hive 提示验收共用的供应商协议。独立视频场景已迁入 Rust。"""

import http.client
import http.server
import json
from pathlib import Path
import runpy
import time
from urllib.parse import parse_qs, urlsplit


ROOT = Path(__file__).resolve().parents[2]
VIDEO = runpy.run_path(str(ROOT / "tests/moderation/sightengine_video_acceptance.py"))
MEDIA = VIDEO["VIDEO"]["OBJECTS"]
DATABASE = runpy.run_path(str(ROOT / "tests/notifications/sms_worker.py"))
HTTP = VIDEO["HTTP"]
PROJECT = 48175
TASK = "dd52c0d0-9ec7-11ea-98a3-4b92424b8366"
TOKEN = "fixture-hive-video-project-token"
OCR_TOKEN = "fixture-hive-video-ocr-project-token"
SPEECH_TOKEN = "fixture-hive-video-speech-project-token"
PRIVATE = "hidden-hive-frame-reference"
CALLBACK = "https://moderation-callback.fixture.invalid/api/hive"
COMMAND = "drivers:moderation-hive-video"


class Supplier(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        assert self.path == "/api/v2/task/async"
        assert self.headers["Authorization"] == f"Token {self.server.token}"
        assert self.headers["Content-Type"] == "application/x-www-form-urlencoded"
        fields = parse_qs(self.rfile.read(int(self.headers["Content-Length"])).decode(), strict_parsing=True)
        callback = getattr(self.server, "expected_callback", CALLBACK)
        assert fields.pop("callback_url") == [callback] and set(fields) == {"url"}
        source = urlsplit(fields["url"][0])
        assert f"{source.scheme}://{source.netloc}" == VIDEO["ORIGIN"]
        assert source.path.endswith("/" + VIDEO["KEY"])
        signature = parse_qs(source.query, strict_parsing=True)
        assert "X-Amz-Signature" in signature and 0 < int(signature["X-Amz-Expires"][0]) <= 300
        version, = signature["versionId"]
        status, content = MEDIA["download_media"](self.server, source)
        assert status == 200
        with self.server.lock:
            self.server.calls.append((version, content))
            mode = self.server.mode
        response = {"id": TASK, "project_id": self.server.project, "callback": callback}
        status = 200
        if mode == "wrong-project":
            response["project_id"] += 1
        elif mode == "wrong-callback":
            response["callback"] += "/other"
        elif mode == "missing-id":
            response.pop("id")
        elif mode == "nil-id":
            response["id"] = "00000000-0000-0000-0000-000000000000"
        elif mode == "rate":
            response = {"code": 429, "error": TOKEN}
        elif mode == "auth":
            status = 403
        elif mode == "server":
            status = 503
        elif mode == "timeout":
            time.sleep(1.3)
        body = b"{" if mode == "malformed" else json.dumps(response).encode()
        self.respond(status, body, allow_disconnect=(mode == "timeout"))

    def respond(self, status, body, *, allow_disconnect=False):
        try:
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            assert allow_disconnect

    def do_GET(self):
        target = urlsplit(self.path)
        assert target.path == "/api/v1/task" and self.headers["Authorization"] == f"Token {self.server.token}"
        parameters = parse_qs(target.query, strict_parsing=True)
        offset, = parameters.pop("frame_offset")
        offset = int(offset)
        assert parameters == {"task_id": [TASK], "frame_limit": ["64"]}
        with self.server.lock:
            self.server.summary_calls.append(offset)
            mode = self.server.query_mode
        if self.server.video_model != "CATEGORIZATION":
            self.respond_modality(mode)
            return
        status = 200
        task = {"id": TASK, "project_id": PROJECT}
        frames = []
        if mode in ("paged", "capped", "pending-later") and (offset == 0 or mode == "capped"):
            frames = [{"time": offset + index, "classes": [{"class": "general_nsfw", "score": .1}]}
                      for index in range(64)]
        elif mode == "too-many":
            frames = [{"time": index, "classes": []} for index in range(65)]
        elif mode != "empty":
            frames = [{"time": 64.5 if offset == 64 else 2.25,
                       "media_link": "https://restricted.fixture.invalid/" + PRIVATE,
                       "classes": [{"class": "gun_in_hand", "score": .97}]}]
        input_id = TASK if mode not in ("cached", "wrong-input") else "b9388470-a078-11ea-a390-db89c3c0393a"
        task["status"] = [{
            "status": {"code": "0"},
            "response": {"input": {"id": input_id, "project_id": PROJECT, "model_type": "CATEGORIZATION"},
                         "output": frames},
        }]
        if mode == "cached":
            task["from_cache"] = True
        elif mode == "pending" or (mode == "pending-later" and offset > 0):
            task["status"] = []
        elif mode == "accepted":
            status, task = 202, {}
        elif mode == "wrong-task":
            task["id"] = "b9388470-a078-11ea-a390-db89c3c0393a"
        elif mode == "wrong-project":
            task["project_id"] += 1
        elif mode == "wrong-model":
            task["status"][0]["response"]["input"]["model_type"] = "OCR_MODERATION"
        elif mode == "bad-time":
            frames[0]["time"] = -1
        elif mode == "bad-score":
            frames[0]["classes"][0]["score"] = 1.5
        elif mode == "rate":
            status = 429
        elif mode == "duplicate-class":
            frames[0]["classes"].append(frames[0]["classes"][0])
        self.respond(status, json.dumps(task).encode())

    def respond_modality(self, mode):
        model = self.server.video_model
        if model == "OCR_MODERATION":
            data = [{"time": 1.44, "frame_results": [{
                "block_text": PRIVATE, "pii_entities": [{"match": PRIVATE}],
                "classes": [{"class": "hate", "score": 2}, {"class": "violence", "score": -1}],
            }]}]
            if mode == "empty":
                data[0]["frame_results"] = []
            elif mode == "bad-time":
                data[0]["time"] = -1
            elif mode == "bad-score":
                data[0]["frame_results"][0]["classes"][0]["score"] = 9
        else:
            data = [{"transcript": PRIVATE, "words": [{"time": 2.25, "alternatives": [{"text": PRIVATE}]}],
                     "classifications": [{"start_char_index": 2, "end_char_index": 18,
                                          "classes": [{"class": "violence", "score": 3},
                                                      {"class": "hate", "score": -1}]}]}]
            if mode == "empty":
                data[0]["classifications"] = []
            elif mode == "bad-score":
                data[0]["classifications"][0]["classes"][0]["score"] = 9
        task = {"id": TASK, "project_id": self.server.project, "status": [{
            "status": {"code": "0"},
            "response": {"input": {"id": TASK, "project_id": self.server.project,
                                   "model_type": "CATEGORIZATION" if mode == "wrong-model" else model},
                         "output": data},
        }]}
        self.respond(200, json.dumps(task).encode())
