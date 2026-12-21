#!/bin/sh
# 在仅有回环网络的 Linux 容器中准备短期证书。测试入口和预期结果由 Rust 管理。
set -eu
test -n "${CARGO_TARGET_DIR:-}" && test -n "${TMPDIR:-}"
test -r /sys/class/net/lo/flags
for flags in /sys/class/net/*/flags; do
    # Docker Desktop 可能展示未启用的内核隧道设备。按 IFF_UP 判断接口能否转发。
    value=$(cat "$flags")
    if [ "$flags" != /sys/class/net/lo/flags ] && [ "$((value & 1))" -ne 0 ]; then
        echo '请使用 Docker --network none，避免向外部域名发送请求。' >&2
        exit 1
    fi
done
awk 'NR > 1 && $1 != "lo" {exit 1}' /proc/net/route
awk '$NF != "lo" {exit 1}' /proc/net/ipv6_route
umask 077
root=$(mktemp -d "$TMPDIR/otlp-tls.XXXXXXXX")
trap 'rm -f "$root"/*.pem "$root"/server.csr "$root"/extensions && rmdir "$root"' EXIT
export TEST_OTLP_CA="$root/issuer.pem" TEST_OTLP_OTHER_CA="$root/unrelated.pem"
export TEST_OTLP_KEY="$root/server-key.pem" TEST_OTLP_CERT="$root/server.pem"
export TEST_OTLP_ISOLATED=loopback-only
for name in issuer unrelated; do
    openssl req -x509 -nodes -newkey ec -pkeyopt ec_paramgen_curve:P-256 \
        -subj "/CN=fixture-$name" -days 1 -addext basicConstraints=critical,CA:TRUE \
        -keyout "$root/$name-key.pem" -out "$root/$name.pem"
done
openssl req -new -nodes -newkey ec -pkeyopt ec_paramgen_curve:P-256 \
    -subj /CN=otlp-collector.fixture.test -keyout "$TEST_OTLP_KEY" -out "$root/server.csr"
cat >"$root/extensions" <<'EOF'
basicConstraints=critical,CA:FALSE
extendedKeyUsage=serverAuth
subjectAltName=DNS:otlp.nr-data.net,DNS:otlp.eu01.nr-data.net,DNS:otlp.jp.nr-data.net,DNS:gov-otlp.nr-data.net,DNS:otlp-collector.fixture.test
EOF
openssl x509 -req -days 1 -set_serial 1 -in "$root/server.csr" -CA "$TEST_OTLP_CA" \
    -CAkey "$root/issuer-key.pem" -extfile "$root/extensions" -out "$TEST_OTLP_CERT"
cargo test --locked --manifest-path tests/acceptance/Cargo.toml --features telemetry-tls \
    --test telemetry -- --exact isolated_tls --nocapture
