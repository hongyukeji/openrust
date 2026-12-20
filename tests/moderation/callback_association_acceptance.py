"""真实三库检验点播提前回调延期、关联和原任务确认。"""

import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing, nullcontext
import hashlib
import http.server
import json
import os
from pathlib import Path
import runpy
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
from urllib.parse import parse_qs, unquote, urlencode, urlsplit


ROOT = Path(__file__).resolve().parents[2]
CALLBACK = runpy.run_path(str(ROOT / "tests/moderation/callback_acceptance.py"))
INGRESS = runpy.run_path(str(ROOT / "tests/support/moderation_callback_ingress.py"))
SUBMISSION = runpy.run_path(str(ROOT / "tests/moderation/submission_acceptance.py"))
DATABASE, HTTP = CALLBACK["DATABASE"], CALLBACK["HTTP"]
VIDEO = SUBMISSION["VIDEO"]
REVIEW = "drivers:moderation-review"
JOB = CALLBACK["JOB"]
SCOPE = "moderation-callback-scope"
TENCENT_SEEDS = ("vm-local-test-seed-01", "vm-local-test-seed-02", "vm-local-test-seed-other")
ALIYUN_SEEDS = ("aliyun_video_seed_01", "aliyun_video_seed_02", "aliyun_video_seed_other")
ALIYUN_UIDS = ("1234500000000000", "9999900000000000")


def redis_fixture(stack, root, binary):
    topology = VIDEO["VIDEO"]["OBJECTS"]["TOPOLOGY"]
    if binary is None:
        _, url, version = stack.enter_context(topology["redis_backend"](True))
    else:
        binary = binary.resolve(strict=True)
        version = subprocess.check_output([str(binary), "--version"], text=True, timeout=10).strip()
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        log = stack.enter_context((root / "redis.log").open("wb"))
        process = subprocess.Popen(
            [str(binary), "--bind", "127.0.0.1", "--port", str(port),
             "--save", "", "--appendonly", "no", "--dir", str(root)],
            cwd=root, stdout=log, stderr=subprocess.STDOUT,
        )
        stack.callback(HTTP["stop"], process)
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline and process.poll() is None:
            try:
                with socket.create_connection(("127.0.0.1", port), timeout=1) as connection:
                    connection.sendall(b"*1\r\n$4\r\nPING\r\n")
                    with connection.makefile("rb") as response:
                        if response.readline() == b"+PONG\r\n":
                            break
            except OSError:
                time.sleep(.1)
        else:
            raise AssertionError("独立 Redis 夹具未就绪")
        url = f"redis://127.0.0.1:{port}"
    assert "v=8." in version, version
    print(version, flush=True)
    return topology["interruptible_backend"](stack, url)


def native_database_query(client, driver, url):
    endpoint = urlsplit(url)
    if endpoint.hostname not in {"127.0.0.1", "::1", "localhost"} or not endpoint.port:
        raise ValueError("原生 SQL 夹具只使用显式端口的隔离环回连接")
    executable = str(client.resolve(strict=True))
    host = endpoint.hostname
    user = unquote(endpoint.username or "")
    password = unquote(endpoint.password or "")
    database = unquote(endpoint.path.lstrip("/"))
    port = str(endpoint.port)
    if driver == "pgsql":
        config = parse_qs(endpoint.query)
        client_env = os.environ | {"PGPASSWORD": password, "PGSSLMODE": config.get("sslmode", ["prefer"])[0]}
        command = [executable, "-X", "--no-password", "-A", "-t", "-F", "\t",
                   "-h", host, "-p", port, "-U", user, "-d", database, "-c"]
    else:
        client_env = os.environ | {"MYSQL_PWD": password}
        command = [executable, "--no-defaults", "--protocol=TCP", "--host", host, "--port", port,
                   "--user", user, "--database", database, "--default-character-set=utf8mb4",
                   "--batch", "--raw", "--skip-column-names", "--execute"]

    def query(statement):
        result = subprocess.run([*command, statement], env=client_env, capture_output=True,
                                text=True, timeout=10)
        assert result.returncode == 0, result.stderr
        return result.stdout.strip()

    return query


