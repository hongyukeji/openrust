"""在临时 SQLite 中串行比较后台分页查询和登录、切页时间。探针仅限隔离制品。"""

import argparse
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter

from admin_articles import Client
from admin_databases import replica
from admin_modes import install


def queries(port):
    client = Client(port, "admin", "/api")
    for path in ["blog-articles", "forum-topics", "roles/members",
                 "blog-articles/options/category_id", "blog-articles/options/tag_ids"]:
        counts = []
        for size in [1, 20, 100]:
            elapsed = []
            samples = []
            for _ in range(6):
                start = perf_counter()
                with client.http.open(client.base + f"{path}?per_page={size}", timeout=10) as response:
                    data = json.load(response)["data"]
                    if path=="blog-articles":
                        assert all(row['cover_id']==row['id'] and 'attachment_ids' not in row for row in data)
                    samples.append(int(response.headers["X-Test-Sql"]))
                elapsed.append(round((perf_counter() - start) * 1000, 2))
                assert len(data["items"] if isinstance(data, dict) else data) == size
            print(path, size, samples, "ms", elapsed, flush=True)
            assert min(samples) > 0 and len(set(samples[1:])) == 1, samples
            counts.append(samples[-1])
        assert len(set(counts)) == 1, (path, counts)

    # 已关联记录的数量可以增加，读取语句数不能随子行或中间表记录线性增加。
    counts = []
    for key, tags, references in [(1, 1, 1), (2, 12, 20)]:
        samples = []
        for _ in range(6):
            with client.http.open(client.base + f"blog-articles/{key}", timeout=10) as response:
                detail = json.load(response)
                samples.append(int(response.headers["X-Test-Sql"]))
            assert len(detail["related"]["tag_ids"]) == tags
            assert detail["related"]["category_id"] == [dict(id=key, label=f"分类 {key}")]
            assert len(detail["data"]["references"]) == references
        print("detail", key, tags, references, samples, flush=True)
        assert min(samples) > 0 and len(set(samples[1:])) == 1, samples
        counts.append(samples[-1])
    assert counts[0] == counts[1], counts


def browser_steps(port):
    from playwright.sync_api import expect, sync_playwright

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        login, listing = [], []
        try:
            for _ in range(5):
                page = browser.new_page(viewport={"width":1440, "height":900}, locale="zh-CN")
                page.goto(f"http://localhost:{port}/admin?locale=zh-Hans")
                page.locator("[autocomplete=username]").fill("admin@example.test")
                page.locator("[autocomplete=current-password]").fill("admin-session-fixture")
                start = perf_counter()
                page.keyboard.press("Enter")
                expect(page.locator(".metrics>a")).to_have_count(6)
                login.append(round((perf_counter() - start) * 1000))
                start = perf_counter()
                page.locator(".metrics>a").filter(has_text="博客草稿").click()
                expect(page.locator("tr[data-row-key]").first).to_be_visible()
                listing.append(round((perf_counter() - start) * 1000))
                page.close()
        finally:
            browser.close()
        print("Chromium", browser.version, "ms", flush=True)
        for name, values in [("login",login), ("listing",listing)]:
            print(name, values, "median", median(values), flush=True)


def run(binary, probe):
    with tempfile.TemporaryDirectory(dir=os.environ["TMPDIR"]) as tmp:
        root, env, sql, _ = install(Path(tmp) / "site")
        def artisan(*command):
            subprocess.run([binary, "artisan", *command], env=env, cwd=root,
                           stdout=subprocess.DEVNULL, check=True, timeout=60)

        artisan("migrate", "--force")
        sql("INSERT INTO users(name,email,password) VALUES ('Fixture','admin@example.test',"
            "'$2y$04$NiFeH4RpBAK.Tren4LgyiuuCBTXFHvWablgIKzxOLkEgC11QG0rO2')")
        artisan("admin:user", "1")
        for i in range(100):
            sql(f"INSERT INTO users(name,email,password) VALUES ('Reader {i}','u{i}@example.test','disabled')")
            sql(f"INSERT INTO blog_articles(author_id,title,content) VALUES (1,'文章 {i}','正文')")
            sql(f"INSERT INTO forum_topics(author_id,title,content,kind) VALUES (1,'帖子 {i}','回复','discussion')")
            key = i + 1
            sql(f"INSERT INTO blog_categories(author_id,name) VALUES (1,'分类 {key}')")
            sql(f"INSERT INTO blog_tags(author_id,name) VALUES (1,'标签 {key}')")
            sql(f"UPDATE blog_articles SET category_id={key} WHERE id={key}")
            sql(f"INSERT INTO blog_article_tag(article_id,tag_id) VALUES ({key},{key})")
            sql(f"INSERT INTO blog_references(article_id,position,title,kind) VALUES ({key},1,'书名','book')")
        for i in range(3, 14):
            sql(f"INSERT INTO blog_article_tag(article_id,tag_id) VALUES (2,{i})")
        for i in range(2, 21):
            sql(f"INSERT INTO blog_references(article_id,position,title,kind) VALUES (2,{i},'附录 {i}','book')")
        with replica(binary, root, env) as port:
            browser_steps(port)
        # 只对数据库探针构造每行不同的图片引用，避免浏览器访问合成路径。
        sql("INSERT INTO admin_media(id,user_id,name,path,mime,bytes) "
            "SELECT id,1,title,'cover-'||id,'image/png',42 FROM blog_articles")
        sql("INSERT INTO admin_media_references(settings_group,field_name,media_id) "
            "SELECT '@r:blog-articles:cover_id:'||id,CAST(id AS TEXT),id FROM blog_articles")
        with replica(probe, root, env) as port:
            queries(port)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--probe", type=Path, required=True)
    args = parser.parse_args()
    run(args.binary.resolve(), args.probe.resolve())
