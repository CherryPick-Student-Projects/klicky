import unittest

from scripts.dependency_inventory import inventory


class InventoryTest(unittest.TestCase):
    def test_repeated_edges_and_feature_union(self):
        graph = inventory(
            "0@app v1.0.0 (/home/me/checkout)|\n"
            "1@helper v2.0.0 (proc-macro)|derive\n"
            "2@shared v1.0.0|std,default\n"
            "1@shared v1.0.0|default,extra (*)\n"
            "2@shared v0.9.0|\n"
            "12@3d-lib v0.1.0| (*)\n"
        )
        self.assertEqual(graph["total"], 4)
        self.assertEqual(graph["direct"], 2)
        self.assertEqual(graph["transitive_only"], 2)
        self.assertEqual(graph["duplicates"], {"shared": ["0.9.0", "1.0.0"]})
        self.assertEqual(graph["packages"]["shared 1.0.0"],
                         {"direct": True, "features": ["default", "extra", "std"]})
        self.assertEqual(graph["packages"]["3d-lib 0.1.0"]["features"], [])
        self.assertNotIn("checkout", str(graph))

    def test_reject_unexpected_rows_and_multiple_roots(self):
        for tree in ("", "1@missing v1|", "0@a v1|\n0@b v2|", "0@a v1|\nunknown"):
            with self.subTest(tree=tree), self.assertRaises(ValueError):
                inventory(tree)
