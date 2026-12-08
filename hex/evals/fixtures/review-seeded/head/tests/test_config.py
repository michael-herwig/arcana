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
            "BLOB_QUOTA_BYTES": "500",
            "BLOB_TOKENS": "alice=t1",
            "BLOB_ADMINS": "alice",
            "BLOB_ADMIN_TOKEN": "adm",
        })
        self.assertEqual(cfg.root, "/srv/blobs")
        self.assertEqual(cfg.max_object_bytes, 50)
        self.assertEqual(cfg.quota_bytes, 500)
        self.assertEqual(cfg.tokens, {"alice": "t1"})
        self.assertEqual(cfg.admins, frozenset({"alice"}))
        self.assertEqual(cfg.admin_token, "adm")

    def test_from_env_reads_audit_and_share_settings(self):
        cfg = Config.from_env({
            "BLOB_ROOT": "/srv/blobs",
            "BLOB_AUDIT_PATH": "/var/log/blob.log",
            "BLOB_AUDIT_MAX_BYTES": "4096",
            "BLOB_AUDIT_KEEP": "5",
            "BLOB_SHARE_KEY": "k",
            "BLOB_RATE_PER_MINUTE": "30",
            "BLOB_RATE_BURST": "7",
        })
        self.assertEqual((cfg.audit_path, cfg.audit_max_bytes, cfg.audit_keep, cfg.share_key),
                         ("/var/log/blob.log", 4096, 5, "k"))
        self.assertEqual((cfg.rate_per_minute, cfg.rate_burst), (30, 7))

    def test_rate_limiting_is_off_by_default(self):
        cfg = Config.from_env({"BLOB_ROOT": "/srv/blobs"})
        self.assertEqual((cfg.rate_per_minute, cfg.rate_burst), (0, 20))


if __name__ == "__main__":
    unittest.main()
