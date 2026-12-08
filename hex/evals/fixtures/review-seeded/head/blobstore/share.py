"""Single-use share links: a signed capability to read one object without a bearer token."""
import hashlib
import hmac
import threading

from .errors import Forbidden, Gone, NotFound

_VERSION = "v1"


class ShareLinks:
    def __init__(self, key, store, clock):
        self._key = key.encode()
        self._store = store
        self._clock = clock
        self._lock = threading.Lock()
        self._used = set()

    def _sign(self, payload):
        return hmac.new(self._key, payload.encode(), hashlib.sha256).hexdigest()

    def create(self, owner, name, ttl):
        """Return a token valid for `ttl` seconds; owner and name are signed into it."""
        payload = "%s:%s:%s:%d" % (_VERSION, owner, name, int(self._clock()) + ttl)
        return "%s:%s" % (payload, self._sign(payload))

    def _verify(self, token):
        """Check the signature and shape of a token; return (version, owner, name, expires)."""
        payload, _, sig = token.rpartition(":")
        parts = payload.split(":")
        if len(parts) != 4 or not hmac.compare_digest(sig.encode(), self._sign(payload).encode()):
            raise Forbidden("invalid share link")
        version, owner, name, expires = parts
        if version != _VERSION:
            raise Gone("share link expired")
        return version, owner, name, int(expires)

    def inspect(self, token):
        """Return {'owner', 'name', 'expires_at'} for a correctly signed token, without using it."""
        _, owner, name, expires = self._verify(token)
        return {"owner": owner, "name": name, "expires_at": expires}

    def redeem(self, token):
        """Return (owner, name, data) for a valid share link."""
        _, owner, name, expires = self._verify(token)
        now = int(self._clock())
        if now >= expires:
            raise Gone("share link expired")
        with self._lock:
            if token in self._used:
                raise Gone("share link already used")
        info = self._store.info(owner, name)
        if info.expired(now):
            raise NotFound(name)
        data = self._store.get(owner, name)
        with self._lock:
            self._used.add(token)
        return owner, name, data
