#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."

name="openrust-redis-cluster-$(python3 -c 'import secrets; print(secrets.token_hex(8))')"
image=$(docker image inspect redis:8 --format '{{.Id}}')
ports=$(python3 - <<'PY'
import random,socket
picked=[]
for port in random.sample(range(18000,27000), 200):
    try:
        with socket.socket() as sock:
            sock.bind(('127.0.0.1',port))
        picked.append(str(port))
        if len(picked)==10:
            print(' '.join(picked)); break
    except OSError:
        pass
else:
    raise RuntimeError('could not find ten local ports')
PY
)
set -- $ports
first=$1 second=$2 third=$3 fourth=$4 fifth=$5 sixth=$6 standalone=$7 independent=$8 independent_second=$9 independent_third=${10}
fixture=$(mktemp -d "${TMPDIR:?}/redis-cluster.XXXXXXXX")
proxy_pid=
network=

cleanup() {
    if test -n "$proxy_pid"; then
        kill "$proxy_pid" 2>/dev/null || true
        wait "$proxy_pid" 2>/dev/null || true
    fi
    docker stop --time 3 "$name" >/dev/null 2>&1 || true
    if test -n "$network"; then docker network rm "$network" >/dev/null; fi
    python3 - "$fixture" <<'PY_CLEAN'
from pathlib import Path
import sys
fixture = Path(sys.argv[1])
for name in ("ready", "acknowledgment-dropped"):
    (fixture / name).unlink(missing_ok=True)
fixture.rmdir()
PY_CLEAN
    if docker inspect "$name" >/dev/null 2>&1; then return 1; fi
    printf '%s reclaimed\n' "$name"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
# 集群总线仅供同一容器内的节点使用，独占网络只发布本机客户端端口。
network=$(docker network create "$name")
cid=$(docker run --detach --rm --name "$name" --network "$network" --tmpfs /data:rw,size=64m \
    -p "127.0.0.1::$first" -p "127.0.0.1:$second:$second" -p "127.0.0.1:$third:$third" \
    -p "127.0.0.1:$fourth:$fourth" -p "127.0.0.1:$fifth:$fifth" -p "127.0.0.1:$sixth:$sixth" \
    -p "127.0.0.1:$standalone:$standalone" -p "127.0.0.1:$independent:$independent" \
    -p "127.0.0.1:$independent_second:$independent_second" -p "127.0.0.1:$independent_third:$independent_third" \
    --entrypoint /bin/sh "$image" -ec '
    standalone=$1
    shift
    redis-server --port "$standalone" --bind 0.0.0.0 --protected-mode no \
        --requirepass cluster-fixture --save "" --appendonly no &
    bus_config=
    if redis-server --version | grep -Eq "v=8\\.(1[2-9]|[2-9][0-9])\\."; then
        bus_config="--cluster-bus-port-protected-mode no"
    fi
    for port do
        redis-server --port "$port" --bind 0.0.0.0 --protected-mode no --cluster-enabled yes $bus_config \
            --cluster-config-file "/data/nodes-$port.conf" --cluster-announce-ip 127.0.0.1 \
            --requirepass cluster-fixture --masterauth cluster-fixture --cluster-node-timeout 2000 --save "" --appendonly no &
    done
    wait
' redis-fixture "$standalone" "$first" "$second" "$third" "$fourth" "$fifth" "$sixth" \
    "$independent" "$independent_second" "$independent_third")
for port do
    tries=0
    until test "$(docker exec -e REDISCLI_AUTH=cluster-fixture "$cid" redis-cli -p "$port" ping 2>/dev/null)" = PONG; do
        tries=$((tries+1))
        if test "$tries" -ge 40; then
            docker logs --tail 30 "$cid" >&2
            docker exec -e REDISCLI_AUTH=cluster-fixture "$cid" redis-cli -p "$port" ping >&2
            exit 1
        fi
        sleep .2
    done
done
docker exec -e REDISCLI_AUTH=cluster-fixture "$cid" redis-cli --cluster create \
    "127.0.0.1:$first" "127.0.0.1:$second" "127.0.0.1:$third" \
    "127.0.0.1:$fourth" "127.0.0.1:$fifth" "127.0.0.1:$sixth" \
    --cluster-replicas 1 --cluster-yes
docker exec -e REDISCLI_AUTH=cluster-fixture "$cid" redis-cli --cluster create \
    "127.0.0.1:$independent" "127.0.0.1:$independent_second" "127.0.0.1:$independent_third" --cluster-yes
backend=$(docker port "$cid" "$first/tcp")
python3 -B tests/cache/redis_cluster_proxy.py "$first" "${backend##*:}" "$fixture" &
proxy_pid=$!
tries=0
until test -f "$fixture/ready"; do
    kill -0 "$proxy_pid"
    tries=$((tries+1)); test "$tries" -lt 40; sleep .1
done
tries=0
for port in "$first" "$independent"; do
    until docker exec -e REDISCLI_AUTH=cluster-fixture "$cid" redis-cli -p "$port" cluster info | grep 'cluster_state:ok' >/dev/null; do
        tries=$((tries+1)); test "$tries" -lt 40; sleep .2
    done
done
docker exec "$cid" redis-server --version
HORIZON_CLUSTER_TEST_PORTS="$first,$second,$third" \
HORIZON_CLUSTER_TEST_STANDALONE_PORT="$standalone" HORIZON_CLUSTER_TEST_PASSWORD=cluster-fixture \
    cargo test --locked --offline -p openrust-horizon --test cluster \
    redis_cluster_metadata_and_queue_transport_use_public_horizon_consumers -- --ignored --exact
export TEST_REDIS_CLUSTER_PORT="$first" REQUIRE_REDIS_CLUSTER=1
export TEST_REDIS_CLUSTER_CONTAINER="$cid" TEST_REDIS_CLUSTER_FIXTURE="$fixture"
cargo test --features redis --test redis --locked --offline redis_cluster_routes_commands_and_cache_locks_across_shards -- --exact
export TEST_REDIS_CLUSTER_SECOND_PORT="$second"
export TEST_REDIS_INDEPENDENT_CLUSTER_PORT="$independent" TEST_REDIS_CLUSTER_STANDALONE_PORT="$standalone"
cargo test --features redis --test redis --locked --offline redis_cluster_flushes_only_a_separate_lock_database -- --exact
cargo test --features redis --test redis --locked --offline redis_cluster_tags_flush_and_prune -- --exact
cargo test -p openrust-framework --features redis --test throttling --locked --offline redis_cluster_admits_all_named_quotas_atomically -- --exact
cargo test --features redis --test redis --locked --offline redis_cluster_migrates_and_recovers_without_replaying_a_write -- --exact

cargo test -p openrust-framework --features redis --test queue_worker --locked --offline artisan_worker_rate_limits_use_real_redis_cluster -- --exact
