"""从 browser_preview 生成 W01、U01、资源编辑器的布局验收截图。"""

import argparse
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


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--port", type=int, required=True)
    args = parser.parse_args()
    directory = Path("target/tmp/admin-layout")
    directory.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as playwright:
        chromium = playwright.chromium.launch()
        try:
            for size in [1440, 390, 1024, 768]:
                capture(chromium, f"http://localhost:{args.port}/admin", directory, size)
        finally:
            chromium.close()
