"""检查源码或生成项目中的交付清单、实际依赖与浏览器产物。"""
import json
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path
from urllib.parse import unquote


FORBIDDEN = re.compile(r"(?<![\w-])(?:@laravel/|laravel[-_])", re.I)
DERIVED = {
    "openrust-inertia-core": "@inertiajs/core",
    "openrust-inertia-react": "@inertiajs/react",
    "openrust-inertia-vite": "@inertiajs/vite",
    "openrust-precognition-client": "laravel-precognition",
}


def entries(value):
    if isinstance(value, str):
        yield value.removeprefix("./")
    else:
        for item in value.values() if isinstance(value, dict) else value:
            yield from entries(item)


def frontend(root):
    js = root / "resources/js"
    npm = shutil.which("npm")
    if not npm:
        raise RuntimeError("检查前端交付文件需要 npm")
    config = js / ".npmrc"
    if not re.search(r"(?m)^\s*install-links\s*=\s*true\s*$", config.read_text(encoding="utf8")) or \
            subprocess.check_output([npm, "config", "get", "install-links"], cwd=js, encoding="utf8").strip() != "true":
        raise ValueError(f"{config} 需要启用 install-links=true")
    app = json.loads((js / "package.json").read_text(encoding="utf8"))
    deps = app["dependencies"] | app["devDependencies"]
    locked = json.loads((js / "package-lock.json").read_text(encoding="utf8"))["packages"]
    for name, upstream in DERIVED.items():
        directory = root / "vendor" / name
        pkg = json.loads((directory / "package.json").read_text(encoding="utf8"))
        spec = f"file:../../vendor/{name}"
        entry = locked.get(f"node_modules/{name}", {})
        if (deps.get(name) != spec or entry.get("resolved") != spec or pkg["name"] != name
                or entry.get("version") != pkg["version"]):
            raise ValueError(f"{name} 本地依赖与锁文件不匹配")
        notice = (directory / "NOTICE.md").read_text(encoding="utf8")
        if (f"{upstream} {pkg['version']} (MIT)" not in notice
                or not re.search(r"https://github.com/[^\s]+/tree/[a-f0-9]{40}\b", notice)
                or not re.search(r"(?m)^sha512-[A-Za-z0-9+/]{86}==$", notice)):
            raise ValueError(f"{directory}/NOTICE.md 缺少来源、固定提交或完整性摘要")
        packed, = json.loads(subprocess.check_output(
            [npm, "pack", "--dry-run", "--ignore-scripts", "--json"], cwd=directory, encoding="utf8"))
        files = {file["path"] for file in packed["files"] if file["size"]}
        required = {"NOTICE.md", pkg["main"], pkg["types"], *entries(pkg["exports"])}
        if missing := required - files:
            raise ValueError(f"{directory} 分发包缺少 {sorted(missing)}")
        if not any("Copyright" in (directory / file).read_text(encoding="utf8")
                   for file in files & {"LICENSE", "LICENSE.md"}):
            raise ValueError(f"{directory} 分发包缺少 LICENSE 或版权声明")
    for relative in ("openrust-passkeys-client/package.json", "openrust-passkeys-client/package-lock.json",
                     "openrust-passkeys-client/index.js", "openrust-fortify/stubs/starter/passkeys.js",
                     "openrust-fortify/stubs/starter/passkeys.NOTICE"):
        path = root / "vendor" / relative
        if not path.is_file() or not path.stat().st_size:
            raise ValueError(f"缺少通行密钥交付文件 {path}")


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
    frontend(root)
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
