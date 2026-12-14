#!/usr/bin/env python3
"""Optional browser check: pip install playwright; playwright install chromium.

Renders the real APT template at / and /klicky/ without signing or publishing anything.
Screenshots go to ignored target/website-review/. No production dependencies.
"""
import importlib.util
import mimetypes
import sys
import tempfile
from functools import partial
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
    ["0.3.0-1", "0.4.0-1", "0.5.0-1", "0.6.0-1", "0.6.1-1", "0.7.0-1", "0.8.0-1", "0.9.0-1"],
    "DBB67AE478D2FFCEC6637B559899E554D3580D8F",
).encode("utf-8")


class Preview(BaseHTTPRequestHandler):
    def __init__(self, *args, directory: Path, **kwargs):
        self.directory = directory.resolve()
        super().__init__(*args, **kwargs)

    def do_GET(self):
        path = unquote(urlsplit(self.path).path)
        if path == "/klicky" or path.startswith("/klicky/"):
            path = path.removeprefix("/klicky")
        asset = (self.directory / path.lstrip("/")).resolve()
        if asset == self.directory:
            asset /= "index.html"
        status = 200
        if not asset.is_relative_to(self.directory) or not asset.is_file():
            asset = self.directory / "404.html"
            status = 404
        content = asset.read_bytes()
        content_type = mimetypes.guess_type(asset)[0] or "application/octet-stream"
        if asset.suffix == ".html":
            content_type += "; charset=utf-8"
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *args):
        pass


def main():
    with tempfile.TemporaryDirectory(prefix="klicky-website-") as directory:
        site = Path(directory)
        apt.copy_site_assets(site)
        (site / "index.html").write_bytes(PAGE)
        apt.version_site_assets(site)
        check_site(site)


