"""验证真实 HTTP、独立 Artisan 和 Worker 输出的 OTLP protobuf。

运行时通过 PYTHONPATH 提供 opentelemetry-proto==1.43.0。
"""
import argparse
from collections import Counter
from contextlib import closing, contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time

from opentelemetry.proto.collector.logs.v1.logs_service_pb2 import (
    ExportLogsPartialSuccess, ExportLogsServiceRequest, ExportLogsServiceResponse,
)
from opentelemetry.proto.collector.metrics.v1.metrics_service_pb2 import (
    ExportMetricsPartialSuccess, ExportMetricsServiceRequest, ExportMetricsServiceResponse,
)
from opentelemetry.proto.collector.trace.v1.trace_service_pb2 import (
    ExportTracePartialSuccess, ExportTraceServiceRequest, ExportTraceServiceResponse,
)


ROOT = Path(__file__).resolve().parents[1]
PRIVATE = (b"private-command-input", b"private-job-input", b"private-url-id",
           b"private-job-error", b"private-exception-message", b"private-explicit-report", b"private-explicit-source",
           b"private-log-context", b"private-sql-literal", b"private_missing_table", b"private-cookie", b"private-query",
           b"private-license", b"private-otel-header", b"private-response-body")
SENTRY_SPAN_FIELDS = ("sentry.name", "sentry.op")


class Collector(ThreadingHTTPServer):
    def __init__(self):
        super().__init__(("127.0.0.1", 0), CollectorHandler)
        self.requests = []
        self.responses = {}
        self.received_traceparents = []
        self.stream_release = {mode: threading.Event() for mode in ("complete", "fail", "cancel")}
        self.redirect_to = None
        self.retry_received = False
        self.lock = threading.Lock()


class CollectorHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/outbound-stream/"):
            mode = self.path.rsplit("/", 1)[1]
            self.send_response(200)
            self.send_header("Content-Length", "9")
            self.end_headers()
            try:
                self.wfile.write(b"ready")
                self.wfile.flush()
                if self.server.stream_release[mode].wait(8) and mode == "complete":
                    self.wfile.write(b"done")
            except (BrokenPipeError, ConnectionResetError):
                pass
            return
        with self.server.lock:
            self.server.received_traceparents.append(self.headers.get("traceparent"))
            retry_failure = self.path == "/retry" and not self.server.retry_received
            self.server.retry_received |= self.path == "/retry"
        if self.path in ("/slow-body", "/interrupted-body"):
            self.send_response(200)
            self.send_header("Content-Length", "7")
            self.end_headers()
            self.wfile.flush()
            if self.path == "/slow-body":
                time.sleep(0.25)
                try:
                    self.wfile.write(b"fixture")
                except (BrokenPipeError, ConnectionResetError):
                    pass
            return
        location = self.server.redirect_to if self.path == "/redirect" else None
        self.send_response(503 if retry_failure else 302 if location else 204)
        if location:
            self.send_header("Location", location)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        with self.server.lock:
            pending = self.server.responses.get(self.path, [])
            status = pending.pop(0) if pending else 200
            partial = (status == 299)
            delayed = (status == 298)
            if partial or delayed:
                status = 200
            self.server.requests.append((self.path, dict(self.headers), body, status))
        if status == 0:
            time.sleep(4)
            return
        if delayed:
            time.sleep(0.5)
        reply = b""
        if partial:
            partial_responses = {
                "/v1/logs": ExportLogsServiceResponse(partial_success=ExportLogsPartialSuccess(
                    rejected_log_records=1, error_message="fixture partial success",
                )),
                "/v1/metrics": ExportMetricsServiceResponse(partial_success=ExportMetricsPartialSuccess(
                    rejected_data_points=2, error_message="fixture partial success",
                )),
                "/v1/traces": ExportTraceServiceResponse(partial_success=ExportTracePartialSuccess(
                    rejected_spans=3, error_message="fixture partial success",
                )),
            }
            reply = partial_responses[self.path].SerializeToString()
        self.send_response(status)
        self.send_header("Content-Type", "application/x-protobuf")
        self.send_header("Content-Length", str(len(reply)))
        if status in (429, 503):
            self.send_header("Retry-After", "1")
        self.end_headers()
        if reply:
            self.wfile.write(reply)

    def log_message(self, *_args):
        pass


@contextmanager
def collector_server():
    with Collector() as collector:
        thread = threading.Thread(target=collector.serve_forever, daemon=True)
        thread.start()
        try:
            yield collector
        finally:
            collector.shutdown()
            thread.join()


def attrs(attributes):
    return {entry.key: getattr(entry.value, entry.value.WhichOneof("value")) for entry in attributes}


