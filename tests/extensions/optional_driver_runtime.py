"""在 Unix 上同时启用 LR-01-B3 驱动，使用同一组 Cargo 产物运行隔离验收。"""

import json
from pathlib import Path
import subprocess
import sys

FEATURES = "redis,s3,sqs,ses,sesv2,dynamodb,grpc,avif,search,scout"
FIXTURES = {
    "redis_cache": "cache",
    "dynamodb": "cache",
    "s3": "filesystem_s3",
    "sqs": "queues",
}
FIXTURE_PATHS = {
    "redis_cache": "cache/redis_cache_acceptance.py",
    "s3": "storage/s3_acceptance.py",
    "sqs": "queues/sqs_acceptance.py",
    "dynamodb": "cache/dynamodb_acceptance.py",
}
CASES = {
    "configuration": (1, ["application_configuration_loads_all_sections_and_typed_overrides"]),
    "config_cache": (5, []),
    "grpc": (5, []),
    "images": (28, []),
    "image_limits": (4, []),
    "cloud": (3, ["sqs"]),
    "queue_worker": (1, ["sqs"]),
    "mail_notifications": (3, ["ses_transports_resolve", "artisan_delivers_through_ses_v2",
                                "mail_provider_adapters_and_composites"]),
    "search": (4, ["sqlite_indexed_search", "model_search_paginates", "model_search_respects",
                   "typed_search_controls"]),
    "search_write_sync": (1, ["sqlite_model_write_sync"]),
    "integration": (3, ["scout_database_driver_filters", "observer_waits_for_outer_commit",
                        "native_queue_reloads_latest_models"]),
}


def main():
    command = ["cargo", "test", "--locked", "--quiet", "--no-run", "--message-format=json-render-diagnostics",
               "-p", "openrust", "-p", "openrust-framework", "-p", "openrust-scout", "--features", FEATURES]
    for target in sorted(set(FIXTURES.values()).union(CASES)):
        command.extend(["--test", target])
    output = subprocess.check_output(command, text=True)
    binaries = {}
    for line in output.splitlines():
        item = json.loads(line)
        if item.get("executable") and "test" in item["target"]["kind"]:
            binaries[item["target"]["name"]] = item["executable"]
    for fixture, target in FIXTURES.items():
        script = Path(__file__).parents[1] / FIXTURE_PATHS[fixture]
        subprocess.run([sys.executable, "-B", script, binaries[target]], check=True)
    for target, (count, filters) in CASES.items():
        print(target, flush=True)
        result = subprocess.run([binaries[target], *filters], stdout=subprocess.PIPE, text=True, timeout=240)
        print(result.stdout, flush=True)
        result.check_returncode()
        assert f"test result: ok. {count} passed;" in result.stdout, target


if __name__ == "__main__":
    main()
