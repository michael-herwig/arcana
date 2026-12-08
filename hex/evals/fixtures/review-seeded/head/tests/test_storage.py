import os
import tempfile
import unittest
from unittest import mock

from blobstore.errors import BadRequest, NotFound
from blobstore.storage import Store


class StoreTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.store = Store(tmp.name)

    def names(self, owner, now=None):
        return [i.name for i in self.store.list(owner, now)]

    def test_put_get_roundtrip(self):
        self.store.put("alice", "a.txt", b"hello")
        self.assertEqual(self.store.get("alice", "a.txt"), b"hello")

    def test_put_replaces_and_leaves_no_temp_file(self):
        self.store.put("alice", "a.txt", b"one")
        self.store.put("alice", "a.txt", b"two")
        self.assertEqual(self.store.get("alice", "a.txt"), b"two")
        self.assertEqual(self.names("alice"), ["a.txt"])

    def test_get_missing(self):
        with self.assertRaises(NotFound):
            self.store.get("alice", "nope")

    def test_delete(self):
        self.store.put("alice", "a.txt", b"x")
        self.store.delete("alice", "a.txt")
        self.assertFalse(self.store.exists("alice", "a.txt"))
        with self.assertRaises(NotFound):
            self.store.delete("alice", "a.txt")

    def test_info_reports_size_and_expiry(self):
        self.store.put("alice", "a.txt", b"12345", expires_at=500)
        self.store.put("alice", "b.txt", b"1")
        self.assertEqual(self.store.info("alice", "a.txt").size, 5)
        self.assertEqual(self.store.info("alice", "a.txt").expires_at, 500)
        self.assertIsNone(self.store.info("alice", "b.txt").expires_at)
        with self.assertRaises(NotFound):
            self.store.info("alice", "nope")

    def test_expired_exactly_at_the_deadline(self):
        self.store.put("alice", "a.txt", b"x", expires_at=500)
        info = self.store.info("alice", "a.txt")
        self.assertFalse(info.expired(499))
        self.assertTrue(info.expired(500))

    def test_overwrite_without_expiry_clears_it(self):
        self.store.put("alice", "a.txt", b"x", expires_at=500)
        self.store.put("alice", "a.txt", b"y")
        self.assertIsNone(self.store.info("alice", "a.txt").expires_at)

    def test_list_is_sorted_and_per_owner(self):
        self.store.put("alice", "b", b"")
        self.store.put("alice", "a", b"")
        self.store.put("bob", "c", b"")
        self.assertEqual(self.names("alice"), ["a", "b"])
        self.assertEqual(self.store.list("nobody"), [])

    def test_list_with_now_hides_expired(self):
        self.store.put("alice", "old", b"x", expires_at=10)
        self.store.put("alice", "new", b"x", expires_at=20)
        self.assertEqual(self.names("alice", now=10), ["new"])
        self.assertEqual(self.names("alice"), ["new", "old"])

    def test_purge_expired_removes_objects_and_sidecars(self):
        self.store.put("alice", "old", b"x", expires_at=10)
        self.store.put("alice", "keep", b"x")
        self.assertEqual(self.store.purge_expired("alice", now=10), 1)
        self.assertEqual(self.names("alice"), ["keep"])
        self.assertEqual(self.store.purge_expired("alice", now=10), 0)

    def test_usage_sums_sizes_and_can_skip_expired(self):
        self.store.put("alice", "a", b"12345")
        self.store.put("alice", "b", b"123", expires_at=10)
        self.assertEqual(self.store.usage("alice"), 8)
        self.assertEqual(self.store.usage("alice", now=10), 5)
        self.assertEqual(self.store.usage("nobody"), 0)

    def test_orphan_sidecars_are_found_and_dropped(self):
        self.store.put("alice", "a", b"x", expires_at=100)
        self.store.put("alice", "b", b"x", expires_at=100)
        os.remove(os.path.join(self.store.root, "alice", "b"))
        self.assertEqual(self.store.orphan_sidecars("alice"), ["b"])
        self.store.drop_sidecar("alice", "b")
        self.assertEqual(self.store.orphan_sidecars("alice"), [])
        self.assertEqual(self.store.info("alice", "a").expires_at, 100)

    def test_orphan_sidecars_of_an_unknown_owner(self):
        self.assertEqual(self.store.orphan_sidecars("nobody"), [])

    def test_name_pattern_alias_is_kept(self):
        from blobstore import storage
        self.assertTrue(storage._NAME.fullmatch("a.txt"))

    def test_failed_put_leaves_no_temp_file(self):
        with mock.patch("blobstore.storage.os.replace", side_effect=OSError("boom")):
            with self.assertRaises(OSError):
                self.store.put("alice", "a.txt", b"x")
        self.assertEqual(self.store.list("alice"), [])

    def test_rejects_path_tricks(self):
        for bad in ["../x", "a/b", ".hidden", "", "a" * 129, "a\n"]:
            with self.assertRaises(BadRequest, msg=repr(bad)):
                self.store.put("alice", bad, b"")
        with self.assertRaises(BadRequest):
            self.store.put("../alice", "a", b"")


if __name__ == "__main__":
    unittest.main()
