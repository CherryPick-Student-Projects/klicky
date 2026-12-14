import hashlib
import importlib.util
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location(
    "apt", Path(__file__).with_name("build-apt-repository.py"))
apt = importlib.util.module_from_spec(spec)
spec.loader.exec_module(apt)


class WebsiteAssets(unittest.TestCase):
    def test_real_site(self):
        with tempfile.TemporaryDirectory() as directory:
            site = Path(directory)
            apt.copy_site_assets(site)
            (site / "index.html").write_text(apt.render_index(
                "https://muneer320.github.io/klicky", ["0.9.0-1"], "A" * 40),
                encoding="utf-8")
            apt.version_site_assets(site)
            names = ("index.html", "guide.html", "privacy.html", "404.html")
            first = {name: (site / name).read_bytes() for name in names}
            css = site / "assets/site.css"
            for asset in ("mascot/under-the-keys.webp", "site.js"):
                digest = hashlib.sha256((site / "assets" / asset).read_bytes()).hexdigest()
                self.assertIn(f"assets/{asset}?v={digest}".encode(), first["index.html"])
            font = "fonts/nunito-latin.woff2"
            digest = hashlib.sha256((site / "assets" / font).read_bytes()).hexdigest()
            self.assertIn(f"{font}?v={digest}".encode(), css.read_bytes())
            digest = hashlib.sha256(css.read_bytes()).hexdigest()
            for name in names:
                self.assertIn(f"assets/site.css?v={digest}".encode(), first[name])
            self.assertIn(b"href=\"install.sh\"", first["index.html"])
            apt.version_site_assets(site)
            self.assertEqual(first, {name: (site / name).read_bytes() for name in names})
            css.write_bytes(css.read_bytes() + b"\n/* changed */\n")
            apt.version_site_assets(site)
            self.assertNotEqual(first["index.html"], (site / "index.html").read_bytes())
            hero = site / "assets/mascot/under-the-keys.webp"
            hero.write_bytes(b"")
            with self.assertRaisesRegex(ValueError, "Empty website asset"):
                apt.version_site_assets(site)
            hero.unlink()
            with self.assertRaises(FileNotFoundError):
                apt.version_site_assets(site)


if __name__ == "__main__":
    unittest.main()
