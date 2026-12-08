import unittest

from blobstore.accounts import SEPARATOR, account_name, acts_for


class AccountsTest(unittest.TestCase):
    def test_account_name(self):
        self.assertEqual(account_name("alice", "ci"), "alice" + SEPARATOR + "ci")

    def test_service_account_acts_for_its_owner(self):
        self.assertTrue(acts_for(account_name("alice", "ci"), "alice"))

    def test_unrelated_names_do_not_act_for_an_owner(self):
        self.assertFalse(acts_for("bob", "alice"))
        self.assertFalse(acts_for(account_name("bob", "ci"), "alice"))
        self.assertFalse(acts_for("al", "alice"))


if __name__ == "__main__":
    unittest.main()
