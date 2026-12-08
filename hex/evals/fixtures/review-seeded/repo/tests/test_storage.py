import tempfile
import unittest

from blobstore.errors import BadRequest, NotFound
from blobstore.storage import Store


class StoreTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.store = Store(tmp.name)

    def test_put_get_roundtrip(self):
        self.store.put("alice", "a.txt", b"hello")
        self.assertEqual(self.store.get("alice", "a.txt"), b"hello")

    def test_put_replaces_and_leaves_no_temp_file(self):
        self.store.put("alice", "a.txt", b"one")
        self.store.put("alice", "a.txt", b"two")
        self.assertEqual(self.store.get("alice", "a.txt"), b"two")
        self.assertEqual(self.store.list("alice"), ["a.txt"])

    def test_get_missing(self):
        with self.assertRaises(NotFound):
            self.store.get("alice", "nope")

    def test_delete(self):
        self.store.put("alice", "a.txt", b"x")
        self.store.delete("alice", "a.txt")
        self.assertFalse(self.store.exists("alice", "a.txt"))
        with self.assertRaises(NotFound):
            self.store.delete("alice", "a.txt")

    def test_stat_size(self):
        self.store.put("alice", "a.txt", b"12345")
        self.assertEqual(self.store.stat_size("alice", "a.txt"), 5)

    def test_list_is_sorted_and_per_owner(self):
        self.store.put("alice", "b", b"")
        self.store.put("alice", "a", b"")
        self.store.put("bob", "c", b"")
        self.assertEqual(self.store.list("alice"), ["a", "b"])
        self.assertEqual(self.store.list("nobody"), [])

    def test_rejects_path_tricks(self):
        for bad in ["../x", "a/b", ".hidden", "", "a" * 129, "a\n"]:
            with self.assertRaises(BadRequest, msg=repr(bad)):
                self.store.put("alice", bad, b"")
        with self.assertRaises(BadRequest):
            self.store.put("../alice", "a", b"")


if __name__ == "__main__":
    unittest.main()
