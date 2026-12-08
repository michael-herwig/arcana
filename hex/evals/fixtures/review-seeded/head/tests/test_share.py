import tempfile
import unittest

from blobstore.app import build_handler
from blobstore.config import Config
from blobstore.models import Request


class ShareTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.config = Config(root=tmp.name, tokens={"alice": "alice-token", "bob": "bob-token"},
                             share_key="s3cret", admin_token="")
        self.now = 1000
        self.handler = build_handler(self.config, clock=lambda: self.now)
        self.handler.handle(Request("PUT", "/objects/a.txt", {"Authorization": "Bearer alice-token"},
                                    {}, b"hello"))

    def share(self, who="alice", params=None):
        headers = {"Authorization": "Bearer %s-token" % who}
        return self.handler.handle(Request("POST", "/share", headers, params or {"name": "a.txt"}))

    def redeem(self, token):
        return self.handler.handle(Request("GET", "/share/" + token))

    def test_link_serves_the_object_once(self):
        token = self.share().body.decode()
        first = self.redeem(token)
        self.assertEqual((first.status, first.body), (200, b"hello"))
        self.assertEqual(self.redeem(token).status, 410)

    def test_link_expires(self):
        token = self.share(params={"name": "a.txt", "ttl": "60"}).body.decode()
        self.now = 1060
        self.assertEqual(self.redeem(token).status, 410)

    def test_forged_signature_is_forbidden(self):
        token = self.share().body.decode()
        self.assertEqual(self.redeem(token[:-1] + "0").status, 403)
        self.assertEqual(self.redeem("garbage").status, 403)

    def test_cannot_share_someone_elses_object(self):
        self.assertEqual(self.share(who="bob", params={"name": "a.txt", "owner": "alice"}).status, 403)

    def test_inspect_reads_a_link_without_using_it(self):
        token = self.share().body.decode()
        info = self.handler.shares.inspect(token)
        self.assertEqual(info, {"owner": "alice", "name": "a.txt", "expires_at": 4600})
        self.assertEqual(self.redeem(token).status, 200)

    def test_inspect_rejects_a_forged_link(self):
        from blobstore.errors import Forbidden
        with self.assertRaises(Forbidden):
            self.handler.shares.inspect("v1:alice:a.txt:9999:" + "0" * 64)

    def test_name_is_required(self):
        self.assertEqual(self.share(params={"ttl": "5"}).status, 400)

    def test_share_is_off_without_a_key(self):
        handler = build_handler(Config(root=self.config.root, share_key=""))
        self.assertEqual(handler.handle(Request("GET", "/share/x")).status, 404)


if __name__ == "__main__":
    unittest.main()
