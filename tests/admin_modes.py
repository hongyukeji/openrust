"""在隔离源码中重编后台各预设，验证模块单开和同一宿主的停用、恢复。"""
import os
from pathlib import Path
import subprocess
import tempfile
import urllib.error
import urllib.request

from admin_articles import Client
from admin_databases import database, replica


RESOURCES = {"blog": "blog-articles", "forum": "forum-topics"}


def install(root, driver='sqlite'):
    root.mkdir()
    params, sql, tables = database(driver, root)
    assert not sql(tables)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV="testing", APP_KEY="a" * 32,
               APP_URL="http://localhost", APP_HOST="127.0.0.1", DB_CONNECTION=driver,
               DB_URL="", DATABASE_URL="", DB_PREFIX="", SESSION_DRIVER="file",
               CACHE_STORE="file", QUEUE_CONNECTION="sync", BCRYPT_ROUNDS="4", **params)
    return root, env, sql, tables


def check(binary, host, features, retained):
    root, env, sql, tables = host

    def artisan(*command):
        return subprocess.check_output([binary, "artisan", *command], cwd=root, env=env,
                                       text=True, timeout=60)

    modules = set(features) & RESOURCES.keys()
    artisan("package:discover")
    artisan("migrate", "--force")
    before = sql("SELECT migration FROM migrations ORDER BY id")
    artisan("migrate", "--force")
    assert before == sql("SELECT migration FROM migrations ORDER BY id")
    if not sql("SELECT id FROM users"):
        sql("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test',"
            "'$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
        artisan("admin:user", "1")
    routes = artisan("route:list")
    with replica(binary, root, env) as port:
        for path in ["/admin", "/vendor/admin/admin.js"]:
            try:
                with urllib.request.urlopen(f"http://localhost:{port}{path}", timeout=10) as response:
                    assert "admin" in features and response.status == 200 and response.read()
            except urllib.error.HTTPError as error:
                assert "admin" not in features and error.code == 404, (features, path, error)
        client = Client(port, "admin", "/api")
        menu = {item["resource"] for item in client.call("menus")["data"]}
        for module, resource in RESOURCES.items():
            enabled = module in modules
            assert (resource in menu) == enabled, (features, menu)
            assert ("/admin/v1/" + resource in routes) == enabled
            table = resource.replace("-", "_")
            assert (table in sql(tables)) == (enabled or module in retained)
            if module == "blog":
                assert ("blog_article_revisions" in sql(tables)) == (enabled or module in retained)
                if module in retained:
                    assert sql("SELECT content FROM blog_article_revisions") == ["保留正文"]
            if enabled:
                if module not in retained:
                    draft = dict(title=module, content="保留正文")
                    if module == "forum":
                        draft["kind"] = "discussion"
                    retained[module] = client.call(resource, "POST", draft, 201)["data"]["id"]
                row = client.call(f"{resource}/{retained[module]}")["data"]
                if module == "blog":
                    blocks = client.call(f"{resource}/{retained[module]}?blocks=1")["blocks"]
                    assert blocks[0]["items"][0][0] == "#1"
                assert row["revision"] == 1
                assert row["title"] == module and row["content"] == "保留正文"
            if module in retained:
                assert sql(f"SELECT title FROM {table}") == [module]
    print(root.name, features, "PASS", flush=True)


def run():
    target = Path(os.environ["CARGO_TARGET_DIR"])
    binary = target / "debug" / ("main.exe" if os.name == "nt" else "main")
    with tempfile.TemporaryDirectory(dir=os.environ["TMPDIR"]) as work:
        root = Path(work)
        shared = install(root / "shared")
        retained = {}
        for mode in ["admin-api", "blog", "forum", "admin,blog,forum", "admin", "admin,blog,forum"]:
            subprocess.run(["cargo", "build", "--locked", "-p", "openrust", "--features", mode],
                           check=True)
            features = mode.split(",")
            if mode in ("admin-api", "blog", "forum"):
                check(binary, install(root / mode), features, {})
            else:
                check(binary, shared, features, retained)


if __name__ == "__main__":
    run()
