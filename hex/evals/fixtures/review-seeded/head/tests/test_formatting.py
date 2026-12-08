import unittest

from blobstore.formatting import format_listing, object_headers
from blobstore.storage import ObjectInfo


class FormattingTest(unittest.TestCase):
    def test_listing_lines(self):
        infos = [ObjectInfo("a", 2, 1010), ObjectInfo("b", 1)]
        self.assertEqual(format_listing(infos), "a 2 1010\nb 1 -")

    def test_empty_listing(self):
        self.assertEqual(format_listing([]), "")

    def test_headers_without_expiry(self):
        self.assertEqual(object_headers(ObjectInfo("a", 7)), {"Content-Length": "7"})

    def test_headers_with_expiry(self):
        self.assertEqual(object_headers(ObjectInfo("a", 7, 99)),
                         {"Content-Length": "7", "X-Expires-At": "99"})


if __name__ == "__main__":
    unittest.main()
