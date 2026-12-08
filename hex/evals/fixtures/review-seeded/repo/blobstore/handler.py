"""HTTP-like request handler: routing, authentication, per-owner authorization."""
from .auth import authenticate
from .errors import BlobError, Forbidden, NotFound, TooLarge
from .models import Response

_PREFIX = "/objects"


class Handler:
    def __init__(self, config, store):
        self.config = config
        self.store = store

    def handle(self, req):
        """Run one request; every BlobError becomes a Response with its status."""
        try:
            principal = authenticate(self.config, req.headers)
            return self._route(principal, req)
        except BlobError as exc:
            return Response(exc.status, str(exc).encode())

    def _route(self, principal, req):
        if req.path == _PREFIX and req.method == "GET":
            return self._list(principal, req)
        if req.path.startswith(_PREFIX + "/"):
            name = req.path[len(_PREFIX) + 1:]
            action = {"PUT": self._put, "GET": self._get, "DELETE": self._delete}.get(req.method)
            if action:
                return action(principal, req, name)
        raise NotFound(req.path)

    def _authorize(self, principal, owner):
        if owner != principal.name and not principal.is_admin:
            raise Forbidden("not your namespace")

    def _owner(self, principal, req):
        owner = req.params.get("owner", principal.name)
        self._authorize(principal, owner)
        return owner

    def _put(self, principal, req, name):
        owner = self._owner(principal, req)
        if len(req.body) > self.config.max_object_bytes:
            raise TooLarge("object exceeds %d bytes" % self.config.max_object_bytes)
        self.store.put(owner, name, req.body)
        return Response(201)

    def _get(self, principal, req, name):
        owner = self._owner(principal, req)
        data = self.store.get(owner, name)
        size = self.store.stat_size(owner, name)
        return Response(200, data, {"Content-Length": str(size)})

    def _delete(self, principal, req, name):
        self.store.delete(self._owner(principal, req), name)
        return Response(204)

    def _list(self, principal, req):
        names = self.store.list(self._owner(principal, req))
        return Response(200, "\n".join(names).encode())
