"""验收预览站或隔离安装的工作台、用户目录和业务编辑器。"""

import argparse
import base64
import os
import re
import subprocess
import tempfile
from pathlib import Path

from playwright.sync_api import expect, sync_playwright


def capture(browser, base, output, width):
    page = browser.new_page(viewport={"width": width, "height": 900}, locale="zh-CN")
    page.set_default_timeout(10000)
    page.goto(base + "?locale=zh-Hans")
    page.locator("[autocomplete=username]").fill("admin@example.test")
    page.locator("[autocomplete=current-password]").fill("admin-session-fixture")
    page.keyboard.press("Enter")
    expect(page.locator(".legend a").first).to_be_visible()

    def snapshot(name):
        page.wait_for_load_state("networkidle")
        page.screenshot(path=output / f"{name}-{width}.png", animations="disabled")
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), (name, width)

    snapshot("dashboard")
    expect(page.locator(".last-login a")).to_be_visible()
    ring = page.locator(".distribution-body > .ring").bounding_box()
    assert ring and abs(ring["width"] - ring["height"]) < 1, ring
    page.goto(base + "/roles?tab=members")
    expect(page.locator(".member-grid tr[data-row-key]").first).to_be_visible()
    if width >= 1200:
        expect(page.locator(".member-tree")).to_be_visible()
        buttons = page.locator(".member-buttons button").all()
        assert len(buttons) >= 2
        assert len({round(b.bounding_box()["y"]) for b in buttons}) == 1
    else:
        expect(page.locator(".member-tree")).to_be_hidden()
    snapshot("users")
    toggle = page.locator(".member-expand")
    if width < 768:
        expect(toggle).to_have_accessible_name("筛选")
        toggle.click()
        expect(page.locator(".member-group-filter")).to_be_visible()
        toggle.click()
        expect(page.locator(".member-group-filter")).to_be_hidden()
    else:
        expect(toggle).to_be_hidden()
        expect(page.locator(".member-group-filter")).to_be_visible()
    page.goto(base + "/articles?edit=new")
    page.get_by_role("textbox", name="正文").fill("## 初夏的城市漫步\n\n从河岸到老街，记录沿途的小店与街景。")
    page.locator("input#title").fill("周末手记 ｜ 从河岸走到老街")
    snapshot("editor")
    save = page.locator(".editor-actions button[type=submit]")
    expect(save).to_be_in_viewport(ratio=1)
    print(width, "PASS", flush=True)
    page.close()


def account_appearance(browser, base):
    """同一个浏览器依次登录两人，用户切换时不沿用主题、布局或折叠状态。"""
    with browser.new_context(locale="en-US", color_scheme="light", viewport={"width":1440, "height":900}) as context:
        page=context.new_page()
        page.set_default_timeout(10000)
        page.goto(base+"?locale=en&tab=preferences")

        def login(name):
            page.locator("[autocomplete=username]").fill(name+"@example.test")
            page.locator("[autocomplete=current-password]").fill("admin-session-fixture")
            page.keyboard.press("Enter")
            expect(page.locator(".personal-layout")).to_be_visible()
            expect(page.locator(".personal-name")).to_have_text("管理员" if name=="admin" else "作者")

        def logout():
            page.locator("header .personal").click()
            page.get_by_text("Sign out",exact=True).click()
            expect(page.locator("[autocomplete=username]")).to_be_visible()

        def defaults():
            expect(page.locator(".ant-app.dark")).to_have_count(0)
            expect(page.locator(".page-tabs")).to_be_visible()
            expect(page.locator("header .ant-breadcrumb")).to_be_visible()
            expect(page.locator(".rail")).to_have_css("width","220px")
            expect(page.locator(".rail .ant-menu-dark").first).to_be_visible()

        def custom():
            expect(page.locator(".ant-app.dark")).to_be_visible()
            expect(page.locator(".page-tabs")).to_have_count(0)
            expect(page.locator("header .ant-breadcrumb")).to_have_count(0)
            expect(page.locator(".rail")).to_have_css("width","64px")

        page.evaluate("""() => {
            localStorage.setItem('openrust.admin.accent./admin.1', '#00a870')
            localStorage.setItem('openrust.admin.theme./other.2', 'dark')
        }""")
        login("admin")
        expect(page.locator(".ant-app")).to_have_css("--accent","#00a870")
        defaults()
        prefs=page.locator("form:has(.personal-layout)")
        prefs.get_by_text("Dark mode",exact=True).click()
        switches=prefs.get_by_role("switch")
        expect(switches).to_have_count(3)
        for item in switches.all():
            item.click()
        page.locator("header .crumbs>button").click()
        custom()
        page.reload()
        expect(prefs).to_be_visible()
        custom()
        logout()
        login("author")
        expect(page.locator(".ant-app")).not_to_have_css("--accent","#00a870")
        defaults()
        prefs.get_by_text("Top menu",exact=True).click()
        expect(page.locator(".top-layout")).to_be_visible()
        logout()
        login("admin")
        custom()
        prefs.get_by_role("button",name="Restore defaults").click()
        defaults()
        logout()
        login("author")
        expect(page.locator(".top-layout")).to_be_visible()
        prefs.get_by_role("button",name="Restore defaults").click()
        defaults()
        assert page.evaluate("localStorage.getItem('openrust.admin.accent./admin.1')") is None
        assert page.evaluate("localStorage.getItem('openrust.admin.theme./other.2')")=="dark"
        page.add_init_script("""Object.defineProperty(window,'localStorage',{
            get(){throw new DOMException('Storage unavailable','SecurityError')}
        })""")
        held=[]
        account_url = re.compile(r"/api/admin/v1/me(?:\?.*)?$")
        page.route(account_url, lambda route: held.append(route), times=1)
        with page.expect_request(account_url):
            page.reload()
        expect(page.locator(".workspace")).to_be_visible()
        expect(prefs).to_have_count(0)
        held[0].continue_()
        expect(prefs).to_be_visible()
        prefs.get_by_text("Dark mode",exact=True).click()
        expect(page.locator(".ant-app.dark")).to_be_visible()
        page.reload()
        expect(prefs).to_be_visible()
        defaults()
        print("Appearance defaults, per-account persistence, logout, switch and reset PASS",flush=True)


