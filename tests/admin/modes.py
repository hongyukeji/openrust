"""仅供未迁移的 Admin 场景创建宿主，模式组合由 admin_modes.rs 验证。"""
import os
import subprocess
import urllib.error
import urllib.request

from articles import Client
from databases import database, replica


RESOURCES = {"blog": "blog-articles", "cms": "cms-sections", "forum": "forum-topics"}


def install(root, driver='sqlite'):
    root.mkdir()
    params, sql, tables = database(driver, root)
    assert not sql(tables)
    env = dict(os.environ, APP_BASE_PATH=str(root), APP_ENV="testing", APP_KEY="a" * 32,
               APP_URL="http://localhost", APP_HOST="127.0.0.1", DB_CONNECTION=driver,
               DB_URL="", DATABASE_URL="", DB_PREFIX="", SESSION_DRIVER="file",
               CACHE_STORE="file", QUEUE_CONNECTION="sync", BCRYPT_ROUNDS="4", **params)
    return root, env, sql, tables


def check(binary, host, features, retained, *, extra_fields=None):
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
    if not features:
        routes = artisan("route:list")
        commands = artisan("list")
        assert "/admin/v1/" not in routes and "admin:user" not in commands
        assert not any(table.startswith(("admin_", "blog_", "cms_", "forum_")) for table in sql(tables))
        with replica(binary, root, env) as port:
            for path in ("/admin", "/vendor/admin/admin.js", "/api/admin/v1/session"):
                try:
                    with urllib.request.urlopen(f"http://localhost:{port}{path}", timeout=10):
                        raise AssertionError(path)
                except urllib.error.HTTPError as error:
                    assert error.code == 404, (path, error)
        print("Disabled routes, commands, assets and migrations PASS", flush=True)
        return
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
            if not enabled:
                client.call(resource, expected=404)
            if enabled:
                if module not in retained:
                    body = "description" if module == "cms" else "content"
                    draft = {"title":module, body:"保留正文", **(extra_fields or {}).get(module, {})}
                    if module == "forum":
                        draft["kind"] = "discussion"
                    retained[module] = client.call(resource, "POST", draft, 201)["data"]["id"]
                row = client.call(f"{resource}/{retained[module]}")["data"]
                if module == "blog":
                    blocks = client.call(f"{resource}/{retained[module]}?blocks=1")["blocks"]
                    assert blocks[0]["items"][0][0] == "#1"
                assert row["revision"] == 1
                assert row["title"] == module and row["description" if module == "cms" else "content"] == "保留正文"
            if module in retained:
                assert sql(f"SELECT title FROM {table}") == [module]
    print(root.name, features, "PASS", flush=True)
