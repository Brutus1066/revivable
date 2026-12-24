import unittest

from wanted_page import anchors, by_language, first_days, is_new, page


def project(name, language="Rust", since=None):
    return {"name": name, "language": language, "listed_since": since}


class WantedPage(unittest.TestCase):
    def test_first_list_has_nothing_new(self):
        self.assertEqual(first_days([project("a/b")], "2026-12-28", None), {"a/b": None})

    def test_a_first_day_stays(self):
        old = {"a/b": None, "gone/x": "2026-12-01"}
        seen = first_days([project("a/b"), project("c/d")], "2026-12-28", old)
        self.assertEqual(seen, {"a/b": None, "gone/x": "2026-12-01", "c/d": "2026-12-28"})

    def test_new_means_a_week(self):
        ages = [("2026-12-28", True), ("2026-12-22", True), ("2026-12-21", False), (None, False)]
        for since, expected in ages:
            self.assertEqual(is_new(project("a/b", since=since), "2026-12-28"), expected, since)

    def test_every_project_is_in_one_part(self):
        many = [project(f"a/{n}") for n in range(5)] + [project(f"b/{n}", "C++") for n in range(6)]
        few = [project("c/1", "Zig"), project("c/2", None)]
        parts = by_language(few + many)
        self.assertEqual([(n, len(g)) for n, g in parts],
                         [("C++", 6), ("Rust", 5), ("Other languages", 2)])

    def test_links_lead_to_the_headings(self):
        names = ["C++", "C#", "Jupyter Notebook", "C", "Other languages"]
        links = ["c", "c-1", "jupyter-notebook", "c-2", "other-languages"]
        self.assertEqual(anchors(names), links)

    def test_page(self):
        listed = [project(f"a/{n}", since="2026-12-28" if n == 0 else None) for n in range(5)]
        text = page("2026-12-28", listed, lambda part: f"<{len(part)}>")
        self.assertIn("## New this week\n\n<1>\n## Rust\n\n<5>\n", text)
        self.assertNotIn("Other languages", text)


if __name__ == "__main__":
    unittest.main()
