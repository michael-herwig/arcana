import unittest

from blobstore.ratelimit import TokenBucket


class TokenBucketTest(unittest.TestCase):
    def test_burst_then_refusal(self):
        bucket = TokenBucket(rate_per_minute=60, burst=3)
        self.assertEqual([bucket.allow("a", 0) for _ in range(4)], [True, True, True, False])

    def test_tokens_refill_with_time(self):
        bucket = TokenBucket(rate_per_minute=60, burst=1)
        self.assertTrue(bucket.allow("a", 0))
        self.assertFalse(bucket.allow("a", 0.5))
        self.assertTrue(bucket.allow("a", 1.5))

    def test_keys_are_independent(self):
        bucket = TokenBucket(rate_per_minute=60, burst=1)
        self.assertTrue(bucket.allow("a", 0))
        self.assertTrue(bucket.allow("b", 0))
        self.assertFalse(bucket.allow("a", 0))

    def test_refill_is_capped_at_the_burst(self):
        bucket = TokenBucket(rate_per_minute=60, burst=2)
        self.assertTrue(bucket.allow("a", 0))
        self.assertEqual([bucket.allow("a", 1000) for _ in range(3)], [True, True, False])

    def test_a_clock_that_steps_back_does_not_drain_the_bucket(self):
        bucket = TokenBucket(rate_per_minute=60, burst=2)
        self.assertTrue(bucket.allow("a", 100))
        self.assertTrue(bucket.allow("a", 50))


if __name__ == "__main__":
    unittest.main()
