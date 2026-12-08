import os
import tempfile
import unittest

from blobstore.app import build_handler
from blobstore.config import Config
from blobstore.models import Request


class AppTest(unittest.TestCase):
    def test_audit_trail_is_written_when_configured(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        log = os.path.join(tmp.name, "audit.log")
        handler = build_handler(Config(root=tmp.name, tokens={"alice": "t"}, audit_path=log, admin_token=""))
        handler.handle(Request("PUT", "/objects/a", {"Authorization": "Bearer t"}, {}, b"x"))
        handler.handle(Request("DELETE", "/objects/a", {"Authorization": "Bearer t"}))
        with open(log) as fh:
            self.assertEqual(fh.read(), "alice alice put a\nalice alice delete a\n")

    def test_no_audit_path_means_no_audit_file(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        handler = build_handler(Config(root=tmp.name, tokens={"alice": "t"}, admin_token=""))
        resp = handler.handle(Request("PUT", "/objects/a", {"Authorization": "Bearer t"}, {}, b"x"))
        self.assertEqual(resp.status, 201)
        self.assertEqual(os.listdir(tmp.name), ["alice"])


if __name__ == "__main__":
    unittest.main()
