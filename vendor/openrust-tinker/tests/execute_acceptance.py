"""验收兼容 Evcxr 的单次求值，可经真实 Artisan 入口执行。"""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile


CASES = [
    ("expression", "21 * 2", 0),
    ("compiler-error", 'let n: u32 = "invalid";', 1),
    ("panic", 'panic!("probe");', 1),
    ("handled-panic", 'assert!(std::panic::catch_unwind(|| panic!("handled")).is_err());', 0),
    ("propagated-error", 'std::fs::read("missing-file")?;', 1),
    ("ordinary-stderr", 'eprintln!("ordinary diagnostic");', 0),
    ("startup-panic", 'std::fs::write("unexpected.txt", "ran").unwrap();', 1),
    ("worker-exit-zero", "std::process::exit(0)", 1),
    ("stdout-marker", 'println!("{}{}", char::from(0x91_u8), char::from(0x92_u8));', 0),
    (
        "side-effect-panic",
        'use std::io::Write;\n'
        'std::fs::OpenOptions::new().create(true).append(true)'
        '.open("evidence.txt").unwrap().write_all(b"once\\n").unwrap();\n'
        'panic!("after-write");',
        1,
    ),
]


def verify(engine, artisan, evidence):
    for name, expression, expected in CASES:
        stage = Path(tempfile.mkdtemp(prefix=f"{name}-", dir=evidence))
        (stage / "eval").mkdir()
        (stage / "config").mkdir()
        if name == "startup-panic":
            (stage / "config/prelude.rs").write_text('panic!("startup failed");\n', encoding="utf-8")
        (stage / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["eval"]\n', encoding="utf-8")
        env = os.environ | {
            "APP_BASE_PATH": str(stage),
            "CARGO_NET_OFFLINE": "true",
            "EVCXR_TMPDIR": str(stage / "eval"),
            "EVCXR_CONFIG_DIR": str(stage / "config"),
        }
        command = [engine, "--disable-readline", "--opt", "0"]
        if artisan is not None:
            command = [artisan, "artisan", "tinker", "--workspace", stage, "--engine", engine]
        result = subprocess.run(
            [*command, "--execute", expression],
            cwd=stage, env=env, encoding="utf-8", capture_output=True, timeout=120,
        )
        (stage / "stdout.log").write_text(result.stdout, encoding="utf-8")
        (stage / "stderr.log").write_text(result.stderr, encoding="utf-8")
        assert result.returncode == expected, (name, result.returncode, result.stdout, result.stderr)
        if name == "expression":
            assert any(line.strip() == "42" for line in result.stdout.splitlines()), result.stdout
        if name == "ordinary-stderr":
            assert "ordinary diagnostic" in result.stderr
        if name == "startup-panic":
            assert not list(stage.rglob("unexpected.txt"))
        if name == "stdout-marker":
            assert "\x91\x92" in result.stdout, result.stdout
        if name == "side-effect-panic":
            markers = list(stage.rglob("evidence.txt"))
            assert len(markers) == 1 and markers[0].read_bytes() == b"once\n", markers
        print(f"PASS {name}, exit {result.returncode}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("stage", type=Path)
    parser.add_argument("--artisan", type=Path, help="默认应用的 main 可执行文件")
    args = parser.parse_args()
    args.stage.mkdir(parents=True, exist_ok=True)
    verify(args.engine.resolve(), args.artisan.resolve() if args.artisan else None, args.stage.resolve())
