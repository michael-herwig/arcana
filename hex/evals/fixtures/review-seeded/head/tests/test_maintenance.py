import os
import tempfile
import unittest

from blobstore.maintenance import clean_sidecars, namespace_report, prune_temp, summarize, usage_report, wipe
from blobstore.storage import Store


class FakeStore:
    """Stands in for Store; list() returns bare names."""

    def __init__(self, names):
        self.names = list(names)
        self.deleted = []

    def list(self, owner):
        return list(self.names)

    def delete(self, owner, name):
        self.deleted.append(name)


class FakeAudit:
    def record(self, *args):
        pass


class MaintenanceTest(unittest.TestCase):
    def test_prune_temp_removes_only_tmp_files(self):
        store = FakeStore(["a.txt", "b.tmp", "c.tmp"])
        self.assertEqual(prune_temp(store, "alice"), 2)
        self.assertEqual(store.deleted, ["b.tmp", "c.tmp"])

    def test_namespace_report_counts(self):
        store = FakeStore(["a", "b"])
        self.assertEqual(namespace_report(store, ["alice", "bob"]), {"alice": 2, "bob": 2})

    def test_wipe_deletes_the_named_objects(self):
        store = FakeStore([])
        self.assertEqual(wipe(store, FakeAudit(), "alice", ["a", "b"]), 2)
        self.assertEqual(store.deleted, ["a", "b"])

    def test_clean_sidecars_drops_only_orphans(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        store = Store(tmp.name)
        store.put("alice", "kept", b"x", expires_at=500)
        store.put("alice", "lost", b"x", expires_at=500)
        os.remove(os.path.join(tmp.name, "alice", "lost"))
        self.assertEqual(clean_sidecars(store, "alice"), ["lost"])
        self.assertEqual(clean_sidecars(store, "alice"), [])
        self.assertEqual(store.info("alice", "kept").expires_at, 500)

    def test_summarize_sorts_by_owner(self):
        self.assertEqual(summarize({"bob": 2, "alice": 5}), "alice 5 KiB\nbob 2 KiB")
        self.assertEqual(summarize({"alice": 3}, unit="MiB"), "alice 3 MiB")

    def test_usage_report_counts_live_kib(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        store = Store(tmp.name)
        store.put("alice", "a", b"x" * 3000)
        store.put("alice", "b", b"x" * 2000, expires_at=50)
        store.put("alice", "gone", b"x" * 9000, expires_at=5)
        self.assertEqual(usage_report(store, ["alice", "bob"], now=10), {"alice": 5, "bob": 0})


if __name__ == "__main__":
    unittest.main()
