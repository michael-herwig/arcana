import contextlib
import io
import os
import tempfile
import unittest

from blobstore.cli import main
from blobstore.storage import Store


class CliTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = tmp.name
        self.env = {"BLOB_ROOT": self.root}
        self.store = Store(self.root)

    def run_cli(self, *argv, env=None, now=100):
        out = io.StringIO()
        with contextlib.redirect_stderr(io.StringIO()):
            code = main(list(argv), env=env or self.env, out=out, clock=lambda: now)
        return code, out.getvalue()

    def test_account_prints_the_service_account_name(self):
        self.assertEqual(self.run_cli("account", "alice", "ci"), (0, "alice-ci\n"))

    def test_report_counts_objects_and_size(self):
        self.store.put("alice", "a", b"x" * 1536)
        self.store.put("alice", "b", b"y")
        self.assertEqual(self.run_cli("report", "alice", "bob"),
                         (0, "alice 2 objects 1.5 KiB\nbob 0 objects 0 B\n"))

    def test_usage_skips_expired_objects(self):
        self.store.put("alice", "live", b"x" * 4096)
        self.store.put("alice", "gone", b"x" * 4096, expires_at=50)
        self.assertEqual(self.run_cli("usage", "alice"), (0, "alice 4 KiB\n"))

    def test_purge_reports_the_count(self):
        self.store.put("alice", "old", b"x", expires_at=10)
        self.store.put("alice", "new", b"x")
        self.assertEqual(self.run_cli("purge", "alice"), (0, "purged 1\n"))
        self.assertEqual([i.name for i in self.store.list("alice")], ["new"])

    def test_clean_drops_orphan_sidecars(self):
        self.store.put("alice", "kept", b"x", expires_at=500)
        self.store.put("alice", "c", b"x", expires_at=500)
        os.remove(os.path.join(self.root, "alice", "c"))
        self.assertEqual(self.run_cli("clean", "alice"), (0, "dropped 1 sidecars\n"))

    def test_wipe_removes_named_objects(self):
        self.store.put("alice", "a", b"x")
        self.store.put("alice", "b", b"x")
        self.assertEqual(self.run_cli("wipe", "alice", "a", "b"), (0, "removed 2\n"))
        self.assertEqual(self.store.list("alice"), [])

    def test_wipe_of_a_missing_object_is_an_error(self):
        code, out = self.run_cli("wipe", "alice", "nope")
        self.assertEqual((code, out), (1, ""))

    def test_audit_tail_needs_a_configured_log(self):
        self.assertEqual(self.run_cli("audit-tail")[0], 1)

    def test_audit_tail_prints_the_last_lines(self):
        log = os.path.join(self.root, "audit.log")
        with open(log, "w") as fh:
            fh.write("l1\nl2\nl3\n")
        env = dict(self.env, BLOB_AUDIT_PATH=log)
        self.assertEqual(self.run_cli("audit-tail", "-n", "2", env=env), (0, "l2\nl3\narchives: 0\n"))


if __name__ == "__main__":
    unittest.main()
