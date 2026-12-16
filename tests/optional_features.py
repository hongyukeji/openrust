"""核对根应用普通依赖。通过 build_guard 在未执行安装器的隔离源码运行。"""

import subprocess
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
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


def check(features, expected):
    command = ["cargo", "tree", "--locked", "-p", "openrust", "-e", "normal", "--prefix", "none"]
    if features:
        command.extend(["--features", features])
    lines = subprocess.check_output(command, cwd=ROOT, text=True).splitlines()
    dependencies = {line.split()[0] for line in lines if line}
    actual = TRACKED & dependencies
    assert actual == expected, (features, "missing", expected - actual, "unexpected", actual - expected)
    print(features or "default", sorted(actual), flush=True)


if __name__ == "__main__":
    check("", set())
    for feature, packages in DRIVERS.items():
        check(feature, packages)
    features = tomllib.loads((ROOT / "Cargo.toml").read_text())["features"]
    for feature in sorted(features.keys() - DRIVERS.keys() - {"default", "horizon"}):
        check(feature, set())
    check("horizon", {"redis"})
    check("reverb,telescope,redis", {"redis"})
    for feature in ["fortify,sanctum", "fortify,socialite", "ai,image", "ai-gateway,image"]:
        check(feature, IMAGE)
        check(feature + ",avif", CODECS)
    check(",".join(sorted(features.keys() - {"default", "standalone"})), TRACKED)

    # 反查实际消费者，避免工作区内未参与根应用构建的包造成假阳性。
    for selection, package, owner in [
        ("fortify,sanctum", "image", "openrust-fortify"),
        ("ai-gateway,bedrock", "aws-sdk-bedrockruntime", "openrust-ai"),
        ("avif", "rav1e", "openrust-framework"),
        ("horizon", "redis", "openrust-horizon"),
        ("inertia", "openrust-inertia", "openrust-framework"),
    ]:
        command = ["cargo", "tree", "--locked", "-p", "openrust", "-e", "normal",
                   "--features", selection, "--prefix", "none", "-i", package]
        consumers = subprocess.check_output(command, cwd=ROOT, text=True).splitlines()
        names = {line.split()[0] for line in consumers if line}
        assert {package, owner, "openrust"} <= names, (selection, package, names)
        print("reverse", selection, package, owner, flush=True)
