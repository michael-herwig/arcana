import unittest

from blobstore.units import KIB, MIB, format_size, kib, mib


class UnitsTest(unittest.TestCase):
    def test_kib(self):
        self.assertEqual(kib(0), 0)
        self.assertEqual(kib(2048), 2)
        self.assertEqual(kib(5000), 5)

    def test_mib_counts_whole_mebibytes(self):
        self.assertEqual(mib(3 * MIB + 5), 3)
        self.assertEqual(mib(MIB - 1), 0)

    def test_format_size(self):
        self.assertEqual(format_size(0), "0 B")
        self.assertEqual(format_size(KIB - 1), "1023 B")
        self.assertEqual(format_size(KIB), "1.0 KiB")
        self.assertEqual(format_size(1536), "1.5 KiB")
        self.assertEqual(format_size(5 * MIB // 2), "2.5 MiB")


if __name__ == "__main__":
    unittest.main()
