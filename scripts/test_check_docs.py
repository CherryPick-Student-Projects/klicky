import importlib.util
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch


MODULE_PATH = Path(__file__).with_name("check-docs.py")
spec = importlib.util.spec_from_file_location("check_docs", MODULE_PATH)
if spec is None or spec.loader is None:
    raise RuntimeError(f"Unable to load {MODULE_PATH}")
check_docs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check_docs)


class MarkdownLinkTests(unittest.TestCase):
    def setUp(self):
        self._root = check_docs.ROOT
        self._directory = tempfile.TemporaryDirectory()
        check_docs.ROOT = Path(self._directory.name)

    def tearDown(self):
        check_docs.ROOT = self._root
        self._directory.cleanup()

    def write(self, name, text=""):
        path = check_docs.ROOT / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def errors_for(self, markdown):
        self.write("README.md", markdown)
        errors = []
        check_docs.check_markdown_links(errors)
        return errors

    def test_local_query_with_and_without_fragment(self):
        self.write("guide.md")
        for suffix in ("?plain=1", "?plain=1#usage"):
            with self.subTest(suffix=suffix):
                self.assertEqual(self.errors_for(f"[Guide](guide.md{suffix})"), [])
                self.assertEqual(
                    self.errors_for(f"[Gone](missing.md{suffix})"),
                    ["broken link: README.md -> missing.md"],
                )

    def test_percent_encoded_space_resolves(self):
        self.write("guide with spaces.md")
        errors = self.errors_for("[Guide](guide%20with%20spaces.md#usage)")
        self.assertEqual(errors, [])

    def test_percent_encoded_utf8_name_resolves(self):
        self.write("über.md")
        errors = self.errors_for("[Guide](%C3%BCber.md)")
        self.assertEqual(errors, [])

    def test_literal_plus_is_not_a_space(self):
        self.write("notes+cache.md")
        self.assertEqual(self.errors_for("[Notes](notes+cache.md)"), [])
        errors = self.errors_for("[Notes](notes%20cache.md)")
        self.assertEqual(len(errors), 1)

    def test_encoded_hash_stays_in_the_filename(self):
        self.write("issue#42.md")
        self.assertEqual(self.errors_for("[Issue](issue%2342.md)"), [])
        self.assertEqual(self.errors_for("[Issue](issue%2342.md#details)"), [])

    def test_fragment_and_external_links_are_unchanged(self):
        errors = self.errors_for(
            "[Section](#usage)\n[Site](https://example.com/missing.md)")
        self.assertEqual(errors, [])

    def test_protocol_relative_url_never_reaches_the_filesystem(self):
        # On Windows, resolving //host/path can access a network share.
        with patch.object(Path, "resolve") as resolve:
            self.assertEqual(self.errors_for("[Image](//example.org/image.png)"), [])
            resolve.assert_not_called()

    def test_external_urls_are_skipped_without_changing_local_paths(self):
        self.write("Guide.md")
        errors = self.errors_for(
            "[Site](HTTPS://example.org) [Page](Http://example.org/page)\n"
            "[Email](MailTo:user@example.org)\n"
            "[Guide](Guide.md) [Missing](Missing.md)"
        )
        self.assertEqual(errors, ["broken link: README.md -> Missing.md"])

    def test_angle_enclosed_path_with_spaces_resolves(self):
        self.write("guide with spaces.md")
        self.assertEqual(self.errors_for("[Guide](<guide with spaces.md>)"), [])
        self.assertEqual(self.errors_for("[Guide](<guide with spaces.md#usage>)"), [])

    def test_angle_enclosed_path_with_title_resolves(self):
        self.write("guide with spaces.md")
        errors = self.errors_for('[Guide](<guide with spaces.md#usage> "Usage")')
        self.assertEqual(errors, [])

    def test_angle_enclosed_path_with_parentheses_resolves(self):
        self.write("guide (v1).md")
        self.assertEqual(self.errors_for("[Guide](<guide (v1).md>)"), [])
        self.assertEqual(self.errors_for('[Guide](<guide (v1).md#usage> "Usage")'), [])

    def test_missing_angle_enclosed_path_is_reported_in_full(self):
        errors = self.errors_for("[Gone](<missing guide.md#usage>)")
        self.assertEqual(errors, ["broken link: README.md -> missing guide.md"])

    def test_missing_file_is_still_reported(self):
        errors = self.errors_for("[Gone](gone.md)")
        self.assertEqual(len(errors), 1)
        self.assertIn("gone.md", errors[0])

    def documentation_errors(self):
        errors = []
        check_docs.check_em_dashes(errors)
        check_docs.check_markdown_links(errors)
        check_docs.check_svg(errors)
        return errors

    def test_repository_root_venv_is_excluded_from_documentation_checks(self):
        self.write(
            ".venv/Lib/site-packages/vendor/README.md",
            "Dependency \N{EM DASH} [missing](absent.md)",
        )
        self.write(".venv/Lib/site-packages/vendor/broken.svg", "<svg")
        self.assertEqual(self.documentation_errors(), [])

    def test_only_the_root_venv_is_excluded(self):
        for directory in ("src/env", "src/.venv"):
            self.write(
                f"{directory}/README.md",
                "Project \N{EM DASH} [missing](absent.md)",
            )
            self.write(f"{directory}/broken.svg", "<svg")

        errors = self.documentation_errors()
        for directory in ("src/env", "src/.venv"):
            readme_path = str(Path(directory) / "README.md")
            svg_path = str(Path(directory) / "broken.svg")
            self.assertIn(f"em dash: {readme_path}", errors)
            self.assertIn(f"broken link: {readme_path} -> absent.md", errors)
            self.assertTrue(
                any(error.startswith(f"invalid SVG: {svg_path}:") for error in errors)
            )

    def test_balanced_parenthesis_filename_resolves(self):
        self.write("guide(v2).md")
        self.assertEqual(self.errors_for("[Guide](guide(v2).md)"), [])
        self.assertEqual(self.errors_for("[Guide](guide(v2).md#usage)"), [])
        self.assertEqual(self.errors_for('[Guide](guide(v2).md#usage "Usage")'), [])

    def test_nested_and_escaped_parentheses_resolve(self):
        self.write("file(a(b(c))).md")
        self.write("guide(v2).md")
        self.assertEqual(self.errors_for("[Guide](file(a(b(c))).md)"), [])
        self.assertEqual(self.errors_for(r"[Guide](guide\(v2\).md)"), [])

    def test_missing_balanced_parenthesis_file_is_reported_in_full(self):
        errors = self.errors_for("[Gone](missing(v2).md)")
        self.assertEqual(errors, ["broken link: README.md -> missing(v2).md"])

    def test_missing_empty_and_nested_empty_pairs_are_reported(self):
        for name in ("gone().md", "gone(a()).md"):
            self.assertEqual(
                self.errors_for(f"[Gone]({name})"),
                [f"broken link: README.md -> {name}"],
            )
        self.write("gone().md")
        self.assertEqual(self.errors_for("[Gone](gone().md)"), [])

    def test_whitespace_around_destination_and_title_is_allowed(self):
        for markdown in (
            "[Gone]( gone.md )",
            "[Gone](gone.md )",
            "[Gone](<gone.md> )",
            '[Gone](gone.md "Title" )',
            '[Gone](gone.md "A \\"quoted\\" title")',
        ):
            self.assertEqual(
                self.errors_for(markdown), ["broken link: README.md -> gone.md"], markdown
            )

    def test_unfinished_links_finish_quickly(self):
        started = time.monotonic()
        for tail in ("a" * 5000, "(" * 5000, "a(" * 3000, '"' + "a" * 5000):
            self.assertEqual(self.errors_for("[x](" + tail), [])
        self.assertLess(time.monotonic() - started, 2)

    def test_repeated_unfinished_angle_destinations_finish_quickly(self):
        started = time.monotonic()
        self.assertEqual(self.errors_for("[x](<" * 20000), [])
        self.assertLess(time.monotonic() - started, 2)
        self.write("guide.md")
        self.assertEqual(
            self.errors_for("[x](<\n" * 100 + "[Gone](<gone.md>)"),
            ["broken link: README.md -> gone.md"],
        )

    def test_link_text_inside_a_title_is_not_another_link(self):
        self.write("guide.md")
        self.assertEqual(
            self.errors_for('[Guide](guide.md "Example: [text](missing.md)")'), []
        )
        self.assertEqual(
            self.errors_for('[Guide](guide.md "Example: [text](missing.md)") [Gone](gone.md)'),
            ["broken link: README.md -> gone.md"],
        )

    def test_a_blank_line_ends_an_unfinished_link(self):
        self.write("guide.md")
        for markdown in (
            '[Guide](guide.md "unfinished\n\n[Gone](gone.md)\n\n")',
            '[Guide](guide.md\n \n"[Gone](gone.md)")',
            '[Guide](guide.md "unfinished\\\n\n[Gone](gone.md)\n")',
        ):
            self.assertEqual(
                self.errors_for(markdown), ["broken link: README.md -> gone.md"], markdown
            )
        self.assertEqual(self.errors_for('[Guide](guide.md "two\nlines")'), [])

    def test_link_around_a_linked_image_label_is_checked(self):
        self.write("badge.svg")
        markdown = "[![badge](badge.svg)](guide.md)"
        self.assertEqual(self.errors_for(markdown), ["broken link: README.md -> guide.md"])
        self.write("guide.md")
        self.assertEqual(self.errors_for(markdown), [])

    def test_nested_and_escaped_brackets_in_a_label_are_checked(self):
        for label in ("a [nested] label", "an escaped \\] label", "a trailing backslash \\\\"):
            self.assertEqual(
                self.errors_for(f"[{label}](gone.md)"),
                ["broken link: README.md -> gone.md"],
                label,
            )

    def test_escaped_closing_bracket_label_end_is_not_a_link(self):
        self.assertEqual(self.errors_for("[not a label\\](gone.md)"), [])

    def test_stray_label_end_cannot_hide_a_link_in_its_title(self):
        self.write("guide.md")
        for before in ("see ", "[done] see ", "an open [ bracket\n\nsee "):
            self.assertEqual(
                self.errors_for(before + '](guide.md "[Gone](gone.md)")'),
                ["broken link: README.md -> gone.md"],
                before,
            )


if __name__ == "__main__":
    unittest.main()
