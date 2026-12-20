"""在伪终端中修改安装计划并取消，核对所有原文件及新增路径。"""

import os
from pathlib import Path
import pty
import select
import shutil
import subprocess
import sys
import tempfile
import time


def main(binary):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        for name in ("Cargo.toml", ".env.example", "routes/mod.rs", "bootstrap/app.rs", "config/mod.rs"):
            target = root / name
            target.parent.mkdir(exist_ok=True)
            shutil.copy(name, target)
        (root / ".env").write_text("APP_NAME=before\nDB_CONNECTION=sqlite\nAPP_ENV=local\n")

        def snapshot():
            return {path.relative_to(root): path.read_bytes() for path in root.rglob("*") if path.is_file()}

        before = snapshot()
        master, slave = pty.openpty()
        env = dict(os.environ, APP_BASE_PATH=directory)
        try:
            process = subprocess.Popen([binary, "artisan", "install:init"], cwd=root, env=env,
                                       stdin=slave, stdout=slave, stderr=slave, start_new_session=True)
        finally:
            os.close(slave)
        pending = b""
        transcript = bytearray()
        deadline = time.monotonic() + 30
        try:
            while time.monotonic() < deadline and select.select([master], [], [], 5)[0]:
                try:
                    chunk = os.read(master, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                pending += chunk
                transcript.extend(chunk)
                if pending.endswith((b": ", b"[Y/n] ", b"[y/N] ")):
                    answer = b""
                    if b"EXTENSIONS [" in pending:
                        answer = b"grpc"
                    elif b"APP_NAME [" in pending:
                        answer = b"changed"
                    elif b"Apply this configuration" in pending:
                        answer = b"n"
                    os.write(master, answer + b"\n")
                    pending = b""
            assert process.wait(timeout=5) == 1
        finally:
            os.close(master)
            if process.poll() is None:
                process.kill()
                process.wait()
        assert b"routes/grpc.rs" in transcript and b"Initialization cancelled" in transcript
        after = snapshot()
        log = after.pop(Path("storage/logs/app.log"), b"")
        assert b"Initialization cancelled" in log or not log
        assert before == after, "取消安装后文件发生变化"


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
