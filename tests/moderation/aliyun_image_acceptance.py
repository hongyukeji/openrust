"""点播仍依赖的私有对象存储、签名下载及 HTTPS 夹具。图片入口见 Rust moderation_protocol。"""

from contextlib import contextmanager
import http.client
import http.server
import os
from pathlib import Path
import runpy
import ssl
from urllib.parse import parse_qs, urlsplit


ROOT = Path(__file__).resolve().parents[2]
TOPOLOGY = runpy.run_path(str(ROOT / "tests/webhooks/topology_acceptance.py"))
ORIGIN = "https://moderation-media.fixture.invalid"


@contextmanager
def storage_fixture(media_ca):
    if media_ca is None:
        with TOPOLOGY["object_storage"](True) as fixture:
            yield fixture
        return
    keys = ("AWS_ENDPOINT", "AWS_BUCKET", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY")
    env = {key: os.environ[key] for key in keys}
    env.update(AWS_SESSION_TOKEN="", AWS_DEFAULT_REGION="us-east-1",
               AWS_USE_PATH_STYLE_ENDPOINT="true")
    request = TOPOLOGY["s3_requests"](*(env[key] for key in keys))
    request("PUT", content=b"")
    yield env, request


def configure_media(server, storage_env, versions, media_ca):
    server.storage = urlsplit(storage_env["AWS_ENDPOINT"])
    server.media_versions = versions
    server.media_tls = ssl.create_default_context(cafile=media_ca) if media_ca else None
    server.tls_verified = False


def download_media(server, source):
    def get(connection, path, headers=None):
        try:
            connection.request("GET", path, headers=headers or {})
            response = connection.getresponse()
            return response.status, response.read()
        finally:
            connection.close()

    target = source.path + "?" + source.query
    if getattr(server, "media_tls", None) is None:
        backend = server.storage
        return get(http.client.HTTPConnection(backend.hostname, backend.port, timeout=5),
                   target, {"Host": backend.netloc})

    def https(context):
        return http.client.HTTPSConnection(source.hostname, source.port, context=context, timeout=5)

    with server.lock:
        if not server.tls_verified:
            try:
                get(https(ssl.create_default_context()), target)
            except ssl.SSLCertVerificationError:
                pass
            else:
                raise AssertionError("私有 CA 未配置时仍可下载")
            assert get(https(server.media_tls), source.path)[0] == 403
            version, = parse_qs(source.query)["versionId"]
            assert version in server.media_versions
            alternate = next(value for value in server.media_versions if value != version)
            replaced = target.replace(f"versionId={version}", f"versionId={alternate}", 1)
            assert replaced != target and get(https(server.media_tls), replaced)[0] == 403
            signature, = parse_qs(source.query)["X-Amz-Signature"]
            forged = ("0" if signature[0] != "0" else "1") + signature[1:]
            assert get(https(server.media_tls), target.replace(signature, forged, 1))[0] == 403
            status, payload = get(https(server.media_tls), target)
            assert status == 200 and len(payload) >= 16
            assert get(https(server.media_tls), target, {"Range": "bytes=0-15"}) == (206, payload[:16])
            server.tls_verified = True
            return status, payload
    return get(https(server.media_tls), target)
