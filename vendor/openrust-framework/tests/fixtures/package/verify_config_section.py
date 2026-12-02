"""Check configuration replacement through the executable and its Artisan cache worker."""

import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from time import monotonic, sleep
from urllib.error import HTTPError, URLError
from urllib.request import urlopen


def main():
    binary = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory(prefix="config-section-") as directory:
        root = Path(directory)
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = reservation.getsockname()[1]
        env = {
            key: value for key, value in os.environ.items()
            if key not in {"APP_CONFIG_CACHE", "APP_ENV", "PROBE_API_PREFIX"}
        }
        env.update(PROBE_HTTP_PORT=str(port), APP_CONFIG_CACHE="cache/config.json")

        def artisan(*args):
            result = subprocess.run(
                [binary, "artisan", *args], cwd=root, env=env,
                capture_output=True, text=True, timeout=30,
            )
            assert result.returncode == 0, result.stderr
            return result.stdout

        def status(prefix):
            try:
                with urlopen(f"http://127.0.0.1:{port}/{prefix}/probe", timeout=1) as response:
                    assert response.read() == b"configuration probe"
                    return response.status
            except HTTPError as error:
                with error:
                    return error.code

        def check_routes(active, inactive):
            server = subprocess.Popen([binary], cwd=root, env=env, stdout=subprocess.DEVNULL)
            try:
                deadline = monotonic() + 10
                while True:
                    assert server.poll() is None, server.returncode
                    try:
                        assert status(active) == 200
                        break
                    except URLError:
                        if monotonic() >= deadline:
                            raise
                        sleep(0.1)
                assert status(inactive) == 404
            finally:
                if server.poll() is None:
                    server.terminate()
                server.wait(timeout=10)

        (root / ".env").write_text("PROBE_API_PREFIX=v2\n", encoding="utf-8")
        assert "v2" in artisan("config:show", "api")
        artisan("config:cache")
        cache = root / "cache/config.json"
        assert cache.is_file()
        (root / ".env").write_text("PROBE_API_PREFIX=v3\n", encoding="utf-8")
        assert "v2" in artisan("config:show", "api")
        check_routes("v2", "v3")
        artisan("config:clear")
        assert not cache.exists()
        assert "v3" in artisan("config:show", "api")
        check_routes("v3", "v2")
        print("PASS config:cache, cached HTTP routing, config:clear, fresh HTTP routing")


if __name__ == "__main__":
    main()
