import unittest

from blobstore.maintenance import namespace_report, prune_temp, wipe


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


if __name__ == "__main__":
    unittest.main()
