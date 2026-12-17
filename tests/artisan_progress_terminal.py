"""在独立伪终端核对 Artisan 进度动画、固定列表格和静默输出。"""

from contextlib import ExitStack
import fcntl
import json
import os
import pty
import struct
import subprocess
import sys
import tempfile
import termios


def terminal(stack, width):
    master, slave = pty.openpty()
    stack.callback(os.close, master)
    stack.callback(os.close, slave)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, width, 0, 0))
    return master, slave, termios.tcgetattr(slave)


def capture(pair):
    master, slave, original = pair
    assert termios.tcgetattr(slave) == original, "终端状态未恢复"
    os.set_blocking(master, False)
    data = bytearray()
    try:
        while chunk := os.read(master, 8192):
            data.extend(chunk)
    except BlockingIOError:
        pass
    return data.decode().replace("\r\n", "\n")


def check(binary, width, flags):
    with ExitStack() as stack:
        root = stack.enter_context(tempfile.TemporaryDirectory())
        output, errors = terminal(stack, width), terminal(stack, width)
        env = dict(os.environ, TERM="xterm-256color", COLUMNS=str(width), PROGRESS_ROOT=root,
                   PROGRESS_ARGUMENTS=json.dumps(["progress:terminal", *flags]))
        env.pop("NO_COLOR", None)
        subprocess.run([binary, "--exact", "progress_cli_fixture", "--ignored", "--nocapture"],
                       stdin=output[1], stdout=output[1], stderr=errors[1], env=env,
                       check=True, timeout=10)
        table = capture(output).removeprefix("\nrunning 1 test\n")
        progress = capture(errors)
    if "-q" in flags:
        assert not table and not progress, (table, progress)
        return
    rows = [line for line in table.splitlines() if line.startswith("│")]
    cells = [[cell.strip() for cell in line[1:-1].split("┆")] for line in rows]
    expected = [["Name", "Status"], ["中文", "First second third fourth"], ["", "Next"]]
    if width == 24:
        expected[1:2] = [["中文", "First second"], ["", "third fourth"]]
    assert cells == expected and "\x1b" not in table and "Import" not in table, table
    if "-n" in flags:
        assert progress == "Import\nImport\n", progress
    else:
        assert "\x1b[2K" in progress and progress.count("Import") >= 2, progress


if __name__ == "__main__":
    for columns, options in [(24, []), (80, []), (24, ["-q"]), (24, ["-n"])]:
        check(sys.argv[1], columns, options)
    print("Artisan 进度与表格的 4 组伪终端检查通过")
