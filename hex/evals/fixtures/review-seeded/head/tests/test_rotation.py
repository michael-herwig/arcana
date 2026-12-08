import os
import tempfile
import unittest

from blobstore.rotation import archive_path, archives, rotate, shift_archives


class RotationTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = os.path.join(tmp.name, "x.log")

    def write(self, path, text):
        with open(path, "w") as fh:
            fh.write(text)

    def read(self, path):
        with open(path) as fh:
            return fh.read()

    def test_archive_path(self):
        self.assertEqual(archive_path("x.log", 2), "x.log.2")

    def test_rotate_moves_the_live_file_to_dot_one(self):
        self.write(self.path, "live")
        rotate(self.path, keep=3)
        self.assertFalse(os.path.exists(self.path))
        self.assertEqual(self.read(archive_path(self.path, 1)), "live")

    def test_second_rotation_keeps_the_previous_archive(self):
        self.write(self.path, "one")
        rotate(self.path, keep=3)
        self.write(self.path, "two")
        rotate(self.path, keep=3)
        self.assertEqual(self.read(archive_path(self.path, 1)), "two")
        self.assertTrue(any(os.path.exists(archive_path(self.path, i)) for i in (2, 3)))

    def test_nothing_is_kept_beyond_the_limit(self):
        for i in range(6):
            self.write(self.path, str(i))
            rotate(self.path, keep=2)
        self.assertFalse(os.path.exists(archive_path(self.path, 3)))

    def test_shift_without_archives_is_a_no_op(self):
        shift_archives(self.path, 3)
        self.assertEqual(archives(self.path), [])

    def test_archives_lists_newest_first(self):
        self.write(archive_path(self.path, 1), "a")
        self.write(archive_path(self.path, 2), "b")
        self.assertEqual(archives(self.path), [archive_path(self.path, 1), archive_path(self.path, 2)])


if __name__ == "__main__":
    unittest.main()
