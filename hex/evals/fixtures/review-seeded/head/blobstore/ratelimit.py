"""Per-principal request limiting with a token bucket."""


class TokenBucket:
    def __init__(self, rate_per_minute, burst):
        self.rate = rate_per_minute / 60.0
        self.burst = burst
        self._state = {}  # key -> (tokens, last seen)

    def allow(self, key, now):
        """Spend one token for `key`; False when the bucket is empty."""
        tokens, stamp = self._state.get(key, (float(self.burst), now))
        tokens = min(float(self.burst), tokens + max(0.0, now - stamp) * self.rate)
        if tokens < 1.0:
            self._state[key] = (tokens, now)
            return False
        self._state[key] = (tokens - 1.0, now)
        return True
