"""在临时应用中生成事件和两种队列监听器，编译并运行注册入口。"""

import json
import os
from pathlib import Path
import subprocess
import tempfile


def main():
    project = Path(__file__).resolve().parents[1]
    build = subprocess.run(
        ["cargo", "build", "--locked", "--bin", "main", "--message-format=json-render-diagnostics"],
        cwd=project, stdout=subprocess.PIPE, text=True, check=True,
    )
    libraries = []
    dependencies = set()
    for line in build.stdout.splitlines():
        artifact = json.loads(line)
        if artifact["reason"] != "compiler-artifact":
            continue
        name = artifact["target"]["name"]
        if name == "main" and artifact["executable"]:
            artisan = artifact["executable"]
        for path in map(Path, artifact["filenames"]):
            if path.suffix in (".rlib", ".dylib", ".so", ".dll"):
                dependencies.add(path.parent)
            if name in ("openrust", "serde") and path.suffix == ".rlib":
                libraries.append((name, path, artifact["profile"]))

    # 构建脚本也可能依赖另一份 Serde，使用与框架相同的编译配置。
    [(framework, profile)] = [(path, cfg) for name, path, cfg in libraries if name == "openrust"]
    [serde] = [path for name, path, cfg in libraries if name == "serde" and cfg == profile]

    with tempfile.TemporaryDirectory(prefix="listener-", dir=os.environ["TMPDIR"]) as directory:
        root = Path(directory)
        for args in [
            ["make:event", "OrderPlaced"],
            ["make:listener", "QueueOrder", "--queued"],
            ["make:listener", "NotifyOrder", "--queued", "--event=crate::app::events::order_placed::OrderPlaced"],
        ]:
            subprocess.run([artisan, "artisan", *args], cwd=root, check=True,
                           env=dict(os.environ, APP_BASE_PATH=directory, APP_ENV="testing"))
        (root / "check.rs").write_text('''
mod app {
    pub mod events { pub mod order_placed; }
    pub mod listeners { pub mod queue_order; pub mod notify_order; }
}
fn main() {
    use app::{events::order_placed::OrderPlaced, listeners::{queue_order, notify_order}};
    let mut registry = openrust::events::ListenerRegistry::default();
    queue_order::register::<OrderPlaced>(&mut registry, OrderPlaced::NAME).unwrap();
    notify_order::register(&mut registry, OrderPlaced::NAME).unwrap();
}
''', encoding="utf-8")
        binary = root / ("check.exe" if os.name == "nt" else "check")
        (root / "deps.args").write_text(
            "".join(f"-Ldependency={path}\n" for path in sorted(dependencies)), encoding="utf-8",
        )
        subprocess.run([
            "rustc", "--edition=2024", "-Dwarnings", "check.rs", "-o", binary,
            "@deps.args",
            "--extern", f"openrust={framework}", "--extern", f"serde={serde}",
        ], cwd=root, check=True)
        subprocess.run([binary], cwd=root, check=True)


if __name__ == "__main__":
    main()
