"""在独立伪终端核对 Artisan 进度动画、固定列表格和静默输出。"""

from contextlib import ExitStack
import fcntl
import json
import os
import pty
import re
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


def run(binary, width, arguments, *, term="xterm-256color", color="", no_color=False, pipe=False):
    with ExitStack() as stack:
        root = stack.enter_context(tempfile.TemporaryDirectory())
        output, errors = terminal(stack, width), terminal(stack, width)
        env = dict(os.environ, TERM=term, COLORTERM=color, COLUMNS=str(width), PROGRESS_ROOT=root,
                   PROGRESS_ARGUMENTS=json.dumps(arguments))
        env.pop("NO_COLOR", None)
        if no_color:
            env["NO_COLOR"] = "1"
        subprocess.run([binary, "--exact", "progress_cli_fixture", "--ignored", "--nocapture"],
                       stdin=subprocess.DEVNULL if pipe else output[1], stdout=output[1], stderr=errors[1], env=env,
                       check=True, timeout=10)
        return capture(output).removeprefix("\nrunning 1 test\n"), capture(errors)


def check(binary, width, flags):
    table, progress = run(binary, width, ["progress:terminal", *flags])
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


def presentation(binary):
    command = "presentation:terminal"
    for args, options, prefix, diagnostics in [
        ([command], {"color": "truecolor"}, "\x1b[38;2;18;52;86m", ""),
        ([command, "-v"], {}, "\x1b[38;5;", "one\n"),
        (["-v", command, "-v"], {"term": "xterm"}, "\x1b[3", "one\ntwo\n"),
        (["-v", command, "-vv"], {"no_color": True, "pipe": True}, "", "one\ntwo\nthree\n"),
    ]:
        out, err = run(binary, 80, args, **options)
        interactive = "false" if options.get("pipe") else "true"
        assert out.startswith(f"interactive={interactive}\n{prefix}"), out
        if not prefix:
            assert "\x1b" not in out + err, (out, err)
        if options.get("term") == "xterm":
            assert "38;" not in out and "48;" not in out, out
        assert re.sub(r"\x1b\[[0-9;]*m", "", out) == f"interactive={interactive}\nABC<fg=red>user</>\n", out
        assert re.sub(r"\x1b\[[0-9;]*m", "", err) == "● title\n  first\n\n  third\n■ error\n" + diagnostics, err
    assert run(binary, 80, [command, "-q"], no_color=True) == ("", "■ error\n")
    assert run(binary, 80, [command, "--silent"]) == ("", "")


if __name__ == "__main__":
    for columns, options in [(24, []), (80, []), (24, ["-q"]), (24, ["-n"])]:
        check(sys.argv[1], columns, options)
    presentation(sys.argv[1])
    print("Artisan 进度、表格和输出的 10 组伪终端检查通过")
