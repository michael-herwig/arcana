import tempfile
import unittest
from unittest import mock

from blobstore.config import Config
from blobstore.errors import Forbidden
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
            quota_bytes=150,
            tokens={"alice": "alice-token", "bob": "bob-token", "root": "root-token",
                    "alice-ci": "alice-ci-token"},
            admins=frozenset({"root"}),
            admin_token="admin-token",
            rate_per_minute=60,
            rate_burst=5,
        )
        self.store = Store(tmp.name)
        self.now = 1000
        self.handler = Handler(self.config, self.store, clock=lambda: self.now)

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
        self.assertEqual(self.call("GET", "/objects").body, b"a 1 -\nb 1 -")

    def test_oversized_upload_rejected(self):
        resp = self.call("PUT", "/objects/big.bin", body=b"x" * 101)
        self.assertGreaterEqual(resp.status, 400)

    def test_upload_at_size_limit_accepted(self):
        self.assertEqual(self.call("PUT", "/objects/edge", body=b"x" * 100).status, 201)

    def test_quota_rejects_when_namespace_is_full(self):
        self.assertEqual(self.call("PUT", "/objects/a", body=b"x" * 100).status, 201)
        resp = self.call("PUT", "/objects/b", body=b"x" * 60)
        self.assertEqual(resp.status, 413)
        self.assertFalse(self.store.exists("alice", "b"))

    def test_overwrite_does_not_count_twice(self):
        self.call("PUT", "/objects/a", body=b"x" * 100)
        self.assertEqual(self.call("PUT", "/objects/a", body=b"y" * 100).status, 201)

    def test_expired_objects_do_not_count_toward_quota(self):
        self.call("PUT", "/objects/a", body=b"x" * 100, params={"ttl": "10"})
        self.now = 1010
        self.assertEqual(self.call("PUT", "/objects/b", body=b"x" * 100).status, 201)

    def test_other_namespace_forbidden(self):
        self.call("PUT", "/objects/a", body=b"1")
        with mock.patch.object(Handler, "_authorize", side_effect=Forbidden("not your namespace")):
            resp = self.call("GET", "/objects/a", who="bob", params={"owner": "alice"})
        self.assertEqual(resp.status, 403)

    def test_service_account_reaches_its_owner(self):
        self.call("PUT", "/objects/a", body=b"1")
        resp = self.call("GET", "/objects/a", who="alice-ci", params={"owner": "alice"})
        self.assertEqual(resp.status, 200)

    def test_service_account_cannot_reach_another_owner(self):
        resp = self.call("GET", "/objects", who="alice-ci", params={"owner": "bob"})
        self.assertEqual(resp.status, 403)

    def test_admin_reaches_other_namespace(self):
        self.call("PUT", "/objects/a", body=b"1")
        resp = self.call("GET", "/objects/a", who="root", params={"owner": "alice"})
        self.assertEqual(resp.status, 200)

    def test_admin_token_reaches_other_namespace(self):
        self.call("PUT", "/objects/a", body=b"1")
        resp = self.call("GET", "/objects/a", who="admin", params={"owner": "alice"})
        self.assertEqual(resp.status, 200)

    def test_ttl_object_stops_being_served_at_the_deadline(self):
        self.call("PUT", "/objects/t", body=b"1", params={"ttl": "60"})
        self.now = 1059
        resp = self.call("GET", "/objects/t")
        self.assertEqual((resp.status, resp.headers["X-Expires-At"]), (200, "1060"))
        self.now = 1060
        self.assertEqual(self.call("GET", "/objects/t").status, 404)

    def test_ttl_bounds_are_inclusive(self):
        for ttl, status in [("0", 400), ("1", 201), ("2592000", 201), ("2592001", 400), ("x", 400)]:
            resp = self.call("PUT", "/objects/t", body=b"1", params={"ttl": ttl})
            self.assertEqual(resp.status, status, ttl)

    def test_list_shows_expiry_and_hides_expired(self):
        self.call("PUT", "/objects/a", body=b"12", params={"ttl": "10"})
        self.call("PUT", "/objects/b", body=b"1")
        self.assertEqual(self.call("GET", "/objects").body, b"a 2 1010\nb 1 -")
        self.now = 1010
        self.assertEqual(self.call("GET", "/objects").body, b"b 1 -")

    def test_purge_removes_own_expired_objects(self):
        self.call("PUT", "/objects/a", body=b"1", params={"ttl": "10"})
        self.call("PUT", "/objects/b", body=b"1")
        self.now = 1010
        resp = self.call("POST", "/purge")
        self.assertEqual((resp.status, resp.body), (200, b"1"))
        self.assertEqual([i.name for i in self.store.list("alice")], ["b"])

    def test_usage_reports_whole_kib(self):
        self.call("PUT", "/objects/a", body=b"x" * 100)
        resp = self.call("GET", "/usage")
        self.assertEqual((resp.status, resp.body), (200, b"0 KiB"))

    def test_usage_of_another_owner_needs_authorization(self):
        self.assertEqual(self.call("GET", "/usage", who="bob", params={"owner": "alice"}).status, 403)
        self.assertEqual(self.call("GET", "/usage", who="root", params={"owner": "alice"}).status, 200)

    def test_metrics_are_admin_only(self):
        self.assertEqual(self.call("GET", "/metrics").status, 403)
        self.call("PUT", "/objects/a", body=b"1")
        resp = self.call("GET", "/metrics", who="root")
        self.assertEqual(resp.status, 200)
        self.assertIn(b'blobstore_requests_total{method="PUT",status="201"} 1', resp.body)

    def test_unknown_methods_are_counted_as_other(self):
        self.call("TRACE", "/objects")
        self.assertEqual(self.handler.metrics.get("requests_total", method="OTHER", status=404), 1)

    def test_requests_are_rate_limited_per_principal(self):
        statuses = [self.call("GET", "/objects").status for _ in range(7)]
        self.assertEqual(statuses, [200] * 5 + [429] * 2)
        self.assertEqual(self.call("GET", "/objects", who="bob").status, 200)

    def test_rate_limit_refills_with_the_clock(self):
        for _ in range(6):
            self.call("GET", "/objects")
        self.now += 2
        self.assertEqual(self.call("GET", "/objects").status, 200)

    def test_bad_name_is_400(self):
        self.assertEqual(self.call("PUT", "/objects/.env", body=b"x").status, 400)

    def test_unknown_route_is_404(self):
        self.assertEqual(self.call("POST", "/objects/a").status, 404)


if __name__ == "__main__":
    unittest.main()
