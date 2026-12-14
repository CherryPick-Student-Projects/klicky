#!/usr/bin/env python3
"""Read-only smoke check of published HTML and critical assets."""
import hashlib
from http.client import IncompleteRead
import re
import sys
import time
from urllib.parse import urljoin
from urllib.request import Request, urlopen

BASE = "https://klicky.muneer320.tech/"
ASSET = re.compile(r'(?:src|href|poster)="(assets/[^"?]+)\?v=([0-9a-f]{64})"')


def fetch(url):
    with urlopen(Request(url, headers={"User-Agent": "Klicky-Pages-smoke"}), timeout=20) as response:
        if response.status != 200:
            raise RuntimeError(f"{url}: HTTP {response.status}")
        data = response.read()
        if not data:
            raise RuntimeError(f"{url}: empty response")
        return data, response.headers.get_content_type()


def check():
    checked = set()
    for page in ("", "guide.html", "privacy.html"):
        data, mime = fetch(urljoin(BASE, page))
        if mime != "text/html":
            raise RuntimeError(f"{page}: unexpected MIME {mime}")
        assets = dict(ASSET.findall(data.decode("utf-8")))
        required = {"assets/site.css"}
        if not page:
            required.update(("assets/site.js", "assets/mascot/under-the-keys.webp"))
        if not required <= assets.keys():
            raise RuntimeError(f"{page}: missing versioned critical assets")
        for name in required:
            digest = assets[name]
            url = urljoin(BASE, f"{name}?v={digest}")
            if url in checked:
                continue
            body, mime = fetch(url)
            expected = {"assets/site.css": {"text/css"},
                        "assets/site.js": {"text/javascript", "application/javascript"},
                        "assets/mascot/under-the-keys.webp": {"image/webp"}}[name]
            if mime not in expected or hashlib.sha256(body).hexdigest() != digest:
                raise RuntimeError(f"{url}: unexpected MIME or content hash")
            checked.add(url)
    print("Live critical assets verified")


if __name__ == "__main__":
    for attempt in range(6):
        try:
            check()
            break
        except (OSError, RuntimeError, ValueError, IncompleteRead) as error:
            print(f"Attempt {attempt + 1}: {error}", file=sys.stderr, flush=True)
            if attempt == 5:
                raise
            time.sleep(60)
