from pathlib import Path
from contextlib import AsyncExitStack, ExitStack
import asyncio
import hashlib
import hmac
import json
import os
import runpy
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

from websockets.asyncio.client import connect

binary = Path(os.environ.get("REVERB_TEST_BINARY", "target/debug/main")).resolve()


def socket_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


async def wait_port(port, server):
    for _ in range(200):
        if server.poll() is not None:
            raise RuntimeError(server.communicate())
        try:
            _, writer = await asyncio.open_connection("127.0.0.1", port)
        except OSError:
            await asyncio.sleep(0.025)
        else:
            writer.close()
            await writer.wait_closed()
            return
    raise RuntimeError("listener did not start")


def command(env, *arguments):
    return subprocess.run([binary, "artisan", *arguments], env=env, capture_output=True, text=True, timeout=10)


def verify_scaling_selection(base):
    key = "reverb.servers.reverb.scaling.enabled"
    env = {name: value for name, value in os.environ.items()
           if name not in {"REDIS_URL", "REDIS_HOST", "REVERB_SCALING_ENABLED"}}
    env.update(APP_BASE_PATH=str(base))
    for values, expected in [
        ({}, "false"),
        ({"REDIS_URL": "", "REDIS_HOST": "(null)"}, "false"),
        ({"REDIS_URL": "redis://127.0.0.1:6379/0"}, "true"),
        ({"REDIS_HOST": "127.0.0.1"}, "true"),
        ({"REDIS_HOST": "127.0.0.1", "REVERB_SCALING_ENABLED": "false"}, "false"),
        ({"REVERB_SCALING_ENABLED": "true"}, "true"),
    ]:
        result = command(dict(env, **values), "config:show", key)
        assert result.returncode == 0, result.stderr
        assert result.stdout.split()[-1] == expected, result.stdout


