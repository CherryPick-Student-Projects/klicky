#!/usr/bin/env python3
"""Optional browser check: pip install playwright; playwright install chromium.

Renders the real APT template at /klicky/ without signing or publishing anything.
Screenshots go to ignored target/website-review/. No production dependencies.
"""
import importlib.util
import mimetypes
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("apt", ROOT / "scripts/build-apt-repository.py")
apt = importlib.util.module_from_spec(spec)
spec.loader.exec_module(apt)
PAGE = apt.render_index(
    # Release-preview fixtures; publication verifies the complete signed history.
    "https://muneer320.github.io/klicky",
    ["0.3.0-1", "0.4.0-1", "0.5.0-1", "0.6.0-1", "0.6.1-1", "0.7.0-1", "0.8.0-1"],
    "DBB67AE478D2FFCEC6637B559899E554D3580D8F",
).encode("utf-8")


class Preview(BaseHTTPRequestHandler):
    def do_GET(self):
        path = unquote(urlsplit(self.path).path)
        content = PAGE
        content_type = "text/html; charset=utf-8"
        if path != "/klicky/":
            asset = None
            if path in ("/klicky/guide.html", "/klicky/privacy.html",
                        "/klicky/sitemap.xml", "/klicky/robots.txt"):
                asset = ROOT / "packaging/apt" / path.rsplit("/", 1)[1]
            elif path in ("/klicky/install.sh", "/klicky/install.ps1",
                        "/klicky/uninstall.sh", "/klicky/uninstall.ps1"):
                asset = ROOT / "scripts" / path.rsplit("/", 1)[1]
            elif path in ("/klicky/assets/social-preview.png", "/klicky/assets/social-preview.jpg"):
                asset = ROOT / "assets/branding" / path.rsplit("/", 1)[1]
            elif path.startswith("/klicky/assets/branding/"):
                folder = (ROOT / "assets/branding").resolve()
                candidate = (folder / path.removeprefix("/klicky/assets/branding/")).resolve()
                if candidate.is_relative_to(folder):
                    asset = candidate
            elif path.startswith("/klicky/assets/"):
                folder = (ROOT / "assets/website").resolve()
                candidate = (folder / path.removeprefix("/klicky/assets/")).resolve()
                if candidate.is_relative_to(folder):
                    asset = candidate
            if asset is None or not asset.is_file():
                self.send_error(404)
                return
            content = asset.read_bytes()
            content_type = mimetypes.guess_type(asset)[0] or "application/octet-stream"
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *args):
        pass