def decode(requests):
    spans, metrics, logs = [], [], []
    for path, headers, body, status in requests:
        assert headers.get("content-type", headers.get("Content-Type")) == "application/x-protobuf", headers
        assert not {"api-key", "x-private"} & {header.lower() for header in headers}
        assert len(body) <= 999_999, (path, len(body))
        assert all(value not in body for value in PRIVATE)
        assert all(field.encode() not in body for field in SENTRY_SPAN_FIELDS), path
        if status != 200:
            continue
        if path == "/v1/traces":
            protobuf = ExportTraceServiceRequest.FromString(body)
            for resource in protobuf.resource_spans:
                service = attrs(resource.resource.attributes)["service.name"]
                spans.extend((service, span) for scope in resource.scope_spans for span in scope.spans)
        elif path == "/v1/metrics":
            protobuf = ExportMetricsServiceRequest.FromString(body)
            for resource in protobuf.resource_metrics:
                service = attrs(resource.resource.attributes)["service.name"]
                metrics.extend((service, metric) for scope in resource.scope_metrics for metric in scope.metrics)
        elif path == "/v1/logs":
            protobuf = ExportLogsServiceRequest.FromString(body)
            for resource in protobuf.resource_logs:
                service = attrs(resource.resource.attributes)["service.name"]
                logs.extend((service, log) for scope in resource.scope_logs for log in scope.log_records)
        else:
            raise AssertionError(path)
    return spans, metrics, logs


def cli(binary, env, *args, exit_code=0):
    outcome = subprocess.run([binary, "artisan", *args], env=env, capture_output=True, timeout=25)
    assert outcome.returncode == exit_code, (args, outcome.returncode, outcome.stdout, outcome.stderr)
    assert b"private-license" not in outcome.stdout + outcome.stderr
    return outcome


def request(port, path, trace_id="01234567890123456789012345678901"):
    connection = HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        connection.request("GET", path, headers={
            "traceparent": f"00-{trace_id}-0123456789012345-01",
            "Cookie": "private-cookie",
        })
        response = connection.getresponse()
        response.read()
        return response.status
    finally:
        connection.close()


STREAM_TRACES = {"complete": "3" * 32, "fail": "4" * 32, "cancel": "5" * 32}
OUTBOUND_STREAM_TRACES = {"complete": "6" * 32, "fail": "7" * 32, "cancel": "8" * 32}


def check_open_stream(mode, port, root, collector, upstream=None):
    trace_id = (STREAM_TRACES if upstream is None else OUTBOUND_STREAM_TRACES)[mode]
    route = "/api/stream" if upstream is None else "/api/outbound-stream"
    connection = HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        connection.request("GET", f"{route}/{mode}", headers={
            "traceparent": f"00-{trace_id}-0123456789012345-01",
        })
        with connection.getresponse() as response:
            assert response.status == 200 and response.read(5) == b"ready"
            assert request(port, "/api/probe/flush") == 204
            spans, _, _ = decode(collector.requests.copy())
            assert all(span.trace_id.hex() != trace_id for _, span in spans), mode
            if mode == "cancel":
                return
            if upstream is None:
                (root / f"release-{mode}").touch()
            else:
                upstream.stream_release[mode].set()
            if mode == "complete":
                assert response.read() == b"done"
            else:
                from http.client import IncompleteRead

                try:
                    response.read()
                except IncompleteRead:
                    pass
                else:
                    raise AssertionError("预期客户端读到正文中断")
    finally:
        connection.close()


def web(binary, env, root, collector, upstream):
    import signal

    process_flags = subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    with (root / "http.log").open("wb") as log:
        process = subprocess.Popen([binary], env=env | {
            "APP_HOST": "127.0.0.1", "APP_PORT": str(port), "NEW_RELIC_TEST_HTTP": "1",
        }, stdout=log, stderr=log, creationflags=process_flags)
        try:
            for _ in range(100):
                assert process.poll() is None, (root / "http.log").read_text()
                try:
                    assert request(port, "/api/probe/private-url-id?value=private-query") == 204
                    break
                except ConnectionRefusedError:
                    time.sleep(0.05)
            else:
                raise AssertionError("HTTP 未监听")
            assert request(port, "/api/probe/dependency") == 202
            assert request(port, "/api/probe/fail") == 500
            assert request(port, "/api/probe/report") == 205
            assert request(port, "/api/probe/log") == 201
            assert request(port, "/api/probe/buffer-retain", "1" * 32) == 200
            assert request(port, "/api/probe/buffer-flush", "2" * 32) == 206
            assert request(port, "/api/probe/flush") == 204
            assert request(port, "/private-url-id") == 404
            for mode in STREAM_TRACES:
                check_open_stream(mode, port, root, collector)
            for mode in OUTBOUND_STREAM_TRACES:
                check_open_stream(mode, port, root, collector, upstream)
            assert request(port, "/api/probe/flush") == 204
        finally:
            for release in upstream.stream_release.values():
                release.set()
            process.send_signal(signal.CTRL_BREAK_EVENT if os.name == "nt" else signal.SIGTERM)
            try:
                assert process.wait(timeout=15) == 0, (root / "http.log").read_text()
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                raise


