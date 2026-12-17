"""在 mysql_acceptance.py 或 postgres_acceptance.py 的独立数据库内运行 Search 和 Scout。"""

import os
import subprocess
import sys


def main(driver, search, write_sync, scout):
    backend = {"mysql": "MYSQL", "pgsql": "POSTGRES"}[driver]
    if not os.environ.get(f"ACCEPTANCE_{backend}_CONTAINER") or os.environ.get(f"REQUIRE_{backend}") != "1":
        raise RuntimeError("搜索验收需要独立数据库容器")
    url = os.environ[f"TEST_{backend}_URL"]
    env = dict(os.environ, SCOUT_TEST_DRIVER=driver, TEST_SEARCH_EXPRESSION_DRIVER=driver,
               REQUIRE_SEARCH_EXPRESSION="1", TEST_SEARCH_EXPRESSION_URL=url)
    env[f"TEST_SEARCH_{backend}_URL"] = url
    env[f"REQUIRE_SEARCH_{backend}"] = "1"

    def run(expected, *args):
        result = subprocess.run(args, env=env, timeout=180, stdout=subprocess.PIPE, text=True)
        print(result.stdout, flush=True)
        result.check_returncode()
        assert f"test result: ok. {expected} passed;" in result.stdout, args

    run(3 if driver == "mysql" else 6, search, backend.lower() + "_",
        "public_search_matches_ranks_and_uses_the_http_consumer")
    run(1, write_sync, "--exact", backend.lower() + "_model_write_sync")
    run(3, scout, "--test-threads=1", "--exact",
        "scout_database_driver_filters_ranks_and_paginates_in_sql",
        "observer_waits_for_outer_commit_discards_rollback_and_tracks_soft_delete_lifecycle",
        "native_queue_reloads_latest_models_deletes_tombstones_and_import_commands_use_chunks")


if __name__ == "__main__":
    main(*sys.argv[1:])