def main():
    output = ROOT / "target/website-review"
    output.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), Preview)
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        if "--serve" in sys.argv:
            print(f"Preview: http://127.0.0.1:{server.server_port}/klicky/", flush=True)
            print("Press Ctrl+C to stop. Media and installer scripts are served; archive downloads are not.", flush=True)
            try:
                thread.join()
            except KeyboardInterrupt:
                pass
            return
        from playwright.sync_api import sync_playwright

        with sync_playwright() as p:
            browser = p.chromium.launch()
            page = browser.new_page()
            errors = []
            page.on("pageerror", lambda error: errors.append(str(error)))
            page.on("console", lambda message: errors.append(message.text)
                    if message.type == "error" else None)
            url = f"http://127.0.0.1:{server.server_port}/klicky/"
            for theme in ["light", "dark"]:
                page.emulate_media(color_scheme=theme, reduced_motion="reduce")
                for width in [320, 360, 768, 1440]:
                    page.set_viewport_size({"width": width, "height": 1000})
                    assert page.goto(url).status == 200
                    assert page.title() == "Klicky | Free Keyboard Sounds for Windows, macOS & Linux"
                    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                    assert page.locator("h1").count() == 1
                    assert page.locator('script[src="assets/site.js"]').count() == 1
                    assert "{{" not in page.content()
                    for link in page.locator('a[href^="#"]').all():
                        assert page.locator(link.get_attribute("href")).count() == 1
                    page.keyboard.press("Tab")
                    assert page.locator(".skip").evaluate("e => e === document.activeElement")
                    assert page.locator(".skip").bounding_box()["y"] >= 0
                    page.keyboard.press("Enter")
                    for summary in page.locator(".pack summary").all():
                        summary.focus()
                        page.keyboard.press("Space")
                    assert page.locator(".pack[open]").count() == 6
                    assert page.locator(".pack audio[controls]").count() == 10
                    assert page.locator(".pack code").count() == 10
                    assert page.locator("audio[autoplay]").count() == 0
                    assert page.locator(".story-art").evaluate("e => getComputedStyle(e).animationName") == "none"
                    for image in page.locator("img").all():
                        if not image.is_visible():
                            continue
                        image.scroll_into_view_if_needed()
                        image.evaluate("e => e.decode()")
                        assert image.evaluate("e => e.complete && e.naturalWidth > 0")
                    axe = output / "axe.min.js"
                    if axe.exists():
                        page.add_script_tag(path=str(axe))
                        violations = page.evaluate("async () => (await axe.run(document, {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa']}})).violations")
                        assert not violations, [(v["id"], [n["target"] for n in v["nodes"]]) for v in violations]
                    page.evaluate("window.scrollTo(0, 0)")
                    page.screenshot(path=str(output / f"{theme}-{width}.png"), full_page=True)
                    assert page.goto(url + "guide.html").status == 200
                    assert page.locator("h1").count() == 1
                    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                    for link in page.locator('a[href^="#"]').all():
                        assert page.locator(link.get_attribute("href")).count() == 1
                    assert page.locator(".docs-content section").count() >= 16
                    if axe.exists():
                        page.add_script_tag(path=str(axe))
                        violations = page.evaluate("async () => (await axe.run(document, {runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa']}})).violations")
                        assert not violations, [(v["id"], [n["target"] for n in v["nodes"]]) for v in violations]
                    page.screenshot(path=str(output / f"guide-{theme}-{width}.png"), full_page=True)
                    print(f"PASS {theme} {width}px: landing/guide, overflow, anchors, focus, disclosures, images, audio, reduced motion")
            visible = """() => [...document.querySelectorAll('[role=tabpanel]')]
                .filter((panel) => !panel.hidden).map((panel) => panel.id).sort()"""
            tab_state = """() => [...document.querySelectorAll('[data-tabs]')].map((group) => {
                const tabs = [...group.querySelector(':scope > [role=tablist]').children];
                const panels = (list) => list.map((tab) => tab.getAttribute('aria-controls'));
                return {
                    shown: [...group.children].filter((child) =>
                        child.getAttribute('role') === 'tabpanel' && !child.hidden).map((child) => child.id),
                    selected: panels(tabs.filter((tab) => tab.getAttribute('aria-selected') === 'true')),
                    tabbable: panels(tabs.filter((tab) => tab.tabIndex === 0)),
                };
            })"""

            def set_hash(page, fragment):
                # site.js registered its listener first, so it has run when this resolves.
                page.evaluate(
                    """(fragment) => new Promise((resolve) => {
                        addEventListener('hashchange', resolve, {once: true});
                        location.hash = fragment;
                    })""",
                    fragment,
                )

            def check_tabs(page, expected):
                page.wait_for_function(
                    """(expected) => {
                        const shown = [...document.querySelectorAll('[role=tabpanel]')]
                            .filter((panel) => !panel.hidden).map((panel) => panel.id);
                        return expected.every((id) => shown.includes(id));
                    }""",
                    arg=expected,
                    timeout=5000,
                )
                shown = []
                for group in page.evaluate(tab_state):
                    assert len(group["shown"]) == 1, group
                    assert group["shown"] == group["selected"] == group["tabbable"], group
                    shown += group["shown"]
                assert set(expected) <= set(shown), (expected, shown)

            targets = {
                "macos-homebrew": ["macos-homebrew", "os-macos"],
                "windows-scoop": ["os-windows", "windows-scoop"],
                "linux-source": ["linux-source", "os-linux"],
                "os-macos": ["macos-command", "os-macos"],
            }
            for width in [360, 1440]:
                page.set_viewport_size({"width": width, "height": 1000})
                for fragment, expected in targets.items():
                    assert page.goto(url + "guide.html").status == 200
                    assert page.goto(f"{url}#{fragment}").status == 200
                    check_tabs(page, expected)
                    assert page.evaluate("document.activeElement.getAttribute('role') !== 'tab'")
                set_hash(page, "windows-scoop")
                check_tabs(page, ["os-windows", "windows-scoop"])
                set_hash(page, "linux-source")
                check_tabs(page, ["os-linux", "linux-source"])
                page.go_back()
                check_tabs(page, ["os-windows", "windows-scoop"])
                page.go_forward()
                check_tabs(page, ["os-linux", "linux-source"])
                before = page.evaluate(visible)
                for other in ["demo", "sounds", "no-such-id", "%E0%A4%A"]:
                    set_hash(page, other)
                    assert page.evaluate(visible) == before, other
                page.locator("#os-linux-tab").focus()
                page.keyboard.press("ArrowRight")
                assert page.locator("#os-macos-tab").get_attribute("aria-selected") == "true"
                print(f"PASS {width}px: install links select nested tabs, Back/Forward, other anchors")
            page.emulate_media(reduced_motion="no-preference")
            page.set_viewport_size({"width": 1440, "height": 1000})
            page.goto(url)
            assert page.locator(".story-art").evaluate("e => getComputedStyle(e).animationName") == "greeting"
            assert page.locator(".story-art").evaluate("e => getComputedStyle(e).animationIterationCount") == "2"
            assert not errors, errors
            browser.close()
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    print("PASS: no browser console/runtime errors; /klicky/ base path; finite CSS animation")
    print(f"Screenshots: {output}")


if __name__ == "__main__":
    main()