async def verify(base):
    http, reverb, standalone = [socket_port() for _ in range(3)]
    env = dict(os.environ, APP_BASE_PATH=str(base), APP_HOST="127.0.0.1",
               APP_PORT=str(http), CACHE_STORE="file", REVERB_ENABLED="true",
               APP_DISABLED_RUNNERS="queue",
               REVERB_SERVER_HOST="127.0.0.1", REVERB_SERVER_PORT=str(reverb),
               REVERB_APP_KEY="probe", REVERB_APP_SECRET="probe-secret", REVERB_APP_ID="42",
               REVERB_HOST="configured-reverb.example.test")
    with subprocess.Popen([binary], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as server:
        try:
            await wait_port(http, server)
            await wait_port(reverb, server)
            with urllib.request.urlopen(f"http://127.0.0.1:{http}/up", timeout=3) as health:
                assert health.status == 200
            async with connect(f"ws://127.0.0.1:{reverb}/app/probe") as ws:
                assert json.loads(await ws.recv())["event"] == "pusher:connection_established"
                assert command(env, "inspire").returncode == 0
                conflict = command(dict(env, APP_PORT=str(socket_port())), "reverb:start")
                assert conflict.returncode != 0 and "Cannot bind Reverb listener" in conflict.stderr
                embedded_conflict = subprocess.run([binary], env=dict(env, APP_PORT=str(socket_port())), capture_output=True, text=True, timeout=5)
                assert embedded_conflict.returncode != 0 and "Cannot bind Reverb listener" in embedded_conflict.stderr
                server.terminate()
                await asyncio.wait_for(ws.wait_closed(), 5)
        finally:
            if server.poll() is None:
                server.terminate()
            assert server.wait(timeout=5) == 0, server.communicate()
        out, err = server.communicate()
    assert b"(configured-reverb.example.test)" in out, out
    assert b"[reverb]" not in err, err

    env["REVERB_MODE"] = "standalone"
    help_output = command(env, "help", "reverb:start")
    assert help_output.returncode == 0 and "--hostname" in help_output.stdout and "--debug" in help_output.stdout
    with subprocess.Popen(
        [binary, "artisan", "reverb:start", f"--port={standalone}", "--path=/socket",
         "--hostname=edge-reverb.example.test", "--debug"],
        env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    ) as server:
        try:
            await wait_port(standalone, server)
            with urllib.request.urlopen(f"http://127.0.0.1:{standalone}/socket/up", timeout=3) as health:
                assert json.load(health) == {"health": "OK"}
            async with connect(f"ws://127.0.0.1:{standalone}/socket/app/probe") as ws:
                _, greeting = await frame(ws, "pusher:connection_established")
                await ws.send(json.dumps({"event": "pusher:ping"}))
                await frame(ws, "pusher:pong")
                await ws.send(json.dumps({"event": "pusher:subscribe", "data": {"channel": "probe-debug"}}))
                await frame(ws, "pusher_internal:subscription_succeeded")
                assert signed_api(standalone, "/apps/42/events", {
                    "channel": "probe-debug", "name": "debug-event", "data": '"probe-opaque-value"',
                }, server_prefix="/socket") == {}
                assert (await frame(ws, "debug-event"))[1] == "probe-opaque-value"
                user = "probe-user-id-canary"
                channel = await sign_in(ws, greeting["socket_id"], user)
                assert signed_api(standalone, "/apps/42/events", {
                    "channel": channel, "name": "debug-user-event", "data": '"probe-user-data"',
                }, server_prefix="/socket") == {}
                assert (await frame(ws, "debug-user-event"))[1] == "probe-user-data"
                skipped = command(env, "reload", "--except=queue,schedule,reverb:restart")
                assert skipped.returncode == 0 and "reverb ... " not in skipped.stdout, skipped
                assert server.poll() is None
                result = command(env, "reload", "--except=queue,schedule")
                assert result.returncode == 0 and "reverb ... DONE" in result.stdout, result
                await asyncio.wait_for(ws.wait_closed(), 5)
            assert server.wait(timeout=5) == 0, server.communicate()
        finally:
            if server.poll() is None:
                server.terminate()
                server.wait(timeout=5)
        out, err = server.communicate()
    assert f"ws://127.0.0.1:{standalone}/socket (edge-reverb.example.test)".encode() in out, out
    assert b"[reverb] connected" in err and b'event="pusher:ping"' in err and b'event="pusher:pong"' in err, err
    assert b'[reverb] publishing' in err and b'event="debug-event"' in err, err
    assert b"configured-reverb.example.test" not in out
    assert b"probe-secret" not in err and b"probe-opaque-value" not in err
    assert b"#server-to-user-[redacted]" in err
    assert b"probe-user-id-canary" not in err and b"probe-user-data" not in err
    print("Embedded HTTP and WebSocket, Artisan help, hostname overrides, debug opt-in and restart passed")


def signed_api(port, path, payload=None, *, server_prefix="", **parameters):
    method = "POST" if payload is not None else "GET"
    body = json.dumps(payload, separators=(",", ":")).encode() if payload is not None else None
    query = {"auth_key": "probe", "auth_timestamp": str(int(time.time())), "auth_version": "1.0", **parameters}
    if body is not None:
        query["body_md5"] = hashlib.md5(body).hexdigest()
    signing = f"{method}\n{path}\n" + "&".join(f"{key}={value}" for key, value in sorted(query.items()))
    query["auth_signature"] = hmac.new(b"probe-secret", signing.encode(), hashlib.sha256).hexdigest()
    url = f"http://127.0.0.1:{port}{server_prefix}{path}?{urllib.parse.urlencode(query)}"
    with urllib.request.urlopen(urllib.request.Request(url, data=body), timeout=5) as response:
        return json.load(response)


async def verify_redis(base, redis_url):
    ports = [socket_port() for _ in range(2)]
    env = dict(os.environ, APP_BASE_PATH=str(base), CACHE_STORE="file",
               REVERB_SERVER_HOST="127.0.0.1", REVERB_APP_KEY="probe",
               REVERB_APP_SECRET="probe-secret", REVERB_APP_ID="42",
               REVERB_SCALING_CHANNEL=f"reverb-acceptance-{uuid.uuid4().hex}",
               REDIS_URL=redis_url, REDIS_TIMEOUT="3")
    env.pop("REVERB_SCALING_ENABLED", None)
    processes = [
        subprocess.Popen([binary, "artisan", "reverb:start", f"--port={port}"], env=env,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        for port in ports
    ]
    try:
        for port, process in zip(ports, processes, strict=True):
            await wait_port(port, process)
        async with (
            connect(f"ws://127.0.0.1:{ports[0]}/app/probe") as first,
            connect(f"ws://127.0.0.1:{ports[1]}/app/probe") as second,
        ):
            socket_ids = []
            cache = "cache-probe"
            room = "presence-probe"
            for peer in [first, second]:
                hello = json.loads(await asyncio.wait_for(peer.recv(), 3))
                socket_ids.append(json.loads(hello["data"])["socket_id"])
                await subscribe(peer, socket_ids[-1], cache, "probe")
                miss = json.loads(await asyncio.wait_for(peer.recv(), 3))
                assert miss == {"event": "pusher:cache_miss", "channel": cache}
                await subscribe(peer, socket_ids[-1], room, "probe", "007")
            for port in ports:
                assert signed_api(port, "/apps/42/connections") == {"connections": 2}
                assert signed_api(port, f"/apps/42/channels/{room}", info="user_count") == {
                    "occupied": True, "user_count": 1}
                assert signed_api(port, f"/apps/42/channels/{room}/users") == {"users": [{"id": "007"}]}
            published = signed_api(ports[0], "/apps/42/events", {
                "name": "distributed", "data": "{}", "channels": [cache],
                "socket_id": socket_ids[0], "info": "subscription_count"})
            assert published == {"channels": {cache: {"subscription_count": 2}}}
            await frame(second, "distributed")
            await quiet(first, second)

            response = signed_api(ports[1], "/apps/42/batch_events", {"batch": [
                {"name": "first", "data": "{}", "channel": cache, "socket_id": socket_ids[1]},
                {"name": "last", "data": "{\"version\":2}", "channel": cache, "info": "subscription_count"},
            ]})
            assert response == {"batch": [{}, {"subscription_count": 2}]}, response
            await frame(first, "first")
            assert (await frame(first, "last"))[1] == {"version": 2}
            assert (await frame(second, "last"))[1] == {"version": 2}
            async with connect(f"ws://127.0.0.1:{ports[0]}/app/probe") as newcomer:
                _, hello = await frame(newcomer, "pusher:connection_established")
                await subscribe(newcomer, hello["socket_id"], cache, "probe")
                assert (await frame(newcomer, "last"))[1] == {"version": 2}
            user_channel = await sign_in(second, socket_ids[1], "007")
            await first.send(json.dumps({"event": "pusher:subscribe", "data": {"channel": user_channel}}))
            assert (await frame(first, "pusher:error"))[1]["code"] == 4009
            assert signed_api(ports[0], "/apps/42/events", {
                "channel": user_channel, "name": "user-probe", "data": '{"sequence":1}',
            }) == {}
            assert (await frame(second, "user-probe"))[1] == {"sequence": 1}
            await quiet(first, second)
            await second.close()
            async with connect(f"ws://127.0.0.1:{ports[0]}/app/probe") as replacement:
                _, hello = await frame(replacement, "pusher:connection_established")
                assert hello["socket_id"] != socket_ids[1]
                await sign_in(replacement, hello["socket_id"], "007")
                assert signed_api(ports[1], "/apps/42/events", {
                    "channel": user_channel, "name": "user-probe", "data": '{"sequence":2}',
                }) == {}
                assert (await frame(replacement, "user-probe"))[1] == {"sequence": 2}
                await quiet(first, replacement)
    finally:
        for process in processes:
            if process.poll() is None:
                process.terminate()
            assert process.wait(timeout=5) == 0, process.communicate()
    print("Two Artisan Redis nodes passed signed delivery, metrics, presence, cache and user sign-in after reconnect to another node")


async def frame(peer, event, timeout=3):
    message = json.loads(await asyncio.wait_for(peer.recv(), timeout))
    assert message["event"] == event, message
    return message, json.loads(message["data"])


async def quiet(*peers):
    async def check(peer):
        try:
            message = await asyncio.wait_for(peer.recv(), 0.2)
        except TimeoutError:
            return
        raise AssertionError(f"Unexpected frame: {message}")

    await asyncio.gather(*(check(peer) for peer in peers))


async def open_peer(stack, port, key):
    peer = await stack.enter_async_context(connect(f"ws://127.0.0.1:{port}/app/{key}"))
    _, greeting = await frame(peer, "pusher:connection_established")
    return peer, greeting["socket_id"]


def signed_sign_in(socket_id, user_id):
    user_data = json.dumps({"id": user_id})
    signed = f"{socket_id}::user::{user_data}"
    signature = hmac.new(b"probe-secret", signed.encode(), hashlib.sha256).hexdigest()
    return {"event": "pusher:signin", "data": {
        "auth": f"probe:{signature}", "user_data": user_data,
    }}


async def sign_in(peer, socket_id, user_id):
    message = signed_sign_in(socket_id, user_id)
    await peer.send(json.dumps(message))
    assert (await frame(peer, "pusher:signin_success"))[1]["user_data"] == message["data"]["user_data"]
    channel = f"#server-to-user-{user_id}"
    await peer.send(json.dumps({"event": "pusher:subscribe", "data": {"channel": channel}}))
    assert (await frame(peer, "pusher_internal:subscription_succeeded"))[0]["channel"] == channel
    return channel


async def verify_redis_user_partition(base, redis_url):
    support = Path(__file__).resolve().parents[1] / "support/backend_gate.py"
    interruptible_backend = runpy.run_path(str(support))["interruptible_backend"]
    ports = [socket_port() for _ in range(2)]
    common = dict(os.environ, CACHE_STORE="file", REVERB_SERVER_HOST="127.0.0.1",
                  REVERB_APP_KEY="probe", REVERB_APP_SECRET="probe-secret", REVERB_APP_ID="42",
                  REVERB_SCALING_ENABLED="true", REVERB_SCALING_CHANNEL=f"accept-{uuid.uuid4().hex}",
                  REDIS_TIMEOUT="2")
    processes = []

    async def observe_partition(port, disconnected):
        deadline = asyncio.get_running_loop().time() + 12
        while asyncio.get_running_loop().time() < deadline:
            try:
                metrics = await asyncio.to_thread(signed_api, port, "/apps/42/connections")
            except urllib.error.HTTPError as error:
                assert error.code == 503, error
                if disconnected:
                    return
            else:
                if not disconnected and metrics == {"connections": 3}:
                    return
            await asyncio.sleep(.2)
        raise AssertionError("Redis 订阅状态与预期的网络分区不符")

    async def publish(port, channel, event):
        return await asyncio.to_thread(signed_api, port, "/apps/42/events", {
            "channel": channel, "name": event, "data": '{"source":"fixture"}',
        })

    with ExitStack() as resources:
        gate, isolated_url = interruptible_backend(resources, redis_url)
        try:
            for index, (port, url) in enumerate(zip(ports, (isolated_url, redis_url), strict=True)):
                root = base / f"user-partition-{index}"
                root.mkdir()
                env = dict(common, APP_BASE_PATH=str(root), REDIS_URL=url)
                log = resources.enter_context((root / "reverb.log").open("w"))
                process = subprocess.Popen([binary, "artisan", "reverb:start", f"--port={port}"],
                                           env=env, stdout=log, stderr=subprocess.STDOUT)
                processes.append(process)
                await wait_port(port, process)

            async with AsyncExitStack() as clients:
                first, first_id = await open_peer(clients, ports[0], "probe")
                second, second_id = await open_peer(clients, ports[1], "probe")
                outsider, outsider_id = await open_peer(clients, ports[1], "probe")
                channel = await sign_in(first, first_id, "007")
                await sign_in(second, second_id, "007")
                await sign_in(outsider, outsider_id, "009")
                assert await publish(ports[0], channel, "before-partition") == {}
                await frame(first, "before-partition")
                await frame(second, "before-partition")
                await quiet(first, second, outsider)

                with gate.interrupted():
                    await observe_partition(ports[0], disconnected=True)
                    try:
                        await publish(ports[0], channel, "isolated-publish")
                    except urllib.error.HTTPError as error:
                        assert error.code == 503, error
                    else:
                        raise AssertionError("Redis 已断开的节点接受了定向发布")
                    assert await publish(ports[1], channel, "during-partition") == {}
                    await frame(second, "during-partition")
                    await quiet(first, second, outsider)

                await observe_partition(ports[0], disconnected=False)
                await quiet(first, second, outsider)
                assert await publish(ports[0], channel, "after-recovery") == {}
                await frame(first, "after-recovery")
                await frame(second, "after-recovery")
                await quiet(first, second, outsider)

                await first.close()
                replacement, new_id = await open_peer(clients, ports[0], "probe")
                assert new_id != first_id
                await replacement.send(json.dumps(signed_sign_in(first_id, "007")))
                assert (await frame(replacement, "pusher:error"))[1]["code"] == 4009
                await sign_in(replacement, new_id, "007")
                assert await publish(ports[1], channel, "after-sign-in") == {}
                await frame(replacement, "after-sign-in")
                await frame(second, "after-sign-in")
                await quiet(replacement, second, outsider)
        finally:
            for process in processes:
                if process.poll() is None:
                    process.terminate()
                assert process.wait(timeout=8) == 0
    print("Asymmetric Redis partition preserved user isolation, returned 503, and recovered without replay")


async def subscribe(peer, socket_id, channel, key, user=None):
    payload = {"channel": channel}
    signature = f"{socket_id}:{channel}"
    if user is not None:
        # Include JSON shapes and a number that must not pass through Lua doubles.
        details = {"user_id": user, "user_info": {"name": user, "nested": [], "serial": 9007199254740993}}
        payload["channel_data"] = json.dumps(details, separators=(",", ":"))
        signature += f":{payload['channel_data']}"
    token = hmac.new(b"probe-secret", signature.encode(), hashlib.sha256).hexdigest()
    payload["auth"] = f"{key}:{token}"
    await peer.send(json.dumps({"event": "pusher:subscribe", "data": payload}))
    _, data = await frame(peer, "pusher_internal:subscription_succeeded")
    return data


async def client_event(peer, channel, event):
    await peer.send(json.dumps({
        "event": event, "channel": channel, "user_id": "forged", "data": {"message": event}
    }))


async def verify_cluster(base, redis_url, mysql_url):
    prefix = uuid.uuid4().hex
    common = dict(os.environ, APP_HOST="127.0.0.1", CACHE_STORE="file",
                  DB_CONNECTION="mysql", DB_URL=mysql_url,
                  REVERB_ENABLED="true", REVERB_MODE="embedded",
                  APP_DISABLED_RUNNERS="queue,schedule",
                  REVERB_SERVER_HOST="127.0.0.1", REVERB_APP_SECRET="probe-secret",
                  REVERB_SCALING_ENABLED="true", REVERB_SCALING_CHANNEL=f"accept-{prefix}",
                  REDIS_URL=redis_url, REDIS_TIMEOUT="2")
    environments, ports = [], []
    for index in range(3):
        root = base / f"node-{index}"
        root.mkdir()
        http, reverb = socket_port(), socket_port()
        key, app_id = ("probe", "42") if index < 2 else ("other", "43")
        environments.append(dict(common, APP_BASE_PATH=str(root), APP_PORT=str(http),
                                 REVERB_SERVER_PORT=str(reverb), REVERB_APP_KEY=key,
                                 REVERB_APP_ID=app_id))
        ports.append((http, reverb))
    migrate = command(environments[0], "migrate", "--force")
    assert migrate.returncode == 0, (migrate.stdout, migrate.stderr)
    status = command(environments[1], "migrate:status")
    assert status.returncode == 0 and "create_users_table" in status.stdout, (status.stdout, status.stderr)

    processes = []
    async def start(index):
        process = subprocess.Popen([binary], env=environments[index], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        processes.append(process)
        http, reverb = ports[index]
        await wait_port(http, process)
        await wait_port(reverb, process)
        with urllib.request.urlopen(f"http://127.0.0.1:{http}/up", timeout=3) as health:
            assert health.status == 200
        return process

    room = "presence-room"
    private = "private-room"
    try:
        first_node = await start(0)
        await start(1)
        await start(2)
        first_port, second_port, other_port = [port for _, port in ports]
        async with AsyncExitStack() as clients:
            first, first_id = await open_peer(clients, first_port, "probe")
            duplicate, duplicate_id = await open_peer(clients, second_port, "probe")
            second, second_id = await open_peer(clients, second_port, "probe")
            outsider, outsider_id = await open_peer(clients, first_port, "probe")
            other, other_id = await open_peer(clients, other_port, "other")
            presence = (await subscribe(first, first_id, room, "probe", "alice"))["presence"]
            assert presence["ids"] == ["alice"] and presence["count"] == 1
            assert presence["hash"]["alice"]["nested"] == []
            assert presence["hash"]["alice"]["serial"] == 9007199254740993
            presence = (await subscribe(duplicate, duplicate_id, room, "probe", "alice"))["presence"]
            assert presence["ids"] == ["alice"] and presence["count"] == 1
            await quiet(first)
            presence = (await subscribe(second, second_id, room, "probe", "bob"))["presence"]
            assert presence["ids"] == ["alice", "bob"] and presence["count"] == 2
            for peer in (first, duplicate):
                _, added = await frame(peer, "pusher_internal:member_added")
                assert added["user_id"] == "bob"
            presence = (await subscribe(other, other_id, room, "other", "eve"))["presence"]
            assert presence["ids"] == ["eve"] and presence["count"] == 1
            await quiet(first, duplicate, second)

            for peer, peer_id, key in ((first, first_id, "probe"), (second, second_id, "probe"), (other, other_id, "other")):
                await subscribe(peer, peer_id, private, key)
            await subscribe(outsider, outsider_id, "private-other-room", "probe")
            await outsider.send(json.dumps({
                "event": "pusher:subscribe", "data": {"channel": private, "auth": "probe:invalid"}
            }))
            assert (await frame(outsider, "pusher:error"))[1]["code"] == 4009
            await client_event(outsider, private, "client-denied")
            _, denied = await frame(outsider, "pusher:error")
            assert denied["code"] == 4009
            await client_event(first, private, "client-private")
            result, payload = await frame(second, "client-private")
            assert "user_id" not in result and payload["message"] == "client-private"
            await quiet(first, second, duplicate, outsider, other)

            await client_event(first, room, "client-presence")
            for peer in (duplicate, second):
                result, payload = await frame(peer, "client-presence")
                assert result["user_id"] == "alice" and payload["message"] == "client-presence"
            await quiet(first, duplicate, second, outsider, other)

            await duplicate.close()
            await quiet(first, second)
            await first.close()
            _, removed = await frame(second, "pusher_internal:member_removed")
            assert removed["user_id"] == "alice"
            reconnected, socket_id = await open_peer(clients, first_port, "probe")
            presence = (await subscribe(reconnected, socket_id, room, "probe", "alice"))["presence"]
            assert presence["count"] == 2
            assert (await frame(second, "pusher_internal:member_added"))[1]["user_id"] == "alice"

            first_node.kill()
            assert first_node.wait(timeout=5) != 0
            _, expired = await frame(second, "pusher_internal:member_removed", timeout=16)
            assert expired["user_id"] == "alice"
            restarted_node = await start(0)
            fresh, socket_id = await open_peer(clients, first_port, "probe")
            presence = (await subscribe(fresh, socket_id, room, "probe", "carol"))["presence"]
            assert presence["ids"] == ["bob", "carol"] and presence["count"] == 2
            assert (await frame(second, "pusher_internal:member_added"))[1]["user_id"] == "carol"
            await quiet(second, other)

            if redis_container := os.environ.get("REVERB_TEST_RESTART_REDIS_CONTAINER"):
                subprocess.run(["docker", "restart", redis_container], check=True, capture_output=True, timeout=15)
                await asyncio.gather(*(asyncio.wait_for(peer.wait_closed(), 10) for peer in (fresh, second, other)))
                loop = asyncio.get_running_loop()
                deadline = loop.time() + 16
                last_error = None
                while loop.time() < deadline:
                    recovered, socket_id = await open_peer(clients, first_port, "probe")
                    try:
                        presence = (await subscribe(recovered, socket_id, room, "probe", "recovered"))["presence"]
                    except (AssertionError, TimeoutError) as error:
                        last_error = error
                    else:
                        assert "recovered" in presence["ids"]
                        if presence["ids"] == ["recovered"]:
                            break
                    await recovered.close()
                    await asyncio.sleep(0.25)
                else:
                    raise AssertionError("Redis subscription did not recover with a clean roster") from last_error
                print("Redis restart closed presence sockets, then fresh subscriptions recovered without stale users")
                remaining, socket_id = await open_peer(clients, second_port, "probe")
                assert (await subscribe(remaining, socket_id, room, "probe", "dana"))["presence"]["count"] == 2
                assert (await frame(recovered, "pusher_internal:member_added"))[1]["user_id"] == "dana"
            else:
                remaining = second
            restarted_node.terminate()
            assert await asyncio.wait_for(asyncio.to_thread(restarted_node.wait), 5) == 0
            expected = "recovered" if redis_container else "carol"
            assert (await frame(remaining, "pusher_internal:member_removed"))[1]["user_id"] == expected
            await quiet(remaining)
    finally:
        for process in processes:
            if process.poll() is None:
                process.terminate()
                assert process.wait(timeout=8) == 0, process.communicate()
    print("Three applications shared isolated MySQL and Redis; global presence, client events, app isolation and lease expiry passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="openrust-reverb-") as directory:
        verify_scaling_selection(Path(directory))
        asyncio.run(verify(Path(directory)))
        if redis_url := os.environ.get("REVERB_TEST_REDIS_URL"):
            asyncio.run(verify_redis(Path(directory), redis_url))
            asyncio.run(verify_redis_user_partition(Path(directory), redis_url))
            if mysql_url := os.environ.get("REVERB_TEST_MYSQL_URL"):
                asyncio.run(verify_cluster(Path(directory), redis_url, mysql_url))