def first_admin(binary, path):
    from modes import install

    root, env, sql, _ = install(path)

    def artisan(*args):
        subprocess.run([binary, "artisan", *args], cwd=root, env=env,
                       stdout=subprocess.DEVNULL, check=True, timeout=60)

    artisan("migrate", "--force")
    sql("INSERT INTO users(name,email,password) VALUES ('管理员','admin@example.test',"
        "'$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
    artisan("admin:user", "1")
    return root, env, sql, artisan


def fresh_install(browser, binary, output):
    from articles import Client
    from databases import replica
    # 登录计数也属于站点状态，换账号测试单独使用一个空站。
    with tempfile.TemporaryDirectory(dir=os.environ["TMPDIR"]) as tmp:
        root, env, sql, _ = first_admin(binary, Path(tmp) / "shared")
        sql("INSERT INTO users(name,email,password) SELECT '作者','author@example.test',password FROM users WHERE id=1")
        with replica(binary, root, env) as port:
            admin = Client(port, "admin", "/api")
            role = admin.call("roles", "POST", {"name":"作者","abilities":["admin.access","blog.article.view_any"]}, 201)["data"]["id"]
            admin.call(f"roles/{role}/users/2", "PUT", {}, 204)
            account_appearance(browser, f"http://localhost:{port}/admin")

    with tempfile.TemporaryDirectory(dir=os.environ["TMPDIR"]) as tmp:
        root, env, sql, artisan = first_admin(binary, Path(tmp) / "fresh")
        with replica(binary, root, env) as port:
            base = f"http://localhost:{port}/admin"

            def enter(name, width):
                page = browser.new_page(viewport={"width":width, "height":900}, locale="zh-CN")
                page.set_default_timeout(10000)
                page.goto(base + "?locale=zh-Hans")
                page.locator("[autocomplete=username]").fill(name + "@example.test")
                page.locator("[autocomplete=current-password]").fill("admin-session-fixture")
                page.keyboard.press("Enter")
                expect(page.locator(".workspace")).to_be_visible()
                return page

            def snapshot(page, label, width):
                page.wait_for_load_state("networkidle")
                page.screenshot(path=output / f"{label}-{width}.png", animations="disabled")
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), (label, width)

            for width in [1440, 390]:
                page = enter("admin", width)
                cards = page.locator(".metrics>a")
                expect(cards).to_have_count(6)
                snapshot(page, "first-login", width)
                tops = [round(c.bounding_box()["y"]) for c in cards.all()]
                assert len(set(tops)) == (1 if width == 1440 else 3), tops
                page.goto(base + "/roles?tab=members")
                expect(page.locator(".member-grid")).to_be_visible()
                expect(page.locator(".member-grid tr[data-row-key]")).to_have_count(0)
                snapshot(page, "empty-users", width)
                page.close()

            sql("INSERT INTO users(name,email,password) SELECT '作者','author@example.test',password FROM users WHERE id=1")
            admin = Client(port, "admin", "/api")
            role = admin.call("roles", "POST", {
                "name":"作者", "abilities":["admin.access", "blog.article.view_any",
                    "blog.article.view", "blog.article.create", "blog.article.update"],
            }, 201)["data"]["id"]
            admin.call(f"roles/{role}/users/2", "PUT", {}, 204)
            author = Client(port, "author", "/api")
            entries = {m["resource"] for m in author.call("menus")["data"]}
            assert "blog-articles" in entries and not entries.intersection({"forum-topics","roles"}), entries
            author.call("schemas/forum-topics", expected=403)
            author.call("roles/members", expected=403)
            for width in [1440, 390]:
                page = enter("author", width)
                snapshot(page, "author-home", width)
                start = page.locator(".start-resource")
                expect(start).to_contain_text("博客草稿")
                start.click()
                expect(page).to_have_url(re.compile(r"/blog-articles\?.*edit=new"))
                page.locator("input#title").fill("雨后初晴，沿江步行指南")
                page.locator("#summary").fill("从老码头到滨江公园，全程约三公里。")
                page.locator("textarea:visible").first.fill("从清晨的渡口出发，沿着江岸向北走。")
                expect(page.locator(".editor-actions button[type=submit]")).to_be_in_viewport(ratio=1)
                snapshot(page, "author-blog", width)
                page.close()
            read_only = ["admin.access", "blog.article.view_any", "blog.article.view"]
            admin.call(f"roles/{role}", "PUT", {"name":"作者", "abilities":read_only})
            page = enter("author", 1440)
            expect(page.locator(".distribution .more")).to_be_visible()
            expect(page.locator(".start-resource")).to_have_count(0)
            page.close()
            author.call("blog-articles","POST",{"title":"拒绝","content":"只读"},403)
            admin.call(f"roles/{role}/users/2", "DELETE", {}, 204)
            author.call("blog-articles", expected=403)
            assert sql("SELECT count(*) FROM blog_articles") == ["0"]
            print("Fresh site, author navigation, editor, revocation PASS", flush=True)

            logo = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
            (root / "public").mkdir(exist_ok=True)
            (root / "public/logo.png").write_bytes(logo)
            for group, changes in [
                ("website", {"name":"山海书局", "logo":"/logo.png"}),
                ("ui_brand", {"title":"山海编辑部", "logo":"/logo.png"}),
            ]:
                path = "settings/" + group
                original = admin.call(path)["data"]["values"]
                admin.call(path, "PATCH", {"original":original, "values":changes}, 204)

            new_password = "Temporary-Admin9!"
            admin.call("me/password", "PUT", {
                "current_password":"admin-session-fixture", "password":new_password,
                "password_confirmation":new_password,
            }, 204)
            admin.call("me", expected=401)
            admin.token = admin.call("session")["data"]["csrf_token"]
            result = admin.call("login", "POST", {"email":"admin@example.test","password":new_password})
            admin.token = result["data"]["csrf_token"]
            todo = {"title":"复核站点标识","priority":"urgent","status":"pending"}
            record = admin.call("todos", "POST", todo, 201)["data"]["id"]
            ledger = sql("SELECT migration FROM migrations ORDER BY id")

        # 使用同一宿主根目录与数据库，换端口重启，重新登录后从服务端读取。
        artisan("migrate", "--force")
        assert ledger == sql("SELECT migration FROM migrations ORDER BY id")
        with replica(binary, root, env) as port:
            base = f"http://localhost:{port}/admin"
            page = browser.new_page(viewport={"width":1440, "height":900}, locale="zh-CN")
            page.set_default_timeout(10000)
            page.goto(base + "?locale=zh-Hans")
            expect(page.locator("#admin")).to_have_attribute("data-logo","/logo.png")
            assert page.request.get(f"http://localhost:{port}/logo.png").body() == logo
            page.locator("[autocomplete=username]").fill("admin@example.test")
            page.locator("[autocomplete=current-password]").fill(new_password)
            page.keyboard.press("Enter")
            expect(page.locator(".workspace")).to_be_visible()
            expect(page.get_by_text(todo["title"], exact=True).first).to_be_visible()

            def read(path):
                response = page.request.get(f"http://localhost:{port}/api/admin/v1/{path}",
                                            headers={"Accept":"application/json"})
                assert response.status == 200, (path, response.status)
                return response.json()["data"]

            assert read("settings/website")["values"]["name"] == "山海书局"
            assert read("settings/ui_brand")["values"]["title"] == "山海编辑部"
            assert read(f"todos/{record}")["title"] == todo["title"]
            for event in ["admin.api.settings.website.update", "admin.api.settings.ui_brand.update",
                          "admin.api.password.update"]:
                rows = read("audit?event=" + event)["items"]
                assert any(r["event"] == event and r["status"] == 204 for r in rows), (event, rows)
                assert new_password not in str(rows) and "admin-session-fixture" not in str(rows)
            page.close()
            print("Re-login, branding, task and audit after restart PASS", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--port", type=int)
    source.add_argument("--binary", type=Path)
    args = parser.parse_args()
    directory = Path("target/tmp/admin-layout")
    directory.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as playwright:
        chromium = playwright.chromium.launch()
        try:
            if args.binary:
                fresh_install(chromium, args.binary.resolve(), directory)
            else:
                for size in [1440, 390, 1024, 768]:
                    capture(chromium, f"http://localhost:{args.port}/admin", directory, size)
        finally:
            chromium.close()
