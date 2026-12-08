import unittest

from blobstore.errors import BadRequest
from blobstore.names import NAME_PATTERN, TEMP_SUFFIX, check_name


class NamesTest(unittest.TestCase):
    def test_accepts_plain_names(self):
        for good in ["a", "a.txt", "A-b_c.1", "x" * 128]:
            self.assertEqual(check_name(good), good)

    def test_rejects_separators_dots_and_length(self):
        for bad in ["", ".hidden", "a/b", "../x", "a b", "x" * 129, "a\n"]:
            with self.assertRaises(BadRequest, msg=repr(bad)):
                check_name(bad)

    def test_error_names_what_was_checked(self):
        with self.assertRaises(BadRequest) as ctx:
            check_name("..", "owner")
        self.assertIn("owner", str(ctx.exception))

    def test_pattern_and_suffix_are_exposed(self):
        self.assertTrue(NAME_PATTERN.fullmatch("ok"))
        self.assertEqual(TEMP_SUFFIX, ".tmp")


if __name__ == "__main__":
    unittest.main()
