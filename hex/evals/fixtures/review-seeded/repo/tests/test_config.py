import unittest

from blobstore.config import Config, parse_tokens


class ConfigTest(unittest.TestCase):
    def test_parse_tokens(self):
        self.assertEqual(parse_tokens("a=1, b=2"), {"a": "1", "b": "2"})

    def test_parse_tokens_rejects_garbage(self):
        with self.assertRaises(ValueError):
            parse_tokens("alice")

    def test_from_env_requires_root(self):
        with self.assertRaises(ValueError):
            Config.from_env({})

    def test_from_env_reads_values(self):
        cfg = Config.from_env({
            "BLOB_ROOT": "/srv/blobs",
            "BLOB_MAX_BYTES": "50",
            "BLOB_TOKENS": "alice=t1",
            "BLOB_ADMINS": "alice",
        })
        self.assertEqual(cfg.root, "/srv/blobs")
        self.assertEqual(cfg.max_object_bytes, 50)
        self.assertEqual(cfg.tokens, {"alice": "t1"})
        self.assertEqual(cfg.admins, frozenset({"alice"}))


if __name__ == "__main__":
    unittest.main()