def exercise(binary, driver, url, root, storage_env, storage, mode, *,
             test_late=False, test_purge=False, recovery=None, sql_client=None, auto_wake=False,
             interrupt_fragment=False, local_backoff=False, during_query=False):
    version, _, original, _ = VIDEO["versioned_clips"](root, storage)
    tencent, aliyun = mode == "tencent", mode == "aliyun"
    cloud = tencent or aliyun
    vendor = runpy.run_path(str(ROOT / f"tests/moderation/{mode}_video_acceptance.py")) if cloud else None
    supplier = http.server.ThreadingHTTPServer(
        ("127.0.0.1", 0), vendor["Supplier"] if cloud else SUBMISSION["PausedSupplier"])
    supplier.lock, supplier.mode = threading.Lock(), "accepted"
    supplier.expected_secret = VIDEO["SECRET"]
    supplier.gate, supplier.query_gate, supplier.query_mode = None, None, "finished"
    supplier.posted, supplier.queried, supplier.stops = [], [], []
    supplier.storage = urlsplit(storage_env["AWS_ENDPOINT"])
    if cloud:
        supplier.posted = supplier.submissions = []
        supplier.references, supplier.cancelled = set(), set()
        supplier.nonces = set()
        supplier.queries, supplier.cancellations, supplier.unexpected = [], [], []
        supplier.submit_mode = "accepted"
        callback_url = f"https://callback.example.test/api/drivers/moderation/{mode}-callback"
        seeds = TENCENT_SEEDS if tencent else ALIYUN_SEEDS
        supplier.expected_callback = (callback_url, seeds[1])
        task = vendor["TASK"]
    else:
        task = VIDEO["TASK"]

    def queried():
        if tencent:
            return [value for value, show in supplier.queries if show]
        return supplier.queries if aliyun else supplier.queried

    serving = threading.Thread(target=supplier.serve_forever, daemon=True)
    serving.start()
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    db_path = root / "association.sqlite"
    if driver == "sqlite":
        db_path.touch()
        os.environ["SMS_SQLITE_PATH"] = str(db_path)
    mount = root / "credentials"
    mount.mkdir(mode=0o700)
    credentials = [
        ("sight-callback.r1.json", {"signing_secret": CALLBACK["OLD"]}),
        ("sight-callback.r2.json", {"signing_secret": CALLBACK["CURRENT"]}),
        ("other-callback.r1.json", {"signing_secret": CALLBACK["OTHER"]}),
        ("sightengine.r1.json", {"api_user": "local-sightengine-account", "api_secret": VIDEO["SECRET"]}),
    ]
    protected = (*CALLBACK["SECRETS"], VIDEO["SECRET"])
    if tencent:
        identity = "fixture-tencent-id"
        tencent_secret, tencent_token = vendor["TC3"]["CREDENTIALS"][identity]
        for filename, seed in zip(("tencent-video.r1.json", "tencent-video.r2.json", "tencent-other.r1.json"),
                                  TENCENT_SEEDS, strict=True):
            credentials.append((filename, {"secret_id": identity, "secret_key": tencent_secret,
                                            "security_token": tencent_token, "video_callback_seed": seed}))
        protected += (*seeds, tencent_secret, tencent_token)
    if aliyun:
        identity, (secret, token) = next(iter(vendor["ALIYUN"]["CREDENTIALS"].items()))
        for filename, seed in zip(("aliyun-video.r1.json", "aliyun-video.r2.json", "aliyun-other.r1.json"),
                                  seeds, strict=True):
            credentials.append((filename, {"access_key_id": identity, "access_key_secret": secret,
                                            "security_token": token, "video_callback_seed": seed}))
        protected += (*seeds, secret, token)
    for filename, contents in credentials:
        descriptor = os.open(mount / filename, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o400)
        with os.fdopen(descriptor, "w") as file:
            json.dump(contents, file)
    endpoint = f"http://127.0.0.1:{supplier.server_port}"
    env = os.environ | storage_env | {
        "APP_BASE_PATH": str(root), "APP_ENV": "testing", "APP_DEBUG": "false",
        "APP_HOST": "127.0.0.1", "APP_PORT": str(port), "APP_SUPPORTED_LOCALES": "",
        "APP_KEY": "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "APP_CONFIG_CACHE": str(root / "config.json"), "APP_ROUTES_CACHE": str(root / "routes.json"),
        "CACHE_STORE": "file", "SESSION_DRIVER": "array", "APP_DISABLED_RUNNERS": "queue,schedule",
        "DRIVER_HTTP": "1", "DB_CONNECTION": driver, "QUEUE_CONNECTION": "database",
        "DB_DATABASE": str(db_path) if driver == "sqlite" else "acceptance_fixture",
        "MODERATION_CREDENTIAL_DIRECTORY": str(mount),
        "MODERATION_FIXTURE_SIGHTENGINE_VIDEO": endpoint, "MODERATION_FIXTURE_PIN_ENDPOINT": endpoint,
        "MODERATION_FIXTURE_SIGHTENGINE_VIDEO_TIMEOUT": "18000",
        "AWS_TEMPORARY_URL": VIDEO["ORIGIN"], "MODERATION_FIXTURE_IMAGE_ORIGIN": VIDEO["ORIGIN"],
        "MODERATION_FIXTURE_QUERY_INTERVAL": "300", "MODERATION_FIXTURE_RECOVERY_QUEUE": "database",
        "MODERATION_CALLBACK_FIXTURE_ASSOCIATE": "1",
    }
    if during_query:
        env["MODERATION_FIXTURE_QUERY_ATTEMPTS"] = "4"
    gate, redis_url = recovery or (None, None)
    if auto_wake:
        env["MODERATION_CALLBACK_FIXTURE_INBOX_SCOPE"] = SCOPE
    if redis_url:
        env |= {"REDIS_URL": redis_url, "MODERATION_CALLBACK_FIXTURE_QUEUE_RECOVERY": "1"}
    if cloud:
        env |= {
            f"MODERATION_FIXTURE_{mode.upper()}_VIDEO": endpoint,
            f"MODERATION_FIXTURE_{mode.upper()}_CALLBACK_URL": callback_url,
            "MODERATION_FIXTURE_DURABLE_VIDEO_PROFILE": f"{mode}-videos",
            f"MODERATION_CALLBACK_FIXTURE_{mode.upper()}": "1",
        }
    if url:
        env["DB_URL"] = url
    else:
        env.pop("DB_URL", None)

    def artisan(*tokens, successful=True):
        result = subprocess.run([str(binary), "artisan", *tokens], env=env,
                                capture_output=True, text=True, timeout=35)
        assert all(secret not in result.stdout + result.stderr for secret in protected)
        assert (result.returncode == 0) == successful, result.stdout + result.stderr
        return result.stdout

    def read(review):
        return json.loads(artisan(REVIEW, "find", "app", "tenant", review["id"]))

    recovery_command = ("webhook-client:recover", f"--scope={SCOPE}")

    def consume(queue=JOB):
        connection = "database"
        if gate is not None and queue == JOB:
            artisan(*recovery_command)
            connection = "redis"
        artisan("queue:work", connection, f"--queue={queue}", "--once")

    def assert_retained_intent(receipt):
        pending = sql(f"SELECT COUNT(*) FROM webhook_dispatch_intents WHERE call_id='{receipt}'")
        assert pending == "1"
        route = json.loads(sql(f"SELECT route FROM webhook_dispatch_intents WHERE call_id='{receipt}'"))
        assert (route["connection"], route["queue"], route["job"]) == ("redis", JOB, JOB)

    def resume_dispatch(receipt):
        # 独立队列恢复后，让本夹具中已取走的派发租约到期。
        sql(f"UPDATE webhook_dispatch_intents SET available_at=0 WHERE call_id='{receipt}'")
        assert "已派发 1 条" in artisan(*recovery_command)

    local_sql = native_database_query(sql_client, driver, url) if sql_client else None

    def sql(query):
        if local_sql is not None:
            return local_sql(query)
        if driver == "sqlite":
            with closing(sqlite3.connect(db_path)) as connection, connection:
                rows = connection.execute(query).fetchall()
                return "\n".join("\t".join("" if value is None else str(value) for value in row) for row in rows)
        return DATABASE["database_rows"](DATABASE["database_container"](), query).strip()

    def seed_unrelated_tasks(review):
        # 通过 Artisan 创建审核，再写入用于模拟碰撞的账号和远端任务号。
        assert review["profile"]["account"] == "original-account"
        unrelated = []
        for number in range(18):
            other = json.loads(artisan(
                REVIEW, "stage", "app", "tenant", f"other-task-{number}", version))
            profile = other["profile"]
            remote = task
            if number < 16:
                profile["account"] = "Original-account"
            elif number == 16:
                profile["driver"] = "other-provider"
            else:
                remote = task.swapcase()
                assert remote != task
            encoded = json.dumps(profile).replace("'", "''")
            remote = remote.replace("'", "''")
            sql(f"UPDATE moderation_reviews SET profile_revision = '{encoded}' "
                f"WHERE id = '{other['id']}'")
            sql(f"UPDATE moderation_checks SET submission = 'Submitted', remote_task_id = '{remote}' "
                f"WHERE id = '{other['check_id']}'")
            unrelated.append(other)
        return unrelated

    def callback(status, marker, *, other=False, previous=False, fault=None, policy="video_profile",
                 kind="VIDEO"):
        content_type = "application/json"
        if tencent:
            data = {"TaskId": task, "Type": kind, "Status": status, "BizType": policy,
                    "AudioText": marker, "Suggestion": "Pass"}
            body = json.dumps(data, indent=1).encode()
            seed = TENCENT_SEEDS[2 if other else 0 if previous else 1]
            signature = hashlib.sha256(seed.encode() + body).hexdigest()
            header = "X-Signature"
            path = "/api/drivers/moderation/tencent-callback"
        elif aliyun:
            content_type = "application/x-www-form-urlencoded; charset=UTF-8"
            # 按宽松解码结果签名，避免把普通验签失败误当成严格表单校验。
            if fault == "bad-escape":
                marker += "%ZZ"
            elif fault == "bad-utf8":
                marker += "\ufffd"
            content = json.dumps({"Data": {"TaskId": task, "RiskLevel": "none"},
                                  "Code": status, "Message": f"{marker} 字幕 + & /"},
                                 indent=1, ensure_ascii=False)
            seed = seeds[2 if other else 0 if previous else 1]
            uid = ALIYUN_UIDS[int(other)] if fault != "wrong-uid" else ALIYUN_UIDS[1]
            checksum = hashlib.sha256((uid + seed + content).encode()).hexdigest()
            params = [("content", content + (" " if fault == "changed" else ""))]
            if fault != "missing":
                params.append(("checksum", checksum))
                if fault == "duplicate":
                    params.append(("checksum", checksum))
            body = urlencode(params).encode()
            if fault == "bad-escape":
                assert b"%25ZZ" in body
                body = body.replace(b"%25ZZ", b"%ZZ")
            elif fault == "bad-utf8":
                assert b"%EF%BF%BD" in body
                body = body.replace(b"%EF%BF%BD", b"%FF")
            else:
                assert b"%2B" in body
            if fault == "wrong-type":
                content_type = "text/plain"
            path = "/api/drivers/moderation/aliyun-callback"
            header, signature = None, None
        else:
            body = json.dumps({"media": {"id": task}, "data": {"status": status}, "marker": marker}).encode()
            secret = CALLBACK["OTHER"] if other else CALLBACK["CURRENT"]
            signature = CALLBACK["callback_header"](body, secret)
            header = "Sightengine-Signature"
            path = "/api/drivers/moderation/callback"
        if fault == "changed" and not aliyun:
            body += b" "
        path += "-other" if other else ""
        connection = open_callback()
        try:
            connection.putrequest("POST", path)
            connection.putheader("Content-Type", content_type)
            if fault == "duplicate-content-type":
                connection.putheader("Content-Type", content_type)
            connection.putheader("Accept", "application/json")
            connection.putheader("Content-Length", str(len(body)))
            if header and fault != "missing":
                connection.putheader(header, signature)
                if fault == "duplicate":
                    connection.putheader(header, signature)
            connection.endheaders(body)
            response = connection.getresponse()
            answer = response.read()
            expected = 400 if fault == "bad-utf8" else 500 if fault else 200
            assert response.status == expected, (fault, expected, response.status, answer[:300])
            assert all(secret.encode() not in answer for secret in protected)
        finally:
            connection.close()

    def callback_during_query(review):
        submitted = json.loads(artisan(REVIEW, "submit", "app", "tenant", review["id"]))
        assert submitted["submission"]["task"] == task
        sql(f"UPDATE moderation_checks SET available_at = 1 WHERE id = '{review['check_id']}'")
        supplier.query_mode = "wait"
        with ThreadPoolExecutor(max_workers=1) as executor:
            reached, release = supplier.query_gate = (threading.Event(), threading.Event())
            querying = executor.submit(artisan, REVIEW, "query", "app", "tenant", review["id"])
            try:
                assert reached.wait(8), "供应商未收到查单请求"
                callback("finished", "during-query")
                receipt = sql("SELECT id FROM webhook_calls WHERE processed_at IS NULL")
                assert len(receipt) == 36
                consume()
                current = read(review)
                assert current["callback_receipt"] == receipt and current["query_attempts"] == 1
                assert not querying.done(), "查单在回调关联前已结束"
            finally:
                release.set()
            querying.result(20)
            supplier.query_gate = None

        # 不再修改 available_at，调度器必须能立即发现查单期间到达的通知。
        assert queried() == [task]
        artisan("schedule:run")
        assert sql("SELECT COUNT(*) FROM jobs WHERE queue = 'moderation-recovery'") == "1"
        consume("moderation-recovery")
        waiting = read(review)
        assert waiting["state"] == "Running" and waiting["query_attempts"] == 2
        assert waiting["callback_receipt"] == receipt and waiting["query_failure"] is None
        assert queried() == [task, task]
        callback("finished", "already-consumed")
        consume()
        assert read(review)["next_query_at"] == waiting["next_query_at"]
        artisan("schedule:run")
        assert sql("SELECT COUNT(*) FROM jobs WHERE queue = 'moderation-recovery'") == "0"
        assert sql("SELECT COUNT(*) FROM failed_jobs") == "0"

        # 供应商已收到请求后替换任务号，旧响应不得推进审核版本或清除新任务的租约。
        sql(f"UPDATE moderation_checks SET available_at = 1 WHERE id = '{review['check_id']}'")
        with ThreadPoolExecutor(max_workers=1) as executor:
            reached, release = supplier.query_gate = (threading.Event(), threading.Event())
            querying = executor.submit(artisan, REVIEW, "query", "app", "tenant", review["id"], successful=False)
            try:
                assert reached.wait(8), "供应商未收到替换前的查单请求"
                sql(f"UPDATE moderation_checks SET remote_task_id = 'replacement-task' WHERE id = '{review['check_id']}'")
                snapshot = (f"SELECT r.version, r.state, c.remote_task_id, c.query_lease_until "
                            f"FROM moderation_reviews r JOIN moderation_checks c ON r.id = c.review_id "
                            f"WHERE c.id = '{review['check_id']}'")
                before = sql(snapshot)
                assert "replacement-task" in before
            finally:
                release.set()
            querying.result(20)
            supplier.query_gate = None
            assert sql(snapshot) == before

    def late_callback(review):
        submitted = json.loads(artisan(REVIEW, "submit", "app", "tenant", review["id"]))
        assert submitted["submission"]["task"] == task
        cancelled = json.loads(artisan(REVIEW, "cancel", "app", "tenant", review["id"]))
        assert cancelled["state"] == "Cancelled" and cancelled["provider_cancellation"] == "acknowledged"
        callback("finished", "late-invalid-signature", fault="changed")
        assert sql("SELECT COUNT(*) FROM moderation_late_notices") == "0"
        callback("finished", "late-first")
        receipt = sql("SELECT id FROM webhook_calls WHERE processed_at IS NULL")
        assert len(receipt) == 36
        consume()
        notices = json.loads(artisan(REVIEW, "late-notices", "app", "tenant", review["id"]))
        assert len(notices) == 1 and notices[0]["kind"] == "signed_callback"
        assert notices[0]["state"] == "Cancelled" and notices[0]["receipt_id"] == receipt
        callback("finished", "late-second")
        consume()
        assert json.loads(artisan(REVIEW, "late-notices", "app", "tenant", review["id"])) == notices
        assert json.loads(artisan(REVIEW, "late-notices", "App", "tenant", review["id"])) == []
        assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL") == "2"
        assert sql("SELECT COUNT(*) FROM moderation_late_notices") == "1"
        assert read(review) == cancelled and not queried()
        artisan("schedule:run")
        assert sql("SELECT COUNT(*) FROM jobs") == "0"

    def purge_callback(review):
        artisan(REVIEW, "purge-review", "app", "tenant", review["id"], successful=False)
        submitted = json.loads(artisan(REVIEW, "submit", "app", "tenant", review["id"]))
        assert submitted["submission"]["task"] == task
        artisan(REVIEW, "withdraw-revision", "app", "tenant", "影片/1", "content-v1")
        artisan(REVIEW, "purge-review", "app", "tenant", review["id"], successful=False)
        sql("UPDATE moderation_checks SET available_at = 1 "
            f"WHERE id = '{review['check_id']}'")
        assert json.loads(artisan("moderation:recover", "app", "tenant",
                                  "--queue=moderation-recovery", "--limit=1")) == {"dispatched": 1}
        cancelled = json.loads(artisan(REVIEW, "cancel", "app", "tenant", review["id"]))
        assert cancelled["state"] == "Cancelled" and cancelled["provider_cancellation"] == "acknowledged"
        callback("finished", "before-purge")
        consume()
        assert sql("SELECT COUNT(*) FROM moderation_late_notices") == "1"
        assert json.loads(artisan(REVIEW, "purge-review", "app", "Tenant", review["id"])) == {"deleted": 0}
        assert json.loads(artisan(REVIEW, "purge-review", "app", "tenant", review["id"])) == {"deleted": 1}
        assert json.loads(artisan(REVIEW, "purge-review", "app", "tenant", review["id"])) == {"deleted": 0}
        assert json.loads(artisan(REVIEW, "find", "app", "tenant", review["id"])) is None
        artisan(REVIEW, "stage", "app", "tenant", "early-callback", version, successful=False)
        assert sql("SELECT COUNT(*) FROM moderation_late_notices") == "0"
        assert sql("SELECT COUNT(*) FROM moderation_checks") == sql("SELECT COUNT(*) FROM moderation_reviews") == "0"
        id_digest, scope = sql("SELECT id, scope_key FROM moderation_video_tombstones").split()
        assert len(id_digest) == len(scope) == 64 and task not in id_digest
        artisan("migrate:rollback", "--force",
                "--path=vendor/openrust-content-moderation/database/migrations/"
                "2026_11_26_000018_create_moderation_video_tombstones_table.rs", successful=False)

        consume("moderation-recovery")
        callback("finished", "after-purge-first")
        consume()
        callback("finished", "after-purge-again")
        consume()
        assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL") == "3"
        assert sql("SELECT COUNT(*) FROM moderation_reviews") == "0" and not queried()

        other = json.loads(artisan(REVIEW, "stage", "app", "Tenant", "other-scope", version))
        artisan(REVIEW, "submit", "app", "Tenant", other["id"])
        artisan(REVIEW, "withdraw-revision", "app", "Tenant", "影片/1", "content-v1")
        artisan(REVIEW, "cancel", "app", "Tenant", other["id"])
        assert json.loads(artisan(REVIEW, "purge-review", "app", "Tenant", other["id"])) == {"deleted": 1}
        assert sql("SELECT COUNT(*) FROM moderation_video_tombstones") == "2"
        artisan("moderation:prune-tombstones", "app", "tenant", "--limit=0", successful=False)
        assert json.loads(artisan("moderation:prune-tombstones", "app", "tenant")) == {"deleted": 0}

        sql(f"UPDATE moderation_video_tombstones SET expires_at = 1 WHERE scope_key = '{scope}'")
        sql("INSERT INTO moderation_video_tombstones (id, scope_key, expires_at) "
            f"VALUES ('{'f' * 64}', '{scope}', 2)")
        assert json.loads(artisan("moderation:prune-tombstones", "app", "tenant", "--limit=1")) == {"deleted": 1}
        assert json.loads(artisan("moderation:prune-tombstones", "app", "tenant")) == {"deleted": 1}
        assert sql("SELECT COUNT(*) FROM moderation_video_tombstones") == "1"
        callback("finished", "after-prune")
        consume()
        assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processing_next_at IS NOT NULL") == "1"
        assert sql("SELECT COUNT(*) FROM moderation_reviews") == "0" and not queried()
        assert sql("SELECT COUNT(*) FROM failed_jobs") == "0"
        artisan(REVIEW, "stage", "app", "tenant", "unrelated-new-intent", version, successful=False)

    try:
        artisan("migrate", "--force")
        artisan("config:cache")
        artisan("route:cache")
        assert all(secret not in (root / "config.json").read_text() for secret in protected)
        finish = "FINISH" if tencent else "200" if aliyun else "finished"
        early = json.loads(artisan(REVIEW, "stage", "app", "tenant", "early-callback", version))
        with (root / "http.log").open("w+") as log, INGRESS["callback_ingress"](root, port) as open_callback:
            app = HTTP["serve"](binary, env, log)
            try:
                if during_query:
                    callback_during_query(early)
                    return
                if test_late:
                    late_callback(early)
                    return
                if test_purge:
                    purge_callback(early)
                    return
                with ThreadPoolExecutor(max_workers=1) as executor:
                    reached, release = supplier.gate = (threading.Event(), threading.Event())
                    submission = executor.submit(artisan, REVIEW, "submit", "app", "tenant", early["id"])
                    try:
                        if not reached.wait(8):
                            result = json.loads(submission.result()) if submission.done() else {}
                            state = result.get("submission", {}).get("state", "仍在提交")
                            reason = result.get("submission", {}).get("reason", "无")
                            raise AssertionError(f"供应商未收到原素材，提交状态 {state}，原因 {reason}")
                        if cloud:
                            defects = ("changed", "missing", "duplicate")
                            if aliyun:
                                defects += ("wrong-uid", "wrong-type", "duplicate-content-type",
                                            "bad-escape", "bad-utf8")
                            for defect in defects:
                                callback(finish, "tampered", fault=defect)
                            assert sql("SELECT COUNT(*) FROM webhook_calls") == "0"
                            callback("RUNNING" if tencent else 280, "fragment")
                            if interrupt_fragment:
                                fragment = sql("SELECT id FROM webhook_calls WHERE processed_at IS NULL")
                                assert fragment
                                assert_retained_intent(fragment)
                                with gate.interrupted():
                                    failed = artisan(*recovery_command, successful=False)
                                    assert "1 条待重试" in failed and "重放授权 0，路由解码 0，队列派发 1" in failed
                                assert_retained_intent(fragment)
                                assert "可派发 0 条" in artisan(*recovery_command, "--pretend")
                                resume_dispatch(fragment)
                            consume()
                            assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL") == "1"
                            assert queried() == [] and read(early)["callback_receipt"] is None
                        with gate.interrupted() if gate is not None else nullcontext():
                            callback(finish, "early", previous=cloud)
                            receipt = sql("SELECT id FROM webhook_calls WHERE processed_at IS NULL")
                            assert receipt and read(early)["callback_receipt"] is None
                            if gate is not None:
                                assert_retained_intent(receipt)
                                assert "可派发 1 条" in artisan(*recovery_command, "--pretend")
                                assert "1 条待重试" in artisan(*recovery_command, successful=False)
                                assert_retained_intent(receipt)
                        if gate is not None:
                            resume_dispatch(receipt)
                        consume()
                        assert sql("SELECT processing_deferrals FROM webhook_calls WHERE processed_at IS NULL") == "1"
                        assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processing_next_at IS NOT NULL") == "1"
                        assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL") == str(int(cloud))
                        callback(finish, "early", previous=aliyun)
                        assert sql("SELECT COUNT(*) FROM webhook_calls") == str(1 + int(cloud))
                        key = sql(f"SELECT processing_deferred_key FROM webhook_calls WHERE id = '{receipt}'")
                        assert len(key) == 64 and key.isascii() and task not in key
                        scheduled = int(sql(f"SELECT processing_next_at FROM webhook_calls WHERE id = '{receipt}'"))
                    finally:
                        with gate.interrupted() if gate is not None and auto_wake else nullcontext():
                            release.set()
                            accepted = json.loads(submission.result(20))
                    supplier.gate = None
                assert accepted["submission"]["task"] == task and accepted["callback_receipt"] is None
                assert not queried()

                held = None
                if not cloud:
                    sql("UPDATE moderation_checks SET available_at = 1 "
                        f"WHERE id = '{early['check_id']}'")
                    supplier.query_mode = "quota"
                    supplier.retry_after_headers = () if local_backoff else ("240",)
                    held = json.loads(artisan(REVIEW, "query", "app", "tenant", early["id"]))
                    assert held["query_attempts"] == 1 and held["query_failure"] == "throttled"
                    assert held["callback_receipt"] is None and queried() == [task]
                    if local_backoff:
                        assert sql("SELECT COUNT(*) FROM moderation_checks "
                                   f"WHERE id = '{early['check_id']}' AND provider_retry_at IS NULL") == "1"
                        # 延长本地退避窗口，避免慢速 Worker 在断言前自然到期。
                        sql("UPDATE moderation_checks SET available_at = available_at + 120 "
                            f"WHERE id = '{early['check_id']}'")
                        held = read(early)
                    supplier.query_mode = "finished"
                    supplier.retry_after_headers = ()
                early_lookups = [] if cloud else [task]
                unrelated = seed_unrelated_tasks(accepted)

                with gate.interrupted() if gate is not None else nullcontext():
                    if auto_wake:
                        assert int(sql(f"SELECT processing_next_at FROM webhook_calls WHERE id = '{receipt}'")) < scheduled
                    else:
                        assert artisan("drivers:moderation-wake-callback", receipt).strip() == "true"
                    assert artisan("drivers:moderation-wake-callback", receipt).strip() == "false"
                    if gate is not None:
                        assert_retained_intent(receipt)
                        assert "1 条待重试" in artisan(*recovery_command, successful=False)
                        assert_retained_intent(receipt)
                        assert read(early)["callback_receipt"] is None
                if gate is not None:
                    resume_dispatch(receipt)
                consume()
                associated = read(early)
                assert associated["callback_receipt"] == receipt
                check_ids = ",".join(f"'{other['check_id']}'" for other in unrelated)
                review_ids = ",".join(f"'{other['id']}'" for other in unrelated)
                assert sql(f"SELECT COUNT(*) FROM moderation_checks WHERE id IN ({check_ids}) "
                           "AND confirmation_callback_id IS NULL") == str(len(unrelated))
                sql(f"DELETE FROM moderation_checks WHERE id IN ({check_ids})")
                sql(f"DELETE FROM moderation_reviews WHERE id IN ({review_ids})")
                if held is None:
                    assert associated["next_query_at"] < accepted["next_query_at"]
                else:
                    assert associated["next_query_at"] == held["next_query_at"]
                    artisan("schedule:run")
                    assert sql("SELECT COUNT(*) FROM jobs WHERE queue = 'moderation-recovery'") == "0"
                assert associated["query_attempts"] == len(early_lookups) and associated["decision"] is None
                assert sql("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL") == str(1 + int(cloud))
                # 即使队列仍保留旧的延时副本，重复消费也不会再次关联或查单。
                sql(f"UPDATE jobs SET available_at = 1 WHERE queue = '{JOB}'")
                if sql(f"SELECT COUNT(*) FROM jobs WHERE queue = '{JOB}'") != "0":
                    consume()
                assert read(early) == associated and queried() == early_lookups
                if aliyun:
                    callback(finish, "early")
                    consume()
                    assert read(early) == associated and queried() == early_lookups
                if held is not None:
                    sql("UPDATE moderation_checks SET available_at = 1, provider_retry_at = 1 "
                        f"WHERE id = '{early['check_id']}'")
                artisan("schedule:run")
                consume("moderation-recovery")
                checked = read(early)
                assert checked["query_attempts"] == len(early_lookups) + 1
                assert checked["query_failure"] == "incomplete_coverage"
                assert checked["decision"] is None and checked["callback_receipt"] == receipt
                assert queried() == early_lookups + [task]

                callback(finish, "late")
                consume()
                assert read(early) == checked
                callback(finish, "other", other=True)
                consume()
                assert read(early) == checked
                assert queried() == early_lookups + [task]
                if tencent:
                    callback(finish, "policy", policy="different_policy")
                    consume()
                    callback(finish, "live", kind="LIVE_VIDEO")
                    consume()
                    assert read(early) == checked and queried() == early_lookups + [task]
                if aliyun:
                    callback(599, "unsupported-status")
                    consume()
                    assert read(early) == checked and queried() == early_lookups + [task]

                duplicate = json.loads(artisan(REVIEW, "stage", "app", "tenant", "ambiguous-task", version))
                accepted_duplicate = json.loads(artisan(REVIEW, "submit", "app", "tenant", duplicate["id"]))
                submission = accepted_duplicate["submission"]
                assert submission.get("task") == task, (driver, mode, submission)
                callback(finish, "ambiguous")
                consume()
                assert read(duplicate)["callback_receipt"] is None and queried() == early_lookups + [task]
            finally:
                HTTP["stop"](app)
        assert supplier.posted == [(version, original), (version, original)]
        assert sql("SELECT COUNT(*) FROM failed_jobs") == str(4 if tencent else 3 if aliyun else 2)
        assert sql("SELECT COUNT(*) FROM jobs") == "0"
    finally:
        supplier.shutdown()
        supplier.server_close()
        serving.join(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--auto-wake", action="store_true", help="从提交结果落库自动定位并唤醒延期记录")
    parser.add_argument("--local-backoff", action="store_true", help="验证无 Retry-After 时的本地查单退避")
    parser.add_argument("--during-query", action="store_true", help="验证查单期间的签名回调只提前一次轮询")
    parser.add_argument("--redis-recovery", action="store_true", help="验证独立 Redis 队列与回调补派")
    parser.add_argument("--interrupt-fragment", action="store_true", help="在进度通知首次补派时断开 Redis")
    parser.add_argument("--redis-server", type=Path, help="可选的本机 Redis 8 夹具程序")
    parser.add_argument("--sql-client", type=Path, help="可选的环回数据库 psql 或 mysql 客户端")
    args = parser.parse_args()
    driver, url = DATABASE["database_settings"]()
    if args.sql_client and driver == "sqlite":
        parser.error("SQLite 夹具直接读取本地文件")
    mode = os.environ.get("MODERATION_TEST_CALLBACK_PROVIDER", "sightengine")
    if mode not in {"sightengine", "tencent", "aliyun"}:
        parser.error("未知的回调供应商")
    test_late = os.environ.get("MODERATION_TEST_LATE_CALLBACK") == "1"
    test_purge = os.environ.get("MODERATION_TEST_PURGE_CALLBACK") == "1"
    if args.during_query and (mode != "sightengine" or test_late or test_purge
                              or args.local_backoff or args.redis_recovery or args.auto_wake):
        parser.error("--during-query 仅用于独立的 Sightengine 数据库队列场景")
    if args.local_backoff and (mode != "sightengine" or test_late or test_purge):
        parser.error("--local-backoff 仅用于 Sightengine 的提前回调关联场景")
    if args.redis_server and not args.redis_recovery:
        parser.error("--redis-server 用于 --redis-recovery")
    if args.interrupt_fragment and (not args.redis_recovery or mode == "sightengine"):
        parser.error("--interrupt-fragment 仅用于腾讯云或阿里云的 --redis-recovery")
    if args.redis_recovery and (test_late or test_purge):
        parser.error("独立队列夹具使用提前回调和关联场景")
    if ((test_late or test_purge) and mode != "sightengine") or (test_late and test_purge):
        parser.error("迟到或清理回调夹具单独使用 Sightengine")
    with ExitStack() as stack:
        root = Path(stack.enter_context(tempfile.TemporaryDirectory(
            dir=CALLBACK["scratch_directory"](), prefix="moderation-callback-association-")))
        env, storage = stack.enter_context(VIDEO["VIDEO"]["OBJECTS"]["TOPOLOGY"]["object_storage"](True))
        recovery = redis_fixture(stack, root, args.redis_server) if args.redis_recovery else None
        exercise(args.binary.resolve(), driver, url, root, env, storage, mode,
                 test_late=test_late, test_purge=test_purge, recovery=recovery,
                 sql_client=args.sql_client, auto_wake=args.auto_wake,
                 interrupt_fragment=args.interrupt_fragment, local_backoff=args.local_backoff,
                 during_query=args.during_query)
    provider = {"tencent": "腾讯云", "aliyun": "阿里云", "sightengine": "Sightengine"}[mode]
    if args.during_query:
        print(f"{driver}: {provider} 查单期间回调只提前一次轮询及重复通知隔离通过")
    elif args.redis_recovery:
        print(f"{driver}: {provider} 签名接收、Redis 断连、延期唤醒、补派和原任务查单通过")
    elif test_purge:
        print(f"{driver}: {provider} 实际 HTTP、Artisan、Worker 删除、回调墓碑、到期清理及陈旧任务隔离通过")
    elif test_late:
        print(f"{driver}: {provider} 实际 HTTP、Artisan、Worker 迟到签名回调、诊断去重与终态隔离通过")
    else:
        print(f"{driver}: {provider} 实际 HTTP、Artisan、Worker 提前回调、延期唤醒、范围、查单与覆盖通过")
