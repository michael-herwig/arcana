import unittest

from blobstore.metrics import Metrics


class MetricsTest(unittest.TestCase):
    def test_counts_per_label_set(self):
        m = Metrics()
        m.inc("requests_total", method="GET", status=200)
        m.inc("requests_total", method="GET", status=200)
        m.inc("requests_total", method="PUT", status=201)
        self.assertEqual(m.get("requests_total", method="GET", status=200), 2)
        self.assertEqual(m.get("requests_total", method="PUT", status=201), 1)
        self.assertEqual(m.get("requests_total", method="GET", status=500), 0)

    def test_render_is_sorted_text(self):
        m = Metrics()
        m.inc("requests_total", method="PUT", status=201)
        m.inc("requests_total", method="GET", status=200)
        self.assertEqual(m.render(),
                         'blobstore_requests_total{method="GET",status="200"} 1\n'
                         'blobstore_requests_total{method="PUT",status="201"} 1\n')

    def test_empty_render_is_empty(self):
        self.assertEqual(Metrics().render(), "")

    def test_label_values_are_escaped(self):
        m = Metrics()
        m.inc("x", who='a"b\nc')
        self.assertEqual(m.render(), 'blobstore_x{who="a\\"b\\nc"} 1\n')

    def test_unlabelled_counter(self):
        m = Metrics()
        m.inc("starts")
        self.assertEqual(m.render(), "blobstore_starts 1\n")


if __name__ == "__main__":
    unittest.main()
