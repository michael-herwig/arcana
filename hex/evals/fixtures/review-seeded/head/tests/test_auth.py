import unittest

from blobstore.auth import authenticate
from blobstore.config import Config
from blobstore.errors import Unauthorized


class AuthTest(unittest.TestCase):
    def setUp(self):
        self.config = Config(root="/unused", tokens={"alice": "tok-a", "bob": "tok-b"},
                             admins=frozenset({"bob"}), admin_token="tok-admin")

    def test_valid_token(self):
        principal = authenticate(self.config, {"Authorization": "Bearer tok-a"})
        self.assertEqual(principal.name, "alice")
        self.assertFalse(principal.is_admin)

    def test_admin_role_from_config(self):
        principal = authenticate(self.config, {"Authorization": "Bearer tok-b"})
        self.assertTrue(principal.is_admin)

    def test_admin_token_is_admin(self):
        principal = authenticate(self.config, {"Authorization": "Bearer tok-admin"})
        self.assertEqual((principal.name, principal.is_admin), ("admin", True))

    def test_empty_admin_token_disables_the_admin_login(self):
        config = Config(root="/unused", admin_token="")
        with self.assertRaises(Unauthorized):
            authenticate(config, {"Authorization": "Bearer x"})

    def test_missing_header(self):
        with self.assertRaises(Unauthorized):
            authenticate(self.config, {})

    def test_wrong_scheme(self):
        with self.assertRaises(Unauthorized):
            authenticate(self.config, {"Authorization": "Basic tok-a"})

    def test_unknown_token(self):
        with self.assertRaises(Unauthorized):
            authenticate(self.config, {"Authorization": "Bearer nope"})

    def test_non_ascii_token_is_unauthorized_not_a_crash(self):
        with self.assertRaises(Unauthorized):
            authenticate(self.config, {"Authorization": "Bearer tök"})


if __name__ == "__main__":
    unittest.main()