def scheduled_processes(binary, env, root, collector):
    service = "acceptance-schedule"
    trace_id = "9" * 32
    trace_state = "example=value"
    marker = root / "release-scheduled"
    start = len(collector.requests)
    try:
        cli(binary, env | {
            "NEW_RELIC_TEST_SCHEDULE": "1",
            "NEW_RELIC_APP_NAME": service,
            "TRACEPARENT": f"00-{trace_id}-0123456789012345-01",
            "TRACESTATE": trace_state,
        }, "schedule:run")
        spans, _, _ = decode(collector.requests[start:])
        scheduled = [span for name, span in spans if name == service]
        assert [span.name for span in scheduled] == ["artisan schedule:run"], scheduled
        parent = scheduled[0]
        assert parent.trace_id.hex() == trace_id and parent.parent_span_id.hex() == "0123456789012345"
        assert parent.trace_state == trace_state
    finally:
        marker.touch()
    deadline = time.monotonic() + 10
    while True:
        spans, _, _ = decode(collector.requests[start:])
        scheduled = [span for name, span in spans if name == service]
        children = [span for span in scheduled if span.name == "artisan schedule:finish"]
        if len(children) == 2:
            break
        assert time.monotonic() < deadline, scheduled
        time.sleep(0.05)
    assert len(scheduled) == 7, scheduled
    for name, code in (("telemetry-background-ok", 0), ("telemetry-background-fail", 7)):
        task = next(span for span in scheduled if span.name == f"schedule {name}")
        child = next(span for span in children if span.span_id == task.parent_span_id)
        command = next(span for span in scheduled if span.parent_span_id == task.span_id)
        assert child.parent_span_id == parent.span_id
        assert command.name == "artisan telemetry:scheduled"
        for span in (child, task, command):
            assert span.trace_id == parent.trace_id
            assert span.trace_state == trace_state
            assert attrs(span.attributes)["process.exit.code"] == code
            assert span.status.code == (2 if code else 0)
    print("后台调度父进程先完成，子进程沿用链路并记录各自退出状态", flush=True)


def worker_outcomes(binary, enabled, root, collector):
    reports = root / "worker-reports"
    log = root / "parallel-logs.log"
    worker = enabled | {"NEW_RELIC_TEST_REPORTS": str(reports), "NEW_RELIC_APP_NAME": "outcome-worker",
                        "LOG_CHANNEL": "telemetry_file"}
    cases = {
        "retry-once": ["retrying", "processed"],
        "release-once": ["released", "processed"],
        "terminal": ["retrying", "failed"],
        "missing": ["missing_models"],
        "replace": ["debounced", "deleted"],
    }
    statuses = {"processed": "success", "retrying": "released_after_exception"}
    for isolated in (False, True):
        for case, expected in cases.items():
            reports.write_bytes(b"")
            cli(binary, enabled, "telemetry:lifecycle", ("isolated-" if isolated else "") + case)
            for index, outcome in enumerate(expected):
                start = len(collector.requests)
                offset = log.stat().st_size if log.exists() else 0
                result = cli(binary, worker, "queue:work", "database", "--queue=telemetry",
                             "--once", "--tries=2", "--json")
                row = json.loads(result.stdout.splitlines()[-1])
                assert row["status"] == statuses.get(outcome, outcome), (case, row)
                if outcome in ("released", "retrying"):
                    assert row["retrying"] == (outcome == "retrying"), row
                assert row["level"] == ("warning" if outcome in ("retrying", "failed") else "info"), row
                assert reports.read_bytes() == (b"1" if outcome == "failed" else b""), (case, row)
                records = log.read_bytes()[offset:].decode().splitlines() if log.exists() else []
                warnings = [line for line in records if '"retry_in_ms"' in line]
                assert len(warnings) == int(outcome == "retrying"), (case, warnings)
                for line in warnings:
                    assert ".WARNING:" in line, line
                    context = json.loads(line[line.index("{"):])
                    assert (context["job"], context["attempt"], context["retry_in_ms"]) == ("telemetry.batch.item", 1, 0)
                spans, metrics, _ = decode(collector.requests[start:])
                consumer, = [s for service, s in spans if service == "outcome-worker" and s.kind == 5]
                fields = attrs(consumer.attributes)
                assert fields["queue.attempt"] == row["attempts"] == (1 if case == "replace" else index + 1)
                label = "error" if outcome == "failed" else "success"
                assert (fields["queue.outcome"], fields["queue.result"]) == (outcome, label), fields
                assert (consumer.status.code == 2) == (outcome == "failed"), fields
                points = [(attrs(p.attributes), p.count) for service, m in metrics
                          if service == "outcome-worker" and m.name == "queue.job.duration"
                          for p in m.histogram.data_points]
                assert [(a["queue.outcome"], a["queue.result"], n) for a, n in points] == [(outcome, label, 1)], points
                children = [s for _, s in spans if s.name.startswith("queue execute ")]
                assert len(children) == int(isolated and not (case == "replace" and index == 1)), (case, children)
                for child in children:
                    assert child.parent_span_id == consumer.span_id and child.trace_id == consumer.trace_id
                    assert attrs(child.attributes)["queue.outcome"] == ("failed" if outcome == "retrying" else outcome)
    with closing(sqlite3.connect(root / "db.sqlite")) as db:
        before = db.execute("select count(*) from job_batches").fetchone()[0]
    cli(binary, enabled, "telemetry:batch", "delete")
    start = len(collector.requests)
    cli(binary, worker, "queue:work", "database", "--queue=telemetry", "--stop-when-empty", "--json")
    spans, _, _ = decode(collector.requests[start:])
    assert Counter(attrs(s.attributes)["queue.outcome"] for _, s in spans if s.kind == 5) == {"deleted": 2}
    with closing(sqlite3.connect(root / "db.sqlite")) as db:
        assert db.execute("select count(*) from jobs where queue='telemetry'").fetchone() == (0,)
        assert db.execute("select count(*) from job_batches where pending_jobs=0 and failed_jobs=0 "
                          "and finished_at is not null").fetchone() == (before + 1,)
    print("普通与隔离 Worker 的重试、释放、失败报告、缺行、防抖、删除和批次 OTLP 通过", flush=True)


