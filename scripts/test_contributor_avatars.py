import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "sync", Path(__file__).with_name("sync-contributor-avatars.py"))
sync = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sync)


class AvatarTests(unittest.TestCase):
    def test_current_files_and_new_profile(self):
        root = sync.ROOT
        credits = (root / "CONTRIBUTORS.md").read_text(encoding="utf-8")
        names = sync.profiles(credits)
        readme = (root / "README.md").read_text(encoding="utf-8")
        website = (root / "packaging/apt/index.html").read_text(encoding="utf-8")
        current = sync.render(readme, website, names)
        self.assertEqual(sync.render(*current, names), current)
        updated = sync.render(*current, names + ["new-person"])
        for page in updated:
            self.assertIn('https://github.com/new-person.png?size=96', page)
        self.assertEqual(sync.render(*updated, names + ["new-person"]), updated)
        self.assertEqual(sync.render(*updated, names), current)

    def test_website_avatar_opens_new_tab(self):
        self.assertIn('target="_blank" rel="noopener noreferrer"', sync.avatar("One", website=True))
        self.assertNotIn("target=", sync.avatar("One"))

    def test_author_credit_policy(self):
        credits = "## People behind Klicky\n| [One](https://github.com/One) | x |\n"
        self.assertFalse(sync.credit_required(credits, "ONE", "User"))
        self.assertTrue(sync.credit_required(credits, "Other", "User"))
        self.assertTrue(sync.credit_required(credits, "One-extra", "User"))
        self.assertFalse(sync.credit_required(credits, "dependabot[bot]", "Bot"))
        self.assertTrue(sync.credit_required(credits, "automation-looking", "User"))
        self.assertFalse(sync.credit_required(credits, "Other", "User", True))
        self.assertFalse(sync.credit_required(
            credits + "| [Other](https://github.com/Other) | x |\n", "Other", "User"))
        self.assertTrue(sync.credit_required(
            credits + "\n## Join the contributors\n| [Other](https://github.com/Other) | x |\n",
            "Other", "User"))

    def test_duplicate_and_unlinked_credit(self):
        credits = "## People behind Klicky\n| [One](https://github.com/One) | x |\n| Unlinked | x |\n"
        self.assertEqual(sync.profiles(credits), ["One"])
        with self.assertRaises(ValueError):
            sync.profiles(credits + "| [one](https://github.com/one) | x |\n")


if __name__ == "__main__":
    unittest.main()
