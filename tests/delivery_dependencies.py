"""检查源码或生成项目中的交付清单、实际依赖与浏览器产物。"""
import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path
from urllib.parse import unquote


FORBIDDEN = re.compile(r"(?<![\w-])(?:@laravel/|laravel[-_])", re.I)


def check(source, value):
    hit = FORBIDDEN.search(unquote(str(value)))
    if hit:
        raise ValueError(f"{source} 包含上游依赖 {hit.group()}")


def manifest(path):
    if path.name.startswith("Cargo"):
        data = tomllib.loads(path.read_text(encoding="utf8"))
        if path.name == "Cargo.lock":
            check(path, data["package"])
        else:
            check(path, data.get("package", {}).get("name"))
            for section in [data, data.get("workspace", {}), *data.get("target", {}).values()]:
                for name in ("dependencies", "dev-dependencies", "build-dependencies", "patch", "replace"):
                    check(path, section.get(name))
        return
    data = json.loads(path.read_text(encoding="utf8"))
    if path.name == "package-lock.json":
        check(path, data)
        for key, package in data.get("packages", {}).items():
            name = key.split("/")[-1]
            if name.startswith("openrust-") and "node_modules/" in key:
                location = package.get("resolved", "")
                if not location.startswith("file:"):
                    raise ValueError(f"{name} 未解析到本地目录")
                local = path.parent / location[5:] / "package.json"
                if json.loads(local.read_text(encoding="utf8"))["name"] != name:
                    raise ValueError(f"{local} 实际名称不匹配")
    else:
        for name in ("name", "dependencies", "devDependencies", "peerDependencies",
                     "optionalDependencies", "overrides", "resolutions", "bundledDependencies"):
            check(path, data.get(name))


def verify(root):
    manifests = [root / "Cargo.toml", root / "Cargo.lock"]
    manifests.extend((root / "vendor").glob("openrust-*/Cargo.toml"))
    for directory in [root, root / "resources/js", root / "docs", *(root / "vendor").glob("openrust-*")]:
        if not (directory / "package.json").is_file():
            continue
        manifests.append(directory / "package.json")
        lock = directory / "package-lock.json"
        if lock.exists() or directory.parent != root / "vendor":
            manifests.append(lock)
        installed = directory / "node_modules"
        if installed.exists():
            for path in installed.rglob("package.json"):
                if path.parent.parent.name == "node_modules" or path.parent.parent.name.startswith("@"):
                    manifest(path)
    for path in manifests:
        manifest(path)
    for flags in ([], ["--workspace", "--all-features"]):
        tree = subprocess.check_output(
            ["cargo", "tree", "--locked", "--offline", "--prefix", "none", "--format", "{p}", *flags],
            cwd=root, encoding="utf8",
        )
        check("cargo tree", tree)
    for directory in [root / "public/build", root / "bootstrap/ssr", root / "public/vendor",
                      root / "vendor/openrust-fortify/stubs/starter", *(root / "vendor").glob("openrust-*/dist")]:
        for script in directory.rglob("*"):
            if script.suffix in {".js", ".mjs", ".cjs", ".ts", ".map"}:
                check(script, script.read_text(encoding="utf8"))
    print(root, len(manifests), "manifests OK")


if __name__ == "__main__":
    for alias in [{"safe": "npm:@laravel/passkeys@1"}, {"safe": {"package": "laravel-rust"}},
                  {"packages": {"node_modules/a/node_modules/b": {"name": "laravel-echo"}}}]:
        try:
            check("alias", alias)
        except ValueError:
            continue
        raise AssertionError(alias)
    for project in sys.argv[1:] or ["."]:
        verify(Path(project).resolve())
