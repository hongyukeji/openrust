"""核对根应用普通依赖。通过 build_guard 在未执行安装器的隔离源码运行。"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import subprocess
import tomllib

from support.cargo_features import feature_entries

ROOT = Path(__file__).resolve().parents[2]
AWS = {name: {"aws-config", f"aws-sdk-{name}"} for name in ("s3", "sqs", "ses", "sesv2", "dynamodb")}
IMAGE = {"image", "jixel"}
CODECS = IMAGE | {"ravif", "rav1e", "imgalifier-avif"}
DRIVERS = {
    **AWS,
    "bedrock": {"aws-config", "aws-sdk-bedrock", "aws-sdk-bedrockruntime"},
    "inertia": {"openrust-inertia", "openrust-inertia-macros"},
    "sms": {"openrust-sms"},
    "redis": {"redis"},
    "grpc": {"tonic"},
    "image": IMAGE,
    "avif": CODECS,
}
TRACKED = set().union(*DRIVERS.values())
MANIFEST = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
EXTENSION_DEPENDENCIES = {
    name: dependency
    for name, dependency in MANIFEST["dependencies"].items()
    if name.startswith("openrust-")
}
EXTENSIONS = {name: dependency.get("package", name) for name, dependency in EXTENSION_DEPENDENCIES.items()}
EXTENSION_PACKAGES = set(EXTENSIONS.values())


def check(features, expected):
    command = ["cargo", "tree", "--locked", "-p", "openrust", "-e", "normal", "--prefix", "none",
               "--format", "{p}|{f}"]
    if features:
        command.extend(["--features", features])
    lines = subprocess.check_output(command, cwd=ROOT, text=True).splitlines()
    dependencies = {line.split()[0] for line in lines if line}
    framework = next(line for line in lines if line.startswith("openrust-framework "))
    enabled = set(framework.rsplit("|", 1)[1].removesuffix(" (*)").split(","))
    entries = set(feature_entries(MANIFEST["features"], features.split(",") if features else []))
    search = "openrust/search" in entries or "dep:openrust-scout" in entries
    assert ("search" in enabled) == search, (features, "framework search", enabled)
    actual = TRACKED & dependencies
    assert actual == expected, (features, "missing", expected - actual, "unexpected", actual - expected)
    expected_extensions = set()
    for entry in entries:
        dependency = entry.removeprefix("dep:").split("/", 1)[0]
        if dependency in EXTENSIONS:
            expected_extensions.add(EXTENSIONS[dependency])
    if "openrust-evm-wallet-vanity" in expected_extensions:
        expected_extensions.add("openrust-web3")
    actual_extensions = EXTENSION_PACKAGES & dependencies
    assert actual_extensions == expected_extensions, (
        features, "missing extensions", expected_extensions - actual_extensions,
        "unexpected extensions", actual_extensions - expected_extensions,
    )
    print(features or "default", sorted(actual), flush=True)


if __name__ == "__main__":
    features = MANIFEST["features"]
    for name, dependency in EXTENSION_DEPENDENCIES.items():
        assert dependency.get("optional") is True, name
        assert f"dep:{name}" in feature_entries(features, [name.removeprefix("openrust-")]), name

    check("", set())
    for feature, packages in DRIVERS.items():
        check(feature, packages)
    # 完整后台、纯 API 和依赖它的业务模块均启用所有驱动。
    presets = {"admin", "admin-api", "blog", "forum"}
    for feature in sorted(presets):
        check(feature, TRACKED)
    for feature in sorted(features.keys() - DRIVERS.keys() - presets - {"default", "horizon"}):
        check(feature, set())
    check("horizon", {"redis"})
    check("reverb,telescope,redis", {"redis"})
    for feature in ["fortify,sanctum", "fortify,socialite", "ai,image", "ai-gateway,image"]:
        check(feature, IMAGE)
        check(feature + ",avif", CODECS)
    check(",".join(sorted(features.keys() - {"default", "standalone"})), TRACKED)

    # 反查实际消费者，避免工作区内未参与根应用构建的包造成假阳性。
    for selection, package, owner in [
        *((feature, package, "openrust-framework") for feature, packages in AWS.items()
          for package in sorted(packages)),
        ("redis", "redis", "openrust-framework"),
        ("grpc", "tonic", "openrust-framework"),
        ("image", "image", "openrust-framework"),
        ("avif", "ravif", "openrust-framework"),
        ("scout", "openrust-framework", "openrust-scout"),
        ("fortify,sanctum", "image", "openrust-fortify"),
        ("ai-gateway,bedrock", "aws-sdk-bedrockruntime", "openrust-ai"),
        ("avif", "rav1e", "openrust-framework"),
        ("horizon", "redis", "openrust-horizon"),
        ("inertia", "openrust-inertia", "openrust-framework"),
        ("blog", "openrust-admin", "module-blog"),
        ("forum", "openrust-admin", "module-forum"),
    ]:
        command = ["cargo", "tree", "--locked", "-p", "openrust", "-e", "normal",
                   "--features", selection, "--prefix", "none", "-i", package]
        consumers = subprocess.check_output(command, cwd=ROOT, text=True).splitlines()
        names = {line.split()[0] for line in consumers if line}
        assert {package, owner, "openrust"} <= names, (selection, package, names)
        print("reverse", selection, package, owner, flush=True)
