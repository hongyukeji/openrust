"""回调关联和 Hive 验收共用的视频版本与供应商响应。独立视频场景已迁入 Rust。"""

import http.client
import http.server
import json
from pathlib import Path
import runpy
from urllib.parse import parse_qs, urlsplit
import xml.etree.ElementTree as XML

ROOT = Path(__file__).resolve().parents[2]
VIDEO = runpy.run_path(str(ROOT / "tests/moderation/aliyun_video_acceptance.py"))
MEDIA = VIDEO["OBJECTS"]
HTTP = VIDEO["ALIYUN"]["HTTP"]
ORIGIN, KEY = VIDEO["ORIGIN"], VIDEO["KEY"]
SECRET = "sightengine-video-private+/"
ROTATED = "rotated-sightengine-video-private+/"
PRIVATE = "sightengine-hidden-ocr-original"
TASK = "med_detailed"
COMMAND = "drivers:moderation-sightengine-video"


class Supplier(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def respond(self, status, payload):
        body = json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def form(self):
        assert self.headers["Content-Type"] == "application/x-www-form-urlencoded"
        return parse_qs(self.rfile.read(int(self.headers["Content-Length"])).decode(), strict_parsing=True)

    def authorization(self, parameters):
        assert parameters.pop("api_user") == ["local-sightengine-account"]
        secret, = parameters.pop("api_secret")
        assert secret == self.server.expected_secret

    def do_POST(self):
        assert self.path == "/1.0/video/check.json"
        params = self.form()
        self.authorization(params)
        clip, = params.pop("stream_url")
        assert params == {"models": ["violence,text-content-2.0"], "text_categories": ["email"],
                          "max_duration": ["900"]}
        source = urlsplit(clip)
        query = parse_qs(source.query, strict_parsing=True)
        version, = query["versionId"]
        assert f"{source.scheme}://{source.netloc}" == ORIGIN and source.path.endswith("/" + KEY)
        assert "X-Amz-Signature" in query and 0 < int(query["X-Amz-Expires"][0]) <= 300
        status, clip_data = MEDIA["download_media"](self.server, source)
        assert status == 200
        with self.server.lock:
            self.server.posted.append((version, clip_data))
            mode = self.server.mode
        if mode == "quota":
            self.respond(429, {"status": "failure", "error": {"message": PRIVATE}})
        elif mode == "lost-id":
            self.respond(200, {"status": "success", "media": {"id": "invalid-media-id", "uri": PRIVATE}})
        else:
            self.respond(200, {"status": "success", "media": {"id": TASK, "uri": PRIVATE}})

    def do_GET(self):
        base = urlsplit(self.path)
        assert base.path == "/1.0/video/byid.json"
        params = parse_qs(base.query, strict_parsing=True)
        self.authorization(params)
        assert set(params) == {"id"}
        task, = params["id"]
        with self.server.lock:
            self.server.queried.append(task)
            stopped = task in self.server.stops
        status = {"med_running": "ongoing", "med_failed": "failure", "med_other": "unknown"}.get(task, "finished")
        if stopped:
            status = "stopped"
        payload = {"status": "success", "request": {"id": "se-query-reference"},
                   "output": {"media": {"id": task, "uri": PRIVATE},
                              "data": {"status": status, "progress": .6, "frames": []}}}
        data = payload["output"]["data"]
        if task == TASK:
            data["frames"] = [{
                "info": {"position": 1.125}, "violence": {"prob": .96},
                "text": {"detected_categories": ["email"],
                         "detections": {"email": {"details": [{"match": PRIVATE}]}}},
            }]
        elif task == "med_wrongid":
            payload["output"]["media"]["id"] = "med_foreign"
        elif task == "med_invalidprogress":
            data["progress"] = 1.2
        elif task == "med_invalidtime":
            data["frames"] = [{"info": {"position": -1}, "violence": {"prob": .9}}]
        if task == "med_forbidden":
            self.respond(403, {"status": "failure", "error": {"message": PRIVATE}})
        else:
            self.respond(200, payload)

    def do_DELETE(self):
        assert self.path == "/1.0/video/byid.json"
        params = self.form()
        self.authorization(params)
        assert set(params) == {"id"}
        task, = params["id"]
        with self.server.lock:
            self.server.stops.append(task)
        self.respond(200, {"status": "success", "request": {"id": "se-stop-reference"}})


def versioned_clips(work, storage):
    storage("PUT", query="versioning=", content=(
        b'<VersioningConfiguration xmlns="http://s3.amazonaws.com/doc/2006-03-01/">'
        b'<Status>Enabled</Status></VersioningConfiguration>'))
    original, changed = VIDEO["video_samples"](work, "purple", "white")
    storage("PUT", KEY, content=original)
    storage("PUT", KEY, content=changed)
    result = XML.fromstring(storage("GET", query="versions="))
    versions = {node.findtext("{*}IsLatest"): node.findtext("{*}VersionId")
                for node in result.findall("{*}Version") if node.findtext("{*}Key") == KEY}
    first, last = versions["false"], versions["true"]
    assert first != last and "null" not in {first, last}
    storage("GET", KEY, status=403, signed=False)
    return first, last, original, changed
