"""通过 DynamoDB Local 和本地部分失败端点验证缓存与批次重试。"""

import json
import os
import subprocess
import sys
import threading
import time
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.request import Request, urlopen

IMAGE = "amazon/dynamodb-local@sha256:6ada631ec7aa5fc83446855eb17233e3dad184fec47477e8140c6c569cfe0c86"


def run_cases(binary, endpoint_name, endpoint, *names):
    env = dict(os.environ, DYNAMODB_FIXTURE_REQUIRED="1")
    env[endpoint_name] = endpoint
    result = subprocess.run([binary, "--exact", *names], env=env, timeout=120,
                            stdout=subprocess.PIPE, text=True)
    print(result.stdout, flush=True)
    result.check_returncode()
    assert f"test result: ok. {len(names)} passed;" in result.stdout, names


def create_table(endpoint, name, key):
    now = datetime.now(timezone.utc)
    data = json.dumps({
        "TableName": name, "BillingMode": "PAY_PER_REQUEST",
        "AttributeDefinitions": [{"AttributeName": key, "AttributeType": "S"}],
        "KeySchema": [{"AttributeName": key, "KeyType": "HASH"}],
    }).encode()
    # 本地服务只检查请求的凭据格式。
    headers = {
        "X-Amz-Target": "DynamoDB_20120810.CreateTable",
        "Content-Type": "application/x-amz-json-1.0",
        "X-Amz-Date": now.strftime("%Y%m%dT%H%M%SZ"),
        "Authorization": f"AWS4-HMAC-SHA256 Credential=fixture/{now:%Y%m%d}/us-east-1/dynamodb/aws4_request, "
                         "SignedHeaders=host;x-amz-date, Signature=" + "0" * 64,
    }
    with urlopen(Request(endpoint, data, headers), timeout=10) as response:
        assert json.load(response)["TableDescription"]["TableName"] == name


def local_tables(binary):
    def docker(*args):
        return subprocess.check_output(["docker", *args], text=True, timeout=90).strip()

    container = docker("run", "--rm", "--detach", "--publish", "127.0.0.1::8000",
                       "--label", "org.openrust.acceptance.scope=dynamodb", IMAGE,
                       "-jar", "DynamoDBLocal.jar", "-inMemory", "-sharedDb", "-disableTelemetry")
    try:
        endpoint = "http://" + docker("port", container, "8000/tcp")
        deadline = time.monotonic() + 30
        while True:
            try:
                create_table(endpoint, "cache", "key")
                break
            except OSError as error:
                if hasattr(error, "code") or time.monotonic() >= deadline:
                    raise
                time.sleep(.2)
        create_table(endpoint, "custom_cache", "cache_id")
        run_cases(binary, "DYNAMODB_FIXTURE_ENDPOINT", endpoint,
                  "dynamodb_cache_batches_expiry_counters_and_locks_use_the_real_table",
                  "dynamodb_cache_uses_custom_attributes_for_conditions_and_batch_keys")
    finally:
        docker("rm", "-f", container)


class BatchHandler(BaseHTTPRequestHandler):
    def do_POST(self):
        operation = self.headers["X-Amz-Target"].split(".")[-1]
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        batch = body["RequestItems"]["retry_cache"]
        if operation == "BatchWriteItem":
            rows = [entry["PutRequest"]["Item"] for entry in batch]
            keys = [row["key"]["S"] for row in rows]
            self.server.writes.append(keys)
            pending = batch[-1:] if len(batch) > 1 or keys == ["retry:always-throttled"] else []
            for row in rows[:len(rows) - len(pending)]:
                self.server.items[row["key"]["S"]] = row
            response = {"UnprocessedItems": {"retry_cache": pending} if pending else {}}
        elif operation == "BatchGetItem":
            keys = [entry["key"]["S"] for entry in batch["Keys"]]
            self.server.reads.append(keys)
            retry = len(keys) > 1
            requested = keys[1:] if retry else keys
            response = {
                "Responses": {"retry_cache": [self.server.items[key] for key in requested if key in self.server.items]},
                "UnprocessedKeys": {"retry_cache": {"Keys": batch["Keys"][:1]}} if retry else {},
            }
        else:
            self.send_error(400, "Unexpected DynamoDB operation")
            return
        data = json.dumps(response).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/x-amz-json-1.0")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def retry_batches(binary):
    with HTTPServer(("127.0.0.1", 0), BatchHandler) as server:
        server.reads, server.writes, server.items = [], [], {}
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            run_cases(binary, "DYNAMODB_RETRY_ENDPOINT", f"http://127.0.0.1:{server.server_port}",
                      "dynamodb_cache_retries_partial_batches_and_reports_exhaustion")
        finally:
            server.shutdown()
            thread.join()
        assert sorted(server.writes[0]) == ["retry:first", "retry:second"], server.writes
        assert server.writes[1:] == [server.writes[0][-1:]] + [["retry:always-throttled"]] * 7, server.writes
        assert server.reads == [["retry:first", "retry:second", "retry:absent"], ["retry:first"]], server.reads


if __name__ == "__main__":
    local_tables(sys.argv[1])
    retry_batches(sys.argv[1])
