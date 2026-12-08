import os
import tempfile
import unittest

from blobstore.audit import AuditLog


class AuditLogTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = os.path.join(tmp.name, "audit.log")

    def test_record_appends_one_line_per_call(self):
        log = AuditLog(self.path)
        log.record("root", "alice", "delete", "a.txt")
        log.record("root", "alice", "delete", "b.txt")
        with open(self.path) as fh:
            self.assertEqual(fh.read(), "root alice delete a.txt\nroot alice delete b.txt\n")


if __name__ == "__main__":
    unittest.main()