def check_site(site: Path):
    output = ROOT / "target/website-review"
    output.mkdir(parents=True, exist_ok=True)
    server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Preview, directory=site))
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        if "--serve" in sys.argv:
            print(f"Preview: http://127.0.0.1:{server.server_port}/klicky/", flush=True)
            print(f"Root layout: http://127.0.0.1:{server.server_port}/", flush=True)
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
            # Check every published page without JavaScript or external navigation.
            link_context = browser.new_context(java_script_enabled=False)
            try:
                link_page = link_context.new_page()
                for prefix in ("", "/klicky"):
                    for filename in ("", "guide.html", "privacy.html", "404.html"):
                        response = link_page.goto(f"http://127.0.0.1:{server.server_port}{prefix}/{filename}")
                        assert response is not None and response.status == 200, filename
                        assert link_page.evaluate("getComputedStyle(document.body).margin === '0px'"), filename
                        assert link_page.evaluate("document.styleSheets[0].cssRules.length > 0"), filename
                        if not filename:
                            link_page.locator(".hero-art").evaluate("img => img.decode()")
                            assert link_page.locator(".hero-art").evaluate("img => img.naturalWidth > 0")
                        for link in link_page.locator("a[href]").all():
                            href = link.get_attribute("href")
                            parsed = urlsplit(href)
                            external = parsed.scheme.lower() in ("https", "http") or href.startswith("//")
                            if parsed.hostname in ("muneer320.github.io", "klicky.muneer320.tech"):
                                external = False
                            if external:
                                assert link.get_attribute("target") == "_blank", href
                                assert {"noopener", "noreferrer"} <= set((link.get_attribute("rel") or "").split()), href
                            else:
                                assert link.get_attribute("target") in (None, "_self"), href
            finally:
                link_context.close()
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
                    assert page.locator('script[src^="assets/site.js?v="]').count() == 1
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
                    assert page.locator(".pack .listen-command .copy").count() == 10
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
            sound_commands = [
                "klicky switch cherrymx-black-pbt",
                "klicky switch cherrymx-black-abs",
                "klicky switch cherrymx-blue-pbt",
                "klicky switch cherrymx-blue-abs",
                "klicky switch cherrymx-brown-pbt",
                "klicky switch cherrymx-brown-abs",
                "klicky switch cherrymx-red-pbt",
                "klicky switch cherrymx-red-abs",
                "klicky switch eg-oreo",
                "klicky switch eg-crystal-purple",
            ]
            assert page.goto(url).status == 200
            assert page.locator(".listen-command code").evaluate_all(
                "codes => codes.map(code => code.textContent.trim())"
            ) == sound_commands
            for button, command in zip(
                page.locator(".listen-command .copy").all(), sound_commands, strict=True
            ):
                command_id = f"switch-command-{command.removeprefix('klicky switch ')}"
                assert button.get_attribute("data-copy") == command_id
                assert page.locator(f"#{command_id}").text_content().strip() == command
                assert button.get_attribute("aria-label") == f"Copy {command}"

            first_pack = page.locator(".pack").first
            first_pack.locator("summary").focus()
            page.keyboard.press("Space")
            page.keyboard.press("Tab")
            copy_button = first_pack.locator(".listen-command .copy").first
            assert copy_button.evaluate("e => e === document.activeElement")
            assert copy_button.evaluate("e => getComputedStyle(e).outlineStyle !== 'none'")
            page.evaluate(
                """() => {
                    window.clipboardWrites = [];
                    Object.defineProperty(navigator, "clipboard", {
                        configurable: true,
                        value: {writeText: async (text) => window.clipboardWrites.push(text)},
                    });
                }"""
            )
            expected_status = "klicky switch cherrymx-black-pbt copied."
            page.keyboard.press("Enter")
            page.wait_for_function(
                "(message) => document.querySelector('#copy-status').textContent === message",
                arg=expected_status,
            )
            page.keyboard.press("Space")
            page.wait_for_function(
                "(message) => document.querySelector('#copy-status').textContent === message",
                arg=expected_status,
            )
            copy_button.click()
            page.wait_for_function(
                "(message) => document.querySelector('#copy-status').textContent === message",
                arg=expected_status,
            )
            assert page.evaluate("window.clipboardWrites") == [
                "klicky switch cherrymx-black-pbt"
            ] * 3

            page.locator(".pack").nth(1).locator("summary").click()
            blue_abs_button = page.locator(
                '[data-copy="switch-command-cherrymx-blue-abs"]'
            )
            blue_abs_button.click()
            page.wait_for_function(
                "() => document.querySelector('#copy-status').textContent === 'klicky switch cherrymx-blue-abs copied.'"
            )
            assert page.evaluate("window.clipboardWrites.at(-1)") == "klicky switch cherrymx-blue-abs"

            page.evaluate(
                """() => Object.defineProperty(navigator, "clipboard", {
                    configurable: true,
                    value: {writeText: async () => { throw new Error("clipboard denied"); }},
                })"""
            )
            page.locator(".pack").nth(4).locator("summary").click()
            fallback_button = page.locator('[data-copy="switch-command-eg-oreo"]')
            fallback_button.click()
            page.wait_for_function(
                "() => document.querySelector('#copy-status').textContent === \"klicky switch eg-oreo selected. Use your browser's Copy command.\""
            )
            assert fallback_button.inner_text() == "Select & copy"
            assert page.evaluate("window.getSelection().toString()") == "klicky switch eg-oreo"

            for width, filename in [
                (1440, "sound-copy-desktop.png"),
                (320, "sound-copy-compact.png"),
            ]:
                page.set_viewport_size({"width": width, "height": 1000})
                assert page.goto(url).status == 200
                for pack in page.locator(".pack").all()[:2]:
                    pack.locator("summary").click()
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                page.locator("#sounds").screenshot(path=str(output / filename))
                print(f"PASS {width}px: sound-copy controls and compact layout")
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

            def check_os_hint(page, name):
                hint = page.locator("#os-hint").inner_text()
                assert hint.startswith(f"{name} selected."), hint

            # Use a consistent platform to verify detection even when CI runs on Linux.
            page.add_init_script('Object.defineProperty(navigator, "userAgentData", {value: {platform: "Windows"}})')
            assert page.goto(url).status == 200
            check_tabs(page, ["os-windows", "windows-store"])
            check_os_hint(page, "Windows")
            page.locator("#os-linux-tab").click()
            check_tabs(page, ["os-linux", "linux-command"])
            check_os_hint(page, "Linux")
            page.keyboard.press("ArrowRight")
            check_tabs(page, ["os-macos", "macos-command"])
            check_os_hint(page, "macOS")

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
                    os_panel = next(panel for panel in expected if panel.startswith("os-"))
                    check_os_hint(page, page.locator(f"#{os_panel}-tab").inner_text())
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
            assert page.goto(f"http://127.0.0.1:{server.server_port}/#windows-scoop").status == 200
            check_tabs(page, ["os-windows", "windows-scoop"])
            check_os_hint(page, "Windows")
            page.locator("#install").screenshot(path=str(output / "install-hint-windows-scoop.png"))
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
