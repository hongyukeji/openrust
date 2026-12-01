"""用 Linux 伪终端验收 Artisan、Evcxr 和求值进程的 Ctrl+C 行为。"""

import argparse
import errno
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import termios
import time


def verify(binary, engine, stage):
    workspace = stage / "workspace"
    for directory in ("app", "tmp", "workspace/eval", "workspace/config"):
        (stage / directory).mkdir(parents=True)
    (workspace / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["eval"]\n')
    libdir = subprocess.check_output(["rustc", "--print", "target-libdir"], text=True).strip()
    library_paths = [libdir]
    if os.environ.get("LD_LIBRARY_PATH"):
        library_paths.append(os.environ["LD_LIBRARY_PATH"])
    env = os.environ | {
        "APP_BASE_PATH": str(stage / "app"),
        "APP_LOCALE": "en",
        "APP_FALLBACK_LOCALE": "en",
        "TMPDIR": str(stage / "tmp"),
        "LD_LIBRARY_PATH": os.pathsep.join(library_paths),
        "TERM": "xterm",
        "CARGO_NET_OFFLINE": "true",
    }
    command = [str(binary), "artisan", "tinker", f"--workspace={workspace}", f"--engine={engine}"]
    child, terminal = pty.fork()
    if child == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 160, 0, 0))
        os.execve(binary, command, env)

    transcript = bytearray()

    def read_terminal():
        if select.select([terminal], [], [], 0.2)[0]:
            try:
                chunk = os.read(terminal, 65536)
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
                chunk = b""
            if not chunk:
                raise RuntimeError("Artisan 伪终端提前关闭")
            transcript.extend(chunk)

    def await_output(expected, start=0):
        deadline = time.monotonic() + 30
        while (offset := transcript.find(expected, start)) < 0:
            if time.monotonic() >= deadline:
                raise TimeoutError(expected)
            read_terminal()
        return offset + len(expected)

    def enter(line):
        os.write(terminal, b"\x1b[200~" + line + b"\x1b[201~")
        time.sleep(0.3)
        os.write(terminal, b"\r")

    reaped = False
    try:
        prompt = await_output(b">>")
        enter(b"40 + 2")
        await_output(b">>", await_output(b"\r\n42", prompt))
        enter(b'{ std::fs::write("worker-ready", "ready").unwrap(); '
              b'std::thread::sleep(std::time::Duration::from_secs(60)); }')
        deadline = time.monotonic() + 30
        while not (workspace / "worker-ready").exists() and not (workspace / "eval/worker-ready").exists():
            if time.monotonic() >= deadline:
                raise TimeoutError("长求值未启动")
            read_terminal()
        offset = len(transcript)
        os.write(terminal, b"\x03")
        prompt = await_output(b">>", offset)
        expression = b'println!("AFTER_INTERRUPT");'
        enter(expression)
        await_output(b">>", await_output(b"\r\nAFTER_INTERRUPT", prompt))
        enter(b":quit")
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            pid, status = os.waitpid(child, os.WNOHANG)
            if pid:
                reaped = True
                assert os.waitstatus_to_exitcode(status) == 0, status
                break
            time.sleep(0.1)
        else:
            raise TimeoutError("Artisan 未退出")
        history = (workspace / "config/history.txt").read_bytes()
        assert history.count(expression) == 1, history
        print("PASS terminal Ctrl+C, subsequent evaluation, and exit history")
    finally:
        (stage / "transcript.log").write_bytes(transcript)
        if not reaped:
            try:
                os.killpg(child, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.waitpid(child, 0)
        os.close(terminal)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--stage", type=Path, required=True)
    args = parser.parse_args()
    stage = args.stage.resolve()
    stage.mkdir()
    verify(args.binary.resolve(strict=True), args.engine.resolve(strict=True), stage)
