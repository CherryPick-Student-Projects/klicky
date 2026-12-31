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


def check_native_share(page, panel, link, shared_url):
    # Log invocation order before the first microtask, independent of permissions.
    page.evaluate(
        """() => {
            window.shareLog = [];
            Object.defineProperty(navigator, "canShare", {
                configurable: true, value: () => window.shareMode !== "unsupported",
            });
            Object.defineProperty(navigator, "share", {
                configurable: true, value: async data => {
                    shareLog.push(["share", data]);
                    queueMicrotask(() => shareLog.push(["tick"]));
                    if (shareMode === "cancel") throw new DOMException("closed", "AbortError");
                    if (shareMode === "reject") throw new Error("denied");
                },
            });
            Object.defineProperty(navigator, "clipboard", {
                configurable: true, value: {writeText: async url => {
                    shareLog.push(["copy", url]);
                    if (window.denyCopy) throw new Error("denied");
                }},
            });
        }"""
    )
    title = "Klicky · Cherry MX Black · ABS keycaps"
    copied = "Preview link copied."
    manual = "Use Copy link to copy the preview URL."
    address = "Copy the preview link from the address bar."
    initial = page.url
    assert link.evaluate("""node => {
        let native;
        node.addEventListener("click", event => {
            native = !event.defaultPrevented;
            event.preventDefault();
        }, {once: true});
        node.dispatchEvent(new MouseEvent("click", {ctrlKey: true, cancelable: true}));
        return native && !shareLog.length;
    }""")
    for mode, denied, message in [
        ("success", False, copied),
        ("cancel", False, copied),
        ("reject", False, copied),
        ("unsupported", False, copied),
        ("success", True, manual),
        ("cancel", True, manual),
        ("reject", True, address),
    ]:
        page.evaluate(
            """([mode, denied]) => {
                window.shareMode = mode;
                window.denyCopy = denied;
                shareLog.length = 0;
                document.querySelector("#copy-status").textContent = "";
            }""",
            [mode, denied],
        )
        link.press("Enter")
        page.wait_for_function("msg => document.querySelector('#copy-status').textContent === msg", arg=message)
        calls = [["copy", shared_url]]
        if mode != "unsupported":
            calls = [["share", {"title": title, "url": shared_url}], *calls, ["tick"]]
        assert page.evaluate("shareLog") == calls
        assert page.url == (shared_url if message == address else initial)
        assert link.inner_text() == "Share"
        assert link.evaluate("node => document.activeElement === node")
        assert panel.locator("audio").evaluate("a => a.paused && a.currentTime === 0")
        if message == manual:
            page.evaluate("window.denyCopy = false; shareLog.length = 0")
            page.keyboard.press("Tab")
            assert panel.locator(".preview-copy").evaluate("node => document.activeElement === node")
            page.keyboard.press("Enter")
            page.wait_for_function("msg => document.querySelector('#copy-status').textContent === msg", arg=copied)
            assert page.evaluate("shareLog") == [["copy", shared_url]]
            retry = panel.locator(".preview-copy")
            if mode == "cancel":
                page.wait_for_function("link => !link.classList.contains('copied')", arg=link.element_handle())
            assert retry.evaluate("node => document.activeElement === node")
            page.keyboard.press("Tab")
            assert retry.is_hidden()
    print("PASS native preview share, cancellation, rejection, activation and copy retry")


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
                    assert page.locator(".sound-filters").is_visible()
                    assert page.locator("#sound-results").inner_text() == "Showing 6 of 6 packs"
                    search = page.locator("#sound-pack-search")
                    switch_filter = page.locator("#sound-switch-type")
                    search.fill("cherrymx-black-pbt")
                    assert page.locator(".pack:visible").count() == 1
                    assert page.locator(".pack:visible summary").inner_text().strip() == "Cherry MX Black"
                    search.fill("blue")
                    assert page.locator(".pack:visible").count() == 1
                    assert page.locator("#sound-results").inner_text() == "Showing 1 of 6 packs"
                    assert page.locator(".pack:visible summary").inner_text().strip() == "Cherry MX Blue"
                    switch_filter.select_option("clicky")
                    assert page.locator(".pack:visible").count() == 1
                    search.fill("no matching pack")
                    assert page.locator(".pack:visible").count() == 0
                    assert page.locator("#sound-empty").is_visible()
                    assert page.locator("#sound-results").inner_text() == "Showing 0 of 6 packs"
                    assert search.evaluate("e => e === document.activeElement")
                    search.fill("")
                    switch_filter.select_option("linear")
                    assert page.locator(".pack:visible").count() == 2
                    switch_filter.select_option("tactile")
                    assert page.locator(".pack:visible").count() == 1
                    switch_filter.select_option("clicky")
                    assert page.locator(".pack:visible").count() == 1
                    switch_filter.select_option("other")
                    assert page.locator(".pack:visible").count() == 2
                    switch_filter.select_option("all")
                    assert page.locator(".pack:visible").count() == 6
                    assert page.locator("#sound-empty").is_hidden()
                    pauses_other_preview = page.evaluate("""() => {
                        const [first, second] = document.querySelectorAll(".pack audio");
                        const originalPause = second.pause;
                        let calls = 0;
                        second.pause = () => { calls += 1; };
                        first.dispatchEvent(new Event("play"));
                        second.pause = originalPause;
                        return calls;
                    }""")
                    assert pauses_other_preview == 1
                    pauses_hidden_preview = page.evaluate("""() => {
                        const pack = document.querySelector('[data-pack-name~="cherrymx-black-pbt"]');
                        const preview = pack.querySelector("audio");
                        Object.defineProperty(preview, "paused", { configurable: true, get: () => false });
                        Object.defineProperty(preview, "ended", { configurable: true, get: () => false });
                        let calls = 0;
                        preview.pause = () => {
                            calls += 1;
                            Object.defineProperty(preview, "paused", { configurable: true, get: () => true });
                        };
                        const search = document.querySelector("#sound-pack-search");
                        search.value = "blue";
                        search.dispatchEvent(new Event("input", { bubbles: true }));
                        return calls;
                    }""")
                    assert pauses_hidden_preview == 1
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
            assert blue_abs_button.get_attribute("aria-label") == "Copied klicky switch cherrymx-blue-abs"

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
            assert fallback_button.get_attribute("aria-label") == "Select & copy klicky switch eg-oreo"
            page.wait_for_function("button => button.textContent === 'Copy'", arg=fallback_button.element_handle())
            assert fallback_button.get_attribute("aria-label") == "Copy klicky switch eg-oreo"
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
                "windows-winget": ["os-windows", "windows-winget"],
                "linux-source": ["linux-source", "os-linux"],
                "os-macos": ["macos-command", "os-macos"],
            }
            for width in [360, 1440]:
                page.set_viewport_size({"width": width, "height": 1000})
                for fragment, expected in targets.items():
                    assert page.goto(url + "guide.html").status == 200
                    assert page.goto(f"{url}#{fragment}").status == 200
                    check_tabs(page, expected)
                    if fragment == "windows-winget":
                        command = "winget install --id Muneer320.Klicky --exact --source winget"
                        assert page.locator("#install-winget").inner_text() == command
                        button = page.locator('[data-copy="install-winget"]')
                        assert button.is_visible()
                        page.evaluate("""() => Object.defineProperty(navigator, 'clipboard', {
                            configurable: true, value: {writeText: async text => {window.wingetCopy = text;}}
                        })""")
                        button.click()
                        page.wait_for_function("document.querySelector('[data-copy=install-winget]').textContent === 'Copied'")
                        assert page.evaluate("window.wingetCopy") == command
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
            for base in (f"http://127.0.0.1:{server.server_port}/", url):
                for width in (320, 1440):
                    page.emulate_media(color_scheme="light" if base == url else "dark")
                    page.set_viewport_size({"width": width, "height": 1000})
                    slug = "preview-cherrymx-black-abs"
                    shared_url = f"{base}#{slug}"
                    assert page.goto(base + "guide.html").status == 200
                    assert page.goto(shared_url).status == 200
                    panel = page.locator(f"#{slug}")
                    variant = panel.locator("audio")
                    assert panel.evaluate("node => node.closest('details').open")
                    assert variant.is_visible()
                    assert urlsplit(variant.get_attribute("src")).path.endswith("cherrymx-black-abs.mp3")
                    assert page.locator(".pack[open]").count() == 1
                    assert page.evaluate("document.activeElement === document.body")
                    assert page.evaluate(
                        "[...document.querySelectorAll('audio')].every(a => a.paused && a.currentTime === 0)"
                    )
                    assert page.locator(".listen[id^='preview-'] .preview-link").count() == 10
                    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")

                    # Follow a second variant on the same document to exercise hash changes.
                    page.locator("#sound-pack-search").fill("oreo")
                    set_hash(page, "preview-cherrymx-blue-abs")
                    assert page.locator("#preview-cherrymx-blue-abs audio").is_visible()
                    page.go_back()
                    page.wait_for_url(shared_url)
                    assert variant.is_visible()

                    assert page.goto(base + "guide.html").status == 200
                    assert page.goto(base + "#sounds").status == 200
                    page.locator(".pack summary").first.click()
                    link = panel.get_by_role("link", name="Share preview link for Cherry MX Black · ABS keycaps")
                    page.evaluate(
                        """() => {
                            Object.defineProperty(navigator, "share", {configurable: true, value: undefined});
                            window.previewCopies = [];
                            Object.defineProperty(navigator, "clipboard", {
                                configurable: true,
                                value: {writeText: async url => window.previewCopies.push(url)},
                            });
                        }"""
                    )
                    link.focus()
                    bounds = link.bounding_box()
                    assert bounds["height"] >= 40
                    page.keyboard.press("Enter")
                    page.wait_for_function(
                        "() => document.querySelector('#copy-status').textContent === 'Preview link copied.'"
                    )
                    assert link.inner_text() == "Share"
                    assert link.bounding_box() == bounds
                    assert page.evaluate("window.previewCopies") == [shared_url]
                    assert page.url == base + "#sounds"
                    assert link.evaluate("node => document.activeElement === node && node.matches(':focus-visible')")
                    if base == url:
                        panel.screenshot(path=str(output / f"share-preview-{width}.png"))

                    page.evaluate(
                        """() => Object.defineProperty(navigator, "clipboard", {
                            configurable: true,
                            value: {writeText: async () => { throw new Error("clipboard denied"); }},
                        })"""
                    )
                    page.keyboard.press("Enter")
                    page.wait_for_url(shared_url)
                    page.wait_for_function(
                        """() => document.querySelector('#copy-status').textContent
                            === 'Copy the preview link from the address bar.'"""
                    )
                    assert link.inner_text() == "Share"
                    assert link.bounding_box() == bounds
                    assert link.evaluate("node => document.activeElement === node")
                    assert variant.evaluate("audio => audio.paused && audio.currentTime === 0")
                    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                    page.evaluate("history.replaceState(null, '', '#sounds')")
                    check_native_share(page, panel, link, shared_url)
                    assert link.bounding_box() == bounds
                    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                    theme = page.evaluate("matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'")
                    panel.screenshot(path=str(output / f"copy-fallback-{theme}-{width}.png"))
                    print(f"PASS {base} {width}px: preview links, clipboard, focus and no autoplay")

            page.emulate_media(reduced_motion="no-preference")
            page.set_viewport_size({"width": 1440, "height": 1000})
            page.goto(url)
            assert page.locator(".story-art").evaluate("e => getComputedStyle(e).animationName") == "greeting"
            assert page.locator(".story-art").evaluate("e => getComputedStyle(e).animationIterationCount") == "2"
            assert not errors, errors
            no_js_page = browser.new_page(java_script_enabled=False)
            assert no_js_page.goto(url).status == 200
            assert no_js_page.locator(".pack").count() == 6
            assert no_js_page.locator(".pack audio[controls]").count() == 10
            assert no_js_page.locator(".sound-filters").is_hidden()
            assert no_js_page.locator(".sound-grid").is_visible()
            no_js_page.locator(".pack summary").first.click()
            no_js_page.locator(".preview-link").first.click()
            no_js_page.wait_for_url(url + "#preview-cherrymx-black-pbt")
            no_js_page.close()
            browser.close()
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    print("PASS: no browser console/runtime errors; /klicky/ base path; finite CSS animation")
    print(f"Screenshots: {output}")


if __name__ == "__main__":
    main()
