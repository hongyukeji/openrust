
"""验证启用 Web3 的应用二进制、任务恢复和原始私钥 CSV 导出。"""

import argparse
from contextlib import closing
import csv
import os
from pathlib import Path
import re
import signal
import sqlite3
import subprocess
import tempfile
import time

PASSWORD = " wallet acceptance fixture "
TASK_ID = re.compile(r"任务 ID ([a-f0-9-]{36})")
ADDRESS = re.compile(r"已保存 (0x[0-9a-fA-F]{40})")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("cast", type=Path)
    parser.add_argument("app", type=Path)
    parser.add_argument("tmp", type=Path)
    parser.add_argument("--standalone", action="store_true")
    args = parser.parse_args()

    with tempfile.TemporaryDirectory(dir=args.tmp) as work:
        work = Path(work)
        storage = work / "storage"
        database = storage / "app" / "evm-wallet-vanity" / "vanity.sqlite"
        env = dict(os.environ, APP_LOCALE="zh-Hans", APP_BASE_PATH=str(args.app.resolve()), APP_STORAGE_PATH=str(storage))
        command = [str(args.binary.resolve())]
        if not args.standalone:
            command.extend(("artisan", "evm:wallet:vanity"))

        def run(*options, password=None, status=0):
            password_flag = ["--password"] if password is not None else []
            process = subprocess.run(
                [*command, *options, *password_flag], env=env, input=(password or "").encode(),
                capture_output=True, timeout=45,
            )
            output = (process.stdout + process.stderr).decode("utf-8", errors="replace")
            assert process.returncode == status, (process.returncode, output)
            assert PASSWORD not in output, "密码出现在输出中"
            return output

        # 每次启动读取当前 .env，临时覆盖可继续使用。
        dotenv_app = work / "dotenv-app"
        dotenv_app.mkdir()
        dotenv = dotenv_app / ".env"
        env["APP_BASE_PATH"] = str(dotenv_app)
        for name in ("PREFIX", "SUFFIX", "EXCLUDE", "EXCLUDE_MIDDLE"):
            env.pop(f"EVM_WALLET_VANITY_{name}", None)
        assert "单次命中概率 1e0" in run("--estimate")
        dotenv.write_text("EVM_WALLET_VANITY_PREFIX=88\n", encoding="utf-8")
        assert "2.560000e2" in run("--estimate")
        dotenv.write_text(
            "EVM_WALLET_VANITY_PREFIX=888888\nEVM_WALLET_VANITY_SUFFIX=888888\n"
            "EVM_WALLET_VANITY_EXCLUDE=4,7,a\nEVM_WALLET_VANITY_EXCLUDE_MIDDLE=7\n",
            encoding="utf-8",
        )
        assert run("--estimate").splitlines()[:3] == [
            '前缀 "888888"', '后缀 "888888"', '中间禁用 "4,7,a"',
        ]
        assert run("--estimate", "--prefix=88", "--suffix=", "--exclude=").splitlines()[:3] == [
            '前缀 "88"', '后缀 ""', '中间禁用 ""',
        ]
        assert "单次命中概率 1e0" in run("--estimate", "--prefix=", "--suffix=", "--exclude=")
        run("--estimate", "--exclude-middle=7", status=1)
        dotenv.write_text(
            "EVM_WALLET_VANITY_PREFIX=88\nEVM_WALLET_VANITY_EXCLUDE_MIDDLE=7\n", encoding="utf-8"
        )
        assert '中间禁用 ""' in run("--estimate")
        run("--rule=debug", "--estimate", status=1)
        env["APP_BASE_PATH"] = str(args.app.resolve())

        assert "2.560000e2" in run("--prefix=88", "--estimate")
        assert not database.exists()
        run("--prefix=88", "--estimate", "--count=1", status=1)
        assert not database.exists()

        output = run("--prefix=88", "--count=1", password=f"{PASSWORD}\n{PASSWORD}\n")
        id = TASK_ID.search(output)[1]
        address = ADDRESS.search(output)[1]
        assert address.startswith("0x88")
        export = work / "export"
        options = (f"--export={id}", f"--output={export}")
        run(*options, status=1)
        run(*options, password="incorrect\n", status=1)
        run(*options, password=f"{PASSWORD.strip()}\n", status=1)
        assert not export.exists()
        run(*options, password=f"{PASSWORD}\n")
        run(*options, password=f"{PASSWORD}\n")

        def verify_csv(folder, task_id, expected_address):
            assert [path.name for path in folder.iterdir()] == [f"{task_id}.csv"]
            with (folder / f"{task_id}.csv").open(encoding="utf-8", newline="") as file:
                rows = list(csv.DictReader(file))
            assert [row["address"] for row in rows] == [expected_address]
            private_key = rows[0]["private_key"]
            assert re.fullmatch(r"0x[0-9a-f]{64}", private_key)
            derived = subprocess.run(
                [str(args.cast.resolve()), "wallet", "address", private_key],
                capture_output=True, text=True, timeout=30,
            )
            assert derived.returncode == 0, "独立地址推导失败"
            assert expected_address.lower() == derived.stdout.strip().lower()

        verify_csv(export, id, address)
        run(f"--resume={id}", status=1)
        run(f"--resume={id}", password="incorrect\n", status=1)
        assert "任务已完成" in run(f"--resume={id}", password=f"{PASSWORD}\n")

        def read_task(task_id):
            with closing(sqlite3.connect(database, timeout=2)) as db:
                return db.execute(
                    "SELECT cursor, saved FROM tasks WHERE id = ?", (task_id,)
                ).fetchone()

        difficult = "--prefix=" + "0" * 40
        paused = run(difficult, "--threads=1", "--max-runtime=1s",
                     password=f"{PASSWORD}\n{PASSWORD}\n")
        id = TASK_ID.search(paused)[1]
        first, saved = read_task(id)
        assert first > 0 and saved == 0
        status, speed, checked, stored, elapsed = paused.splitlines()[-5:]
        assert status == "已暂停并保存断点"
        assert re.fullmatch(r"平均速度 \d+ 个/秒", speed)
        assert checked == f"已检查 {first}" and stored == f"已保存 {saved}"
        assert re.fullmatch(r"用时 \d{2,}:\d{2}:\d{2}", elapsed)
        log = work / "aborted.log"
        with log.open("wb") as trace:
            process = subprocess.Popen(
                [*command, f"--resume={id}", "--threads=2", "--checkpoint-interval=1s", "--password"],
                env=env, stdin=subprocess.PIPE, stdout=trace, stderr=subprocess.STDOUT,
                creationflags=subprocess.CREATE_NEW_PROCESS_GROUP if os.name == "nt" else 0,
            )
            try:
                process.stdin.write(f"{PASSWORD}\n".encode())
                process.stdin.close()
                deadline = time.monotonic() + 25
                while read_task(id)[0] <= first:
                    assert time.monotonic() < deadline and process.poll() is None, log.read_bytes()
                    time.sleep(0.1)
                durable = read_task(id)[0]
                locked = run(f"--resume={id}", "--max-runtime=1s", password=f"{PASSWORD}\n", status=1)
                assert "另一个进程" in locked
            finally:
                process.kill()
                process.wait(timeout=15)

        assert read_task(id)[0] >= durable
        run(f"--resume={id}", "--threads=1", "--max-runtime=1s", password=f"{PASSWORD}\n")
        assert read_task(id)[0] > durable
        # 人为拒绝写入，验证同一个候选在事务失败后可以重放。
        with closing(sqlite3.connect(database)) as db, db:
            db.execute("""
                CREATE TRIGGER reject_wallet BEFORE INSERT ON wallets
                BEGIN SELECT RAISE(ABORT, 'acceptance fixture'); END
            """)
        failed = run("--prefix=88", "--count=1", status=1, password=f"{PASSWORD}\n{PASSWORD}\n")
        replay_id = TASK_ID.search(failed)[1]
        assert "最近成功位置: 0" in failed and read_task(replay_id) == (0, 0)
        with closing(sqlite3.connect(database)) as db, db:
            db.execute("DROP TRIGGER reject_wallet")
        restored_storage = work / "restored"
        restored_database = restored_storage / "app" / "evm-wallet-vanity" / "vanity.sqlite"
        restored_database.parent.mkdir(parents=True)
        with closing(sqlite3.connect(database)) as original:
            with closing(sqlite3.connect(restored_database)) as restored:
                original.backup(restored)
        replay = run(f"--resume={replay_id}", "--threads=2", password=f"{PASSWORD}\n")
        replay_address = ADDRESS.search(replay)[1]
        assert replay_address.startswith("0x88") and read_task(replay_id)[1] == 1
        env["APP_STORAGE_PATH"] = str(restored_storage)
        restored = run(f"--resume={replay_id}", "--threads=1", password=f"{PASSWORD}\n")
        assert ADDRESS.search(restored)[1] == replay_address
        env["APP_STORAGE_PATH"] = str(storage)
        with closing(sqlite3.connect(database)) as original, closing(sqlite3.connect(work / "backup.sqlite")) as copy:
            original.backup(copy)
            assert copy.execute("PRAGMA integrity_check").fetchone() == ("ok",)
            assert copy.execute("SELECT count(*) FROM wallets").fetchone() == (2,)
        with closing(sqlite3.connect(database)) as db, db:
            db.execute("UPDATE tasks SET version = 999 WHERE id = ?", (id,))
        before = read_task(id)
        assert "算法版本" in run(f"--resume={id}", password=f"{PASSWORD}\n", status=1)
        assert read_task(id) == before
        # 省略数量上限时，可以在同一任务中持续保存，并在复跑时保留不限语义。
        run("--prefix=8", "--count=0", status=1)
        unlimited = run(
            "--prefix=8", "--suffix=", "--exclude=", "--max-runtime=2s",
            password=f"{PASSWORD}\n{PASSWORD}\n",
        )
        unlimited_id = TASK_ID.search(unlimited)[1]
        cursor, saved = read_task(unlimited_id)
        assert cursor > 0 and saved > 1
        run(f"--resume={unlimited_id}", "--max-runtime=2s", password=f"{PASSWORD}\n")
        assert read_task(unlimited_id)[1] > saved

        # Explicit empty input differs from a closed input stream.
        run("--prefix=88", "--count=1", password="", status=1)
        run("--prefix=88", "--count=1", password="\n", status=1)
        run("--prefix=88", "--count=1", password="\nnot-empty\n", status=1)
        blank = run("--prefix=88", "--count=1")
        blank_id = TASK_ID.search(blank)[1]
        blank_address = ADDRESS.search(blank)[1]
        assert "任务已完成" in run(f"--resume={blank_id}")
        blank_export = work / "blank-export"
        run(f"--export={blank_id}", f"--output={blank_export}")
        verify_csv(blank_export, blank_id, blank_address)
        print(f"CLI and independent private key validation passed. Single-thread candidates in a one-second run: {first}")


if __name__ == "__main__":
    main()
