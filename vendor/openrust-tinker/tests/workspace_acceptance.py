"""经真实 Artisan 和 Evcxr 验收默认求值工作区。"""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile


def verify(binary, engine, stage):
    app = Path(tempfile.mkdtemp(prefix="workspace-app-", dir=stage))
    config = app / "storage/framework/tinker"
    config.mkdir(parents=True)
    (app / "Cargo.toml").write_text(
        '[package]\nname = "example"\nversion = "0.1.0"\nedition = "2024"\n'
        '[patch.crates-io]\ntinker-local-probe = { path = "vendor/local-probe" }\n',
        encoding="utf-8",
    )
    dependency = app / "vendor/local-probe"
    (dependency / "src").mkdir(parents=True)
    (dependency / "Cargo.toml").write_text(
        '[package]\nname = "tinker-local-probe"\nversion = "0.1.0"\nedition = "2024"\n',
        encoding="utf-8",
    )
    (dependency / "src/lib.rs").write_text("pub const VALUE: i32 = 39;\n", encoding="utf-8")
    (config / "init.evcxr").write_text(':dep tinker-local-probe = "0.1.0"\n', encoding="utf-8")
    (config / "prelude.rs").write_text(
        "let initial: i32 = tinker_local_probe::VALUE;\n", encoding="utf-8",
    )
    env = os.environ | {"APP_BASE_PATH": str(app), "CARGO_NET_OFFLINE": "true"}
    command = [binary, "artisan", "tinker", "--engine", engine, "--plain"]
    sessions = app / "target/tmp/tinker"
    expressions = [
        ('println!("PRELUDE={}", initial + 3);', "PRELUDE=42"),
        ('println!("PRELUDE={}", initial + 4);', "PRELUDE=43"),
    ]
    for index, (expression, expected) in enumerate(expressions, start=1):
        result = subprocess.run(
            command, input=f"{expression}\n:quit\n", text=True, encoding="utf-8",
            capture_output=True, cwd=app, env=env, timeout=120,
        )
        (app / f"session-{index}.log").write_text(result.stdout + result.stderr, encoding="utf-8")
        assert result.returncode == 0, result.stderr
        assert any(line.endswith(expected) for line in result.stdout.splitlines()), result.stdout
        assert not list(sessions.iterdir()), list(sessions.iterdir())
    history = (config / "history.txt").read_text(encoding="utf-8")
    assert all(history.count(expression) == 1 for expression, _ in expressions), history

    missing_engine = app / "missing-engine"
    failure = subprocess.run(
        [binary, "artisan", "tinker", "--engine", missing_engine, "--plain"],
        cwd=app, env=env, text=True, encoding="utf-8", capture_output=True, timeout=20,
    )
    assert failure.returncode != 0
    diagnostic = failure.stdout + failure.stderr
    assert missing_engine.name in diagnostic, diagnostic
    assert not list(sessions.iterdir()), list(sessions.iterdir())
    print("PASS default workspace, local patch, prelude, history and workspace cleanup")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("engine", type=Path)
    parser.add_argument("stage", type=Path)
    args = parser.parse_args()
    args.stage.mkdir(parents=True, exist_ok=True)
    verify(args.binary.resolve(), args.engine.resolve(), args.stage.resolve())
