import os
import tempfile
import unittest

from blobstore.audit import AuditLog


class AuditLogTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name
        self.path = os.path.join(tmp.name, "audit.log")

    def read(self, path):
        with open(path) as fh:
            return fh.read()

    def test_record_appends_one_line_per_call(self):
        log = AuditLog(self.path)
        log.record("delete", "alice", "a.txt", "root")
        log.record("delete", "alice", "b.txt", "root")
        self.assertEqual(self.read(self.path), "root alice delete a.txt\nroot alice delete b.txt\n")

    def test_actor_defaults_to_system(self):
        AuditLog(self.path).record("purge", "alice", "-")
        self.assertEqual(self.read(self.path), "system alice purge -\n")

    def test_full_file_is_rotated(self):
        log = AuditLog(self.path, max_bytes=20, keep=3)
        log.record("put", "alice", "first", "alice")
        log.record("put", "alice", "second", "alice")
        self.assertEqual(self.read(self.path + ".1"), "alice alice put first\n")
        self.assertEqual(self.read(self.path), "alice alice put second\n")

    def test_archives_are_capped(self):
        log = AuditLog(self.path, max_bytes=10, keep=3)
        for i in range(8):
            log.record("put", "alice", "n%d" % i, "alice")
        self.assertTrue(os.path.exists(self.path + ".1"))
        self.assertFalse(os.path.exists(self.path + ".4"))

    def test_unwritable_audit_file_does_not_raise(self):
        AuditLog(os.path.join(self.dir, "missing", "audit.log")).record("put", "alice", "a", "alice")


if __name__ == "__main__":
    unittest.main()