def main(binary, driver, queue):
    (ROOT / "target/tmp").mkdir(parents=True, exist_ok=True)
    with collector_server() as collector, collector_server() as other, tempfile.TemporaryDirectory(
        dir=ROOT / "target/tmp", prefix="new-relic-runtime-"
    ) as temp:
        root = Path(temp)
        collector.redirect_to = f"http://127.0.0.1:{other.server_port}/redirected"
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("NEW_RELIC_", "OTEL_", "DB_", "APP_", "QUEUE_", "AWS_", "SQS_"))}
        env |= {
            "TMPDIR": temp, "APP_BASE_PATH": temp, "APP_ENV": "testing", "APP_DEBUG": "false",
            "APP_DISABLED_RUNNERS": "queue,schedule", "APP_CONFIG_CACHE": str(root / "configuration.json"),
            "DB_CONNECTION": driver, "DB_DATABASE": str(root / "db.sqlite"),
            "NEW_RELIC_TEST_ALLOWED_UPSTREAM": f"http://127.0.0.1:{collector.server_port}/private-url-id?token=private-query",
            "NEW_RELIC_TEST_OTHER_UPSTREAM": f"http://127.0.0.1:{other.server_port}/private-url-id",
            "NEW_RELIC_TEST_REDIRECT_UPSTREAM": f"http://127.0.0.1:{collector.server_port}/redirect",
            "NEW_RELIC_TEST_BODY_UPSTREAM": f"http://127.0.0.1:{other.server_port}",
            "NEW_RELIC_PROPAGATE_ORIGINS": f"http://127.0.0.1:{collector.server_port}",
            "CACHE_STORE": "file", "SESSION_DRIVER": "array", "QUEUE_CONNECTION": queue,
            "NEW_RELIC_TEST_QUEUE": queue,
            "APP_NAME": "acceptance-app",
            "NEW_RELIC_COLLECTOR_ENDPOINT": f"http://127.0.0.1:{collector.server_port}",
            "NEW_RELIC_LICENSE_KEY": "private-license",
            "OTEL_EXPORTER_OTLP_HEADERS": "x-private=private-otel-header,api-key=private-otel-header",
        }
        if driver == "sqlite":
            (root / "db.sqlite").touch()
        else:
            env["DB_URL"] = os.environ[("TEST_POSTGRES_URL" if driver == "pgsql" else "TEST_MYSQL_URL")]
            env["DB_DATABASE"] = "acceptance_fixture"
        if queue == "redis":
            env.update(REDIS_HOST="127.0.0.1", REDIS_PORT=os.environ["TEST_REDIS_PORT"], REDIS_DB="0")
        if queue == "beanstalkd":
            env.update(BEANSTALKD_QUEUE_HOST="127.0.0.1",
                       BEANSTALKD_QUEUE_PORT=os.environ["TEST_BEANSTALKD_PORT"])
        if queue == "sqs":
            endpoint = os.environ["TEST_SQS_ENDPOINT"]
            env.update(AWS_ACCESS_KEY_ID="fixture", AWS_SECRET_ACCESS_KEY="fixture",
                       AWS_DEFAULT_REGION="us-east-1", AWS_EC2_METADATA_DISABLED="true",
                       SQS_ENDPOINT=endpoint, SQS_PREFIX=f"{endpoint}/000000000000")
        cli(binary, env, "telemetry:probe")
        assert collector.requests == [], "默认未启用的扩展发送了遥测"
        cli(binary, env, "migrate", "--force")
        cli(binary, env, "telemetry:enqueue")
        cli(binary, env, "telemetry:enqueue", "--fail")
        enabled = env | {"NEW_RELIC_ENABLED": "true", "NEW_RELIC_LOGS_ENABLED": "true",
                         "NEW_RELIC_EXCEPTION_STACKTRACE": "true"}

        collector.responses["/v1/traces"] = [503, 299]
        collector.responses["/v1/metrics"] = [299]
        collector.responses["/v1/logs"] = [299]
        web(binary, enabled, root, collector, other)
        requests = collector.requests.copy()
        attempts = [item for item in requests if item[0] == "/v1/traces"]
        assert any(item[3] == 503 for item in attempts) and any(item[3] == 200 for item in attempts)
        spans, metrics, logs = decode(requests)
        for mode, trace_id in STREAM_TRACES.items():
            matching = [span for _, span in spans if span.trace_id.hex() == trace_id and span.kind == 2]
            assert len(matching) == 1, (mode, matching)
            span = matching[0]
            fields = attrs(span.attributes)
            assert span.name == "GET /api/stream/{id}" and fields["http.response.status_code"] == 200
            assert fields["custom.stream.polled"] == "yes"
            assert span.status.code == (2 if mode == "fail" else 0)
            assert fields.get("error.type") == ("response_body" if mode == "fail" else None)
            assert any(event.name == "openrust.operation.cancelled" for event in span.events) == (mode == "cancel")
        print("流式正文的正常完成、读取失败与断开只结束一次请求跨度", flush=True)
        for mode, trace_id in OUTBOUND_STREAM_TRACES.items():
            matching = [span for _, span in spans if span.trace_id.hex() == trace_id]
            parents = [span for span in matching if span.kind == 2]
            children = [span for span in matching if span.kind == 3]
            assert len(parents) == len(children) == 1, (mode, matching)
            span = children[0]
            fields = attrs(span.attributes)
            assert span.parent_span_id == parents[0].span_id
            assert span.name == "GET" and fields["http.response.status_code"] == 200
            assert span.status.code == (2 if mode == "fail" else 0)
            assert fields.get("error.type") == ("response_body" if mode == "fail" else None)
            assert any(event.name == "openrust.operation.cancelled" for event in span.events) == (mode == "cancel")
        print("出站流式请求在读完、失败及取消时只结束一次客户端跨度", flush=True)
        http_spans = {attrs(span.attributes)["http.response.status_code"]: span for name, span in spans
                      if name == "acceptance-app" and span.kind == 2
                      and span.trace_id.hex() not in STREAM_TRACES.values()
                      and span.trace_id.hex() not in OUTBOUND_STREAM_TRACES.values()}
        assert {204, 404, 500} <= http_spans.keys(), http_spans
        assert http_spans[204].name == "GET /api/probe/{id}", http_spans[204]
        assert http_spans[204].trace_id.hex() == "01234567890123456789012345678901"
        assert http_spans[204].parent_span_id.hex() == "0123456789012345"
        assert http_spans[404].status.code == 0 and http_spans[404].name == "GET"
        assert http_spans[500].status.code == 2
        events = [event for event in http_spans[500].events if event.name == "exception"]
        assert len(events) == 1 and attrs(events[0].attributes).get("exception.type")
        assert "exception.stacktrace" not in attrs(events[0].attributes)
        reported = [event for event in http_spans[205].events if event.name == "exception"]
        assert len(reported) == 3, reported
        for event in reported:
            report_fields = attrs(event.attributes)
            assert "ReportProbe" in report_fields["exception.type"]
            assert report_fields["exception.stacktrace"]
            # type_name 返回定义位置；新版 Rust 将 io::Error 的定义移至 core。
            assert report_fields["exception.cause_types"] in ("std::io::error::Error", "core::io::error::Error")
        assert http_spans[201].name == "logged transaction"
        assert http_spans[206].name == "GET /api/probe/{id}"
        assert attrs(http_spans[201].attributes).get("custom.operation") == "fixture"
        assert any(span.name == "log error" and span.parent_span_id == http_spans[201].span_id
                   for _, span in spans)
        log = next(log for name, log in logs
                   if name == "acceptance-app" and log.body.string_value == "linked fixture record")
        assert log.body.string_value == "linked fixture record", log
        assert log.trace_id == http_spans[201].trace_id and log.span_id == http_spans[201].span_id
        assert attrs(log.attributes).get("context.operation") == "sample", log
        assert "context.secret" not in attrs(log.attributes)
        buffered = {log.body.string_value: (log.trace_id, log.span_id) for _, log in logs}
        native_log = (root / "parallel-logs.log").read_text()
        assert all(field not in native_log for field in SENTRY_SPAN_FIELDS)
        for message, status in (("buffered fixture record", 200), ("flush fixture record", 206)):
            span = http_spans[status]
            assert buffered[message] == (span.trace_id, span.span_id)
            assert message in native_log
        print("实际异常报告、脱敏及结构化日志 Trace 关联通过", flush=True)
        parent = http_spans[202]
        children = [span for name, span in spans if name == "acceptance-app"
                    and span.parent_span_id == parent.span_id and span.trace_id == parent.trace_id]
        http_children = [span for span in children if attrs(span.attributes).get("http.request.method") == "GET"]
        db_children = [span for span in children if attrs(span.attributes).get("db.system.name")]
        assert len(http_children) == 10 and len(db_children) >= 4
        assert any(span.end_time_unix_nano - span.start_time_unix_nano >= 220_000_000
                   and attrs(span.attributes).get("http.response.status_code") == 200
                   for span in http_children)
        client_errors = {attrs(span.attributes).get("error.type") for span in http_children
                         if span.status.code == 2}
        assert {"timeout", "response_body", "503"} <= client_errors, client_errors
        assert sum(event.name == "openrust.operation.cancelled" for span in http_children
                   for event in span.events) == 1
        assert any(span.status.code == 2 for span in db_children), db_children
        assert len(collector.received_traceparents) == 2
        assert all(header and header.split("-")[1] == parent.trace_id.hex()
                   for header in collector.received_traceparents)
        assert other.received_traceparents == [None] * 8
        assert {"http.client.request.duration", "db.client.operation.duration"} <= {metric.name for _, metric in metrics}
        print(f"{driver} 出站 HTTP 与 SQL 子链路、查询失败、跨 Origin 重定向及传播白名单通过", flush=True)
        http_metric = next(metric for _, metric in metrics if metric.name == "http.server.request.duration")
        assert http_metric.unit == "s" and http_metric.histogram.aggregation_temporality == 1
        points = [attrs(point.attributes) for point in http_metric.histogram.data_points]
        assert any(point.get("http.route") == "/api/probe/{id}" and point.get("error.type") == "500"
                   for point in points), points
        print("HTTP 路由模板、W3C 父链路、5xx、Delta 指标与 503 重试通过", flush=True)

        scheduled_processes(binary, enabled, root, collector)

        start = len(collector.requests)
        collector.responses["/v1/traces"] = [400]
        artisan = enabled | {"NEW_RELIC_APP_NAME": "acceptance-artisan"}
        cli(binary, artisan, "telemetry:probe")
        rejected = [item for item in collector.requests[start:] if item[0] == "/v1/traces"]
        assert len(rejected) == 1 and rejected[0][3] == 400
        start = len(collector.requests)
        collector.responses["/v1/traces"] = [429]
        cli(binary, artisan, "telemetry:probe")
        assert [item[3] for item in collector.requests[start:] if item[0] == "/v1/traces"] == [429, 200]
        cli(binary, artisan, "telemetry:probe", "private-command-input", "--fail", exit_code=1)
        shortcut_start = len(collector.requests)
        for arguments in ((), ("list",), ("help", "telemetry:probe"),
                          ("telemetry:probe", "--help"), ("--version",)):
            cli(binary, artisan, *arguments)
        shortcut_spans, _, _ = decode(collector.requests[shortcut_start:])
        assert sorted(span.name for _, span in shortcut_spans) == [
            "artisan help", "artisan help", "artisan list", "artisan list", "artisan version",
        ]
        print("独立 Artisan 的隐式 list、显式 list、help、--help 与 --version 通过", flush=True)
        if driver == "sqlite" and queue == "database":
            overload_start = len(collector.requests)
            collector.responses["/v1/traces"] = [298]
            collector.responses["/v1/logs"] = [298]
            overload = cli(binary, enabled, "telemetry:overload").stdout.decode()
            drops = next(line.split()[1:] for line in overload.splitlines() if line.startswith("drops "))
            dropped_spans, dropped_logs = map(int, drops)
            assert dropped_spans > 0 and dropped_logs > 0, drops
            overload_spans, _, overload_logs = decode(collector.requests[overload_start:])
            assert sum(span.name == "log error" for _, span in overload_spans) + dropped_spans == 4096
            assert len(overload_logs) + dropped_logs == 4096
            print(f"实际生成 4096 条错误日志和 4096 个错误 Span，限额内送达且过载计数吻合，"
                  f"丢弃 Span {dropped_spans}、日志 {dropped_logs}", flush=True)
        cli(binary, enabled | {"NEW_RELIC_APP_NAME": "acceptance-producer"}, "telemetry:enqueue")
        cli(binary, enabled | {"NEW_RELIC_APP_NAME": "acceptance-batch"}, "telemetry:batch")
        cli(binary, enabled | {"NEW_RELIC_APP_NAME": "acceptance-worker"},
            "queue:work", queue, "--queue=telemetry", "--stop-when-empty", "--tries=1")
        spans, metrics, logs = decode(collector.requests.copy())
        assert any(name == "acceptance-artisan" and span.name == "artisan telemetry:probe"
                   and span.status.code == 2 for name, span in spans)
        assert any(name == "acceptance-worker" and span.kind == 5
                   and attrs(span.attributes)["queue.result"] == "success" for name, span in spans)
        assert any(name == "acceptance-worker" and span.kind == 5
                   and span.status.code == 2
                   and attrs(span.attributes)["queue.result"] == "error" for name, span in spans)
        assert any(name == "acceptance-worker" and metric.name == "queue.job.duration"
                   for name, metric in metrics)
        worker_spans = [span for name, span in spans if name == "acceptance-worker"]
        assert all(span.name != "artisan queue:work" for span in worker_spans), worker_spans
        job_ids = {span.span_id for span in worker_spans if span.name.startswith("queue ")}
        assert any(span.name == "artisan telemetry:probe" and span.parent_span_id in job_ids
                   for span in worker_spans), worker_spans
        produced = next(span for name, span in spans if name == "acceptance-producer" and span.kind == 4)
        assert any(span.kind == 5 and any(link.trace_id == produced.trace_id and link.span_id == produced.span_id
                                         for link in span.links) for span in worker_spans), worker_spans
        batch_links = {(span.trace_id, span.span_id) for name, span in spans
                       if name == "acceptance-batch" and span.name == "queue create"}
        worker_links = {(link.trace_id, link.span_id) for span in worker_spans for link in span.links}
        assert len(batch_links) == 2 and batch_links <= worker_links
        isolated = next(span for span in worker_spans if span.name == "queue execute telemetry.batch.item")
        assert any(span.kind == 5 and span.span_id == isolated.parent_span_id
                   and span.trace_id == isolated.trace_id for span in worker_spans)
        print(f"独立 Artisan、{queue}/{driver} Worker 的生产者／批量关联、隔离子进程、拒收和退出刷新通过", flush=True)

        if queue == "database" and driver == "sqlite":
            worker_outcomes(binary, enabled, root, collector)
            start = len(collector.requests)
            producer = enabled | {"NEW_RELIC_APP_NAME": "acceptance-lifecycle-producer"}
            worker = enabled | {"NEW_RELIC_APP_NAME": "acceptance-lifecycle-worker",
                                "QUEUE_WORKER_TIMED_OUT_EXIT_CODE": "77"}
            cli(binary, producer, "telemetry:lifecycle", "release-once")
            cli(binary, worker, "queue:work", queue, "--queue=telemetry", "--stop-when-empty", "--tries=2")
            cli(binary, producer, "telemetry:lifecycle", "hard-timeout")
            cli(binary, worker, "queue:work", queue, "--queue=telemetry", "--stop-when-empty", "--tries=1",
                exit_code=77)
            cli(binary, producer, "telemetry:lifecycle", "after-restart")
            cli(binary, worker, "queue:work", queue, "--queue=telemetry", "--stop-when-empty", "--tries=1")
            lifecycle_spans, lifecycle_metrics, _ = decode(collector.requests[start:])
            consumers = [span for name, span in lifecycle_spans
                         if name == "acceptance-lifecycle-worker" and span.kind == 5]
            outcomes = [(span, attrs(span.attributes)["queue.outcome"]) for span in consumers]
            assert sorted(result for _, result in outcomes) == [
                "processed", "processed", "released", "timed_out",
            ], [(span.name, attrs(span.attributes)) for span, _ in outcomes]
            released = next(span for span, result in outcomes if result == "released")
            assert released.links and any(list(span.links) == list(released.links)
                                          for span, result in outcomes if result == "processed")
            assert any(attrs(point.attributes).get("queue.outcome") == "timed_out"
                       for _, metric in lifecycle_metrics if metric.name == "queue.job.duration"
                       for point in metric.histogram.data_points)
            assert not any(span.name == "queue execute telemetry.batch.item" for _, span in lifecycle_spans)
            print("真实任务释放与重领、隔离任务强杀、Worker 退出与重启通过", flush=True)
            for lifecycle in ("deferred", "background", "null", "failover", "fallback"):
                start = len(collector.requests)
                connection = "failover" if lifecycle == "fallback" else lifecycle
                lifecycle_env = enabled | {"NEW_RELIC_TEST_QUEUE": connection}
                if lifecycle == "fallback":
                    lifecycle_env["NEW_RELIC_TEST_FAILOVER"] = "true"
                cli(binary, lifecycle_env, "telemetry:lifecycle", "lifecycle-driver")
                if lifecycle == "failover":
                    cli(binary, lifecycle_env, "queue:work", "database", "--queue=telemetry", "--stop-when-empty")
                deadline = time.monotonic() + 8
                while True:
                    spans, _, _ = decode(collector.requests[start:])
                    sends = [span for _, span in spans if span.kind == 4]
                    received = [span for _, span in spans if span.kind == 5]
                    if lifecycle != "background" or received or time.monotonic() >= deadline:
                        break
                    time.sleep(0.05)
                assert len(sends) == 1, (lifecycle, sends)
                if lifecycle == "null":
                    assert not received, received
                    continue
                assert len(received) == 1, (lifecycle, received)
                sent, job = sends[0], received[0]
                assert job.parent_span_id == sent.span_id or any(
                    link.span_id == sent.span_id and link.trace_id == sent.trace_id for link in job.links
                ), (lifecycle, job, sent)
            print("deferred、background、null、failover 首选及失败回退的生命周期链路通过", flush=True)

        start = len(collector.requests)
        cli(binary, enabled | {"NEW_RELIC_TEST_QUEUE": "sync"}, "telemetry:enqueue")
        sync_spans, _, _ = decode(collector.requests[start:])
        sender = next(span for _, span in sync_spans if span.kind == 4)
        assert any(span.kind == 5 and span.parent_span_id == sender.span_id for _, span in sync_spans)

        start = len(collector.requests)
        cli(binary, enabled | {"NEW_RELIC_TRACE_SAMPLE_RATIO": "0"}, "telemetry:probe")
        assert {item[0] for item in collector.requests[start:]} == {"/v1/metrics"}
        start = len(collector.requests)
        cli(binary, enabled | {"NEW_RELIC_METRICS_ENABLED": "false"}, "telemetry:probe")
        assert {item[0] for item in collector.requests[start:]} == {"/v1/traces"}
        start = len(collector.requests)
        cli(binary, enabled | {"NEW_RELIC_TRACES_ENABLED": "false"}, "telemetry:probe")
        assert {item[0] for item in collector.requests[start:]} == {"/v1/metrics"}
        print("sync 队列、独立采样及信号开关通过", flush=True)

        invalid_env = enabled.copy()
        invalid_env.pop("NEW_RELIC_COLLECTOR_ENDPOINT")
        invalid_env.pop("NEW_RELIC_LICENSE_KEY")
        missing = cli(binary, invalid_env, "telemetry:probe", exit_code=1)
        assert b"NEW_RELIC_LICENSE_KEY" in (missing.stdout + missing.stderr), (missing.stdout, missing.stderr)
        invalid_env["NEW_RELIC_COLLECTOR_ENDPOINT"] = "http://example.test"
        invalid = cli(binary, invalid_env, "telemetry:probe", exit_code=1)
        assert b"new_relic.collector_endpoint" in (invalid.stdout + invalid.stderr), (invalid.stdout, invalid.stderr)
        cli(binary, enabled, "config:cache")
        assert b"private-license" not in Path(enabled["APP_CONFIG_CACHE"]).read_bytes()
        cli(binary, env, "telemetry:probe")
        print("配置校验、凭据隔离以及配置缓存通过", flush=True)

        collector.responses["/v1/traces"] = [0]
        started = time.monotonic()
        cli(binary, enabled, "telemetry:probe")
        assert time.monotonic() - started < 12
        assert any(item[3] == 0 for item in collector.requests)
        print("导出超时期间命令保留正常退出码", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--driver", choices=("sqlite", "mysql", "pgsql"), default="sqlite")
    parser.add_argument("--queue", choices=("database", "redis", "beanstalkd", "sqs"), default="database")
    args = parser.parse_args()
    main(str(args.binary.resolve()), args.driver, args.queue)
