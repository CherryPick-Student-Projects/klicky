"""Check that helper exports retain the existing brand, including native fallbacks."""
import base64
import hashlib
import json
from pathlib import Path
import re
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
ART = ROOT / "assets/branding"


class HelperIconTests(unittest.TestCase):
    def test_source_and_argb_exports_match_provenance(self):
        record = json.loads((ART / "helper-icons.json").read_text())
        for name, digest in {**record["sources"], **record["generated"]}.items():
            self.assertEqual(hashlib.sha256((ART / name).read_bytes()).hexdigest(), digest, name)
        for size in (32, 64):
            data = (ART / f"klicky-tray-{size}.argb").read_bytes()
            self.assertEqual(len(data), size * size * 4)
            self.assertEqual(data[0], 0, "the transparent border must remain transparent")
            self.assertGreater(max(data[::4]), 0, "the alpha channel must contain a visible logo")

    def test_qml_geometry_and_macos_fallback_use_canonical_artwork(self):
        source = ET.fromstring((ART / "klicky-monochrome.svg").read_bytes())
        expected = [p.attrib["d"] for p in source.findall("{http://www.w3.org/2000/svg}path")]
        qml = (ROOT / "packaging/omarchy-bar/KlickyIcon.qml").read_text()
        actual = [json.loads(p) for p in re.findall(r'PathSvg \{ path: ("[^"\n]+")', qml)]
        self.assertEqual(actual, expected)
        swift = (ROOT / "packaging/macos/KlickyMenu.swift").read_text()
        encoded = re.search(r'fallbackIcon = Data\(base64Encoded: "([A-Za-z0-9+/=]+)"\)', swift).group(1)
        self.assertEqual(base64.b64decode(encoded, validate=True), (ART / "klicky-menu-template@2x.png").read_bytes())


if __name__ == "__main__":
    unittest.main()
