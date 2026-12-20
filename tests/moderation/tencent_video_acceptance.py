"""回调关联测试使用的点播供应商夹具。独立点播回归见 Rust moderation_protocol。"""

import json
from pathlib import Path
import runpy
from urllib.parse import parse_qs, urlsplit
import uuid

ROOT = Path(__file__).resolve().parents[2]
TC3 = runpy.run_path(str(ROOT / "tests/moderation/tencent_text_acceptance.py"))
ALIYUN = runpy.run_path(str(ROOT / "tests/moderation/aliyun_video_acceptance.py"))
MEDIA = ALIYUN["OBJECTS"]
ORIGIN, KEY = ALIYUN["ORIGIN"], ALIYUN["KEY"]
PRIVATE = TC3["PRIVATE_MARKER"]
BIZ, TASK = "video_profile", "vm-review-result"


class Supplier(TC3["Supplier"]):
    def do_POST(self):
        action = self.headers["X-TC-Action"]
        assert action in {"CreateVideoModerationTask", "DescribeTaskDetail", "CancelTask"}
        body, identity = self.verify(action, "vm", "2021-09-22")
        assert identity == "fixture-tencent-id"
        if action == "CreateVideoModerationTask":
            if expected := getattr(self.server, "expected_callback", None):
                assert (body.pop("CallbackUrl"), body.pop("Seed")) == expected
            assert set(body) == {"BizType", "Type", "Tasks"} and body["BizType"] == BIZ and body["Type"] == "VIDEO"
            task, = body["Tasks"]
            assert set(task) == {"DataId", "Input"} and uuid.UUID(task["DataId"]).version == 4
            assert set(task["Input"]) == {"Type", "Url"} and task["Input"]["Type"] == "URL"
            source = urlsplit(task["Input"]["Url"])
            assert f"{source.scheme}://{source.netloc}" == ORIGIN and source.path.endswith("/" + KEY)
            query = parse_qs(source.query, strict_parsing=True)
            version, = query["versionId"]
            assert "X-Amz-Signature" in query and 0 < int(query["X-Amz-Expires"][0]) <= 300
            status, payload = MEDIA["download_media"](self.server, source)
            assert status == 200
            with self.server.lock:
                data_id = task["DataId"]
                assert data_id not in self.server.references
                self.server.references.add(data_id)
                self.server.submissions.append((version, payload))
                mode = self.server.submit_mode
            if gate := getattr(self.server, "gate", None):
                reached, release = gate
                reached.set()
                assert release.wait(12), "回调夹具未释放受理凭据"
            result = {"DataId": data_id, "TaskId": TASK, "Code": "OK", "Message": PRIVATE}
            if mode == "wrong-reference":
                result["DataId"] = "different"
            elif mode == "quota":
                result["Code"] = "LimitExceeded"
            elif mode == "missing-id":
                result.pop("TaskId")
            value = {"Results": [result], "RequestId": "vm-submit"}
        elif action == "CancelTask":
            assert set(body) == {"TaskId"}
            task = body["TaskId"]
            assert task in {"pending", "pending-race"}
            with self.server.lock:
                self.server.cancellations.append(task)
                if task == "pending":
                    self.server.cancelled.add(task)
            if task == "pending-race":
                value = {"Error": {"Code": "FailedOperation.TaskHasBeenRunning", "Message": PRIVATE}}
            else:
                value = {"RequestId": "vm-cancel"}
        else:
            assert set(body) == {"TaskId", "ShowAllSegments"}
            task, show = body["TaskId"], body["ShowAllSegments"]
            assert isinstance(show, bool)
            with self.server.lock:
                self.server.queries.append((task, show))
                cancelled = task in self.server.cancelled
            status = {"pending": "PENDING", "running": "RUNNING", "pending-race": "PENDING",
                      "foreigner": "PENDING", "cancelled": "CANCELLED", "failed": "ERROR",
                      "unknown-state": "FUTURE"}.get(task, "FINISH")
            value = {"TaskId": task, "Type": "VIDEO", "BizType": BIZ,
                     "Status": "CANCELLED" if cancelled else status, "RequestId": "vm-details",
                     "Suggestion": "Pass", "Label": "Normal", "Labels": None}
            if task == TASK:
                value["ImageSegments"] = [{
                    "OffsetTime": "1.125", "Result": {
                        "Label": "Terror", "SubLabel": "Knife", "Suggestion": "Review", "Score": 88,
                        "Url": PRIVATE, "Results": [{
                            "Label": "Ad", "SubLabel": "Promotion", "Suggestion": "Review", "Score": 95,
                            "HitType": "text_rule", "Text": PRIVATE,
                            "Details": [{"Label": "Ad", "SubLabel": "Qr", "Suggestion": "Review", "Score": 98,
                                         "Text": PRIVATE, "OcrHitInfos": [{"Keyword": PRIVATE}]}],
                        }],
                    },
                }]
                value["AudioSegments"] = [{
                    "OffsetTime": "0.1", "Result": {
                        "Label": "Abuse", "SubLabel": "Insult", "Score": 93, "Suggestion": "Block", "Duration": "700",
                        "Text": PRIVATE, "Url": PRIVATE, "TextResults": [{"Label": "Ad", "Score": 89, "Suggestion": "Review"}],
                        "MoanResults": [{"Label": "Moan", "Score": 92, "Suggestion": "Review", "StartTime": 25, "EndTime": 500}],
                    },
                }]
                value["SegmentCosUrlList"] = {"ImageAllUrl": f"http://127.0.0.1:{self.server.server_port}/should-not-fetch"}
            elif task == "foreigner":
                value["BizType"] = "another_profile"
            elif task == "live":
                value["Type"] = "LIVE_VIDEO"
            elif task == "wrong-id":
                value["TaskId"] = "another-task"
            elif task == "bad-time":
                value["ImageSegments"] = [{"OffsetTime": "-1", "Result": {"Label": "Normal", "Suggestion": "Pass"}}]
            elif task == "quota":
                value = {"Error": {"Code": "RequestLimitExceeded", "Message": PRIVATE}}
        response = json.dumps({"Response": value}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(response)))
        self.end_headers()
        self.wfile.write(response)
