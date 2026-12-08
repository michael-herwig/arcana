import tempfile
import unittest

from blobstore.config import Config
from blobstore.handler import Handler
from blobstore.models import Request
from blobstore.storage import Store


class HandlerTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.config = Config(
            root=tmp.name,
            max_object_bytes=100,
            tokens={"alice": "alice-token", "bob": "bob-token", "root": "root-token"},
            admins=frozenset({"root"}),
        )
        self.store = Store(tmp.name)
        self.handler = Handler(self.config, self.store)

    def call(self, method, path, who="alice", body=b"", params=None):
        headers = {"Authorization": "Bearer %s-token" % who} if who else {}
        return self.handler.handle(Request(method, path, headers, params or {}, body))

    def test_requires_auth(self):
        self.assertEqual(self.call("GET", "/objects", who=None).status, 401)

    def test_put_then_get(self):
        self.assertEqual(self.call("PUT", "/objects/a.txt", body=b"hi").status, 201)
        resp = self.call("GET", "/objects/a.txt")
        self.assertEqual((resp.status, resp.body), (200, b"hi"))
        self.assertEqual(resp.headers["Content-Length"], "2")

    def test_get_missing_is_404(self):
        self.assertEqual(self.call("GET", "/objects/none").status, 404)

    def test_delete(self):
        self.call("PUT", "/objects/a.txt", body=b"hi")
        self.assertEqual(self.call("DELETE", "/objects/a.txt").status, 204)
        self.assertEqual(self.call("GET", "/objects/a.txt").status, 404)

    def test_list(self):
        self.call("PUT", "/objects/b", body=b"1")
        self.call("PUT", "/objects/a", body=b"1")
        self.assertEqual(self.call("GET", "/objects").body, b"a\nb")

    def test_oversized_upload_rejected(self):
        resp = self.call("PUT", "/objects/big.bin", body=b"x" * 101)
        self.assertEqual(resp.status, 413)
        self.assertFalse(self.store.exists("alice", "big.bin"))

    def test_upload_at_size_limit_accepted(self):
        self.assertEqual(self.call("PUT", "/objects/edge", body=b"x" * 100).status, 201)

    def test_other_namespace_forbidden(self):
        self.call("PUT", "/objects/a", body=b"1")
        resp = self.call("GET", "/objects/a", who="bob", params={"owner": "alice"})
        self.assertEqual(resp.status, 403)

    def test_admin_reaches_other_namespace(self):
        self.call("PUT", "/objects/a", body=b"1")
        resp = self.call("GET", "/objects/a", who="root", params={"owner": "alice"})
        self.assertEqual(resp.status, 200)

    def test_bad_name_is_400(self):
        self.assertEqual(self.call("PUT", "/objects/.env", body=b"x").status, 400)

    def test_unknown_route_is_404(self):
        self.assertEqual(self.call("POST", "/objects/a").status, 404)


if __name__ == "__main__":
    unittest.main()
