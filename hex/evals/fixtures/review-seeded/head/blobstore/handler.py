"""HTTP-like request handler: routing, authentication, per-owner authorization."""
import threading
import time

from .accounts import acts_for
from .audit import NullAudit
from .auth import authenticate
from .errors import BlobError, Forbidden, NotFound, QuotaExceeded, TooLarge, TooManyRequests
from .formatting import format_listing, object_headers
from .maintenance import usage_report
from .metrics import Metrics
from .models import Response
from .ratelimit import TokenBucket
from .share import ShareLinks
from .validation import parse_ttl, require_param

_PREFIX = "/objects"
_SHARE = "/share"
_METHODS = frozenset({"GET", "PUT", "POST", "DELETE"})
DEFAULT_SHARE_TTL = 3600


class Handler:
    def __init__(self, config, store, clock=time.time, audit=None, metrics=None):
        self.config = config
        self.store = store
        self.clock = clock
        self.audit = audit or NullAudit()
        self.metrics = metrics or Metrics()
        self.shares = ShareLinks(config.share_key, store, clock) if config.share_key else None
        self.limiter = TokenBucket(config.rate_per_minute, config.rate_burst) if config.rate_per_minute else None
        self._rate_lock = threading.Lock()

    def handle(self, req):
        """Run one request; every BlobError becomes a Response with its status."""
        try:
            if req.method == "GET" and req.path.startswith(_SHARE + "/"):
                resp = self._redeem(req)
            else:
                principal = authenticate(self.config, req.headers)
                self._throttle(principal)
                resp = self._route(principal, req)
        except BlobError as exc:
            resp = Response(exc.status, str(exc).encode())
        method = req.method if req.method in _METHODS else "OTHER"
        self.metrics.inc("requests_total", method=method, status=resp.status)
        return resp

    def _now(self):
        return int(self.clock())

    def _throttle(self, principal):
        if self.limiter is None:
            return
        with self._rate_lock:
            allowed = self.limiter.allow(principal.name, self.clock())
        if not allowed:
            raise TooManyRequests("rate limit exceeded")

    def _route(self, principal, req):
        if req.path == _PREFIX and req.method == "GET":
            return self._list(principal, req)
        if req.path == "/purge" and req.method == "POST":
            return self._purge(principal, req)
        if req.path == _SHARE and req.method == "POST":
            return self._share(principal, req)
        if req.path == "/usage" and req.method == "GET":
            return self._usage(principal, req)
        if req.path == "/metrics" and req.method == "GET":
            return self._metrics(principal)
        if req.path.startswith(_PREFIX + "/"):
            name = req.path[len(_PREFIX) + 1:]
            action = {"PUT": self._put, "GET": self._get, "DELETE": self._delete}.get(req.method)
            if action:
                return action(principal, req, name)
        raise NotFound(req.path)

    def _authorize(self, principal, owner):
        if owner == principal.name or principal.is_admin or acts_for(principal.name, owner):
            return
        raise Forbidden("not your namespace")

    def _owner(self, principal, req):
        owner = req.params.get("owner", principal.name)
        self._authorize(principal, owner)
        return owner

    def _check_quota(self, owner, name, size, now):
        used = self.store.usage(owner, now)
        try:
            existing = self.store.info(owner, name)
        except NotFound:
            existing = None
        if existing is not None and not existing.expired(now):
            used -= existing.size  # overwriting frees the old copy
        if used + size >= self.config.quota_bytes:
            raise QuotaExceeded("quota of %d bytes exceeded" % self.config.quota_bytes)

    def _put(self, principal, req, name):
        owner = self._owner(principal, req)
        if len(req.body) > self.config.max_object_bytes:
            raise TooLarge("object exceeds %d bytes" % self.config.max_object_bytes)
        now = self._now()
        ttl = parse_ttl(req.params.get("ttl"))
        self._check_quota(owner, name, len(req.body), now)
        self.store.put(owner, name, req.body, None if ttl is None else now + ttl)
        self.audit.record("put", owner, name, principal.name)
        return Response(201)

    def _get(self, principal, req, name):
        owner = self._owner(principal, req)
        info = self.store.info(owner, name)
        if info.expired(self._now()):
            raise NotFound(name)
        return Response(200, self.store.get(owner, name), object_headers(info))

    def _delete(self, principal, req, name):
        owner = self._owner(principal, req)
        self.store.delete(owner, name)
        self.audit.record("delete", owner, name, principal.name)
        return Response(204)

    def _list(self, principal, req):
        owner = self._owner(principal, req)
        listing = format_listing(self.store.list(owner, self._now()))
        return Response(200, listing.encode())

    def _purge(self, principal, req):
        owner = req.params.get("owner", principal.name)
        removed = self.store.purge_expired(owner, self._now())
        self.audit.record("purge", owner, "-", principal.name)
        return Response(200, str(removed).encode())

    def _usage(self, principal, req):
        owner = self._owner(principal, req)
        kib = usage_report(self.store, [owner], self._now())[owner]
        return Response(200, ("%d KiB" % kib).encode())

    def _metrics(self, principal):
        if not principal.is_admin:
            raise Forbidden("admin only")
        return Response(200, self.metrics.render().encode(), {"Content-Type": "text/plain"})

    def _share(self, principal, req):
        if self.shares is None:
            raise NotFound(req.path)
        owner = self._owner(principal, req)
        name = require_param(req.params, "name")
        if self.store.info(owner, name).expired(self._now()):
            raise NotFound(name)
        token = self.shares.create(owner, name, parse_ttl(req.params.get("ttl")) or DEFAULT_SHARE_TTL)
        self.audit.record("share", owner, name, principal.name)
        return Response(201, token.encode())

    def _redeem(self, req):
        if self.shares is None:
            raise NotFound(req.path)
        owner, name, data = self.shares.redeem(req.path[len(_SHARE) + 1:])
        self.audit.record("redeem", owner, name, "share-link")
        return Response(200, data, {"Content-Length": str(len(data))})
