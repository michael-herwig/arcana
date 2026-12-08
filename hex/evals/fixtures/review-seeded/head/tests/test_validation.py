import unittest

from blobstore.errors import BadRequest
from blobstore.validation import MAX_TTL_SECONDS, parse_int, parse_ttl, require_param


class ValidationTest(unittest.TestCase):
    def test_parse_int(self):
        self.assertEqual(parse_int("42", "n"), 42)
        with self.assertRaises(BadRequest):
            parse_int("4x", "n")

    def test_parse_ttl_absent_is_none(self):
        self.assertIsNone(parse_ttl(None))

    def test_parse_ttl_accepts_the_documented_range(self):
        self.assertEqual(parse_ttl("1"), 1)
        self.assertEqual(parse_ttl(str(MAX_TTL_SECONDS)), MAX_TTL_SECONDS)

    def test_parse_ttl_rejects_outside_the_range(self):
        for raw in ["0", "-5", str(MAX_TTL_SECONDS + 1), "soon", ""]:
            with self.assertRaises(BadRequest, msg=raw):
                parse_ttl(raw)

    def test_parse_ttl_takes_a_custom_ceiling(self):
        self.assertEqual(parse_ttl("10", maximum=10), 10)
        with self.assertRaises(BadRequest):
            parse_ttl("11", maximum=10)

    def test_require_param(self):
        self.assertEqual(require_param({"name": "a"}, "name"), "a")
        for params in ({}, {"name": ""}):
            with self.assertRaises(BadRequest):
                require_param(params, "name")


if __name__ == "__main__":
    unittest.main()
