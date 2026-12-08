"""File-backed object store: one directory per owner, one file per object."""
import os
import re

from .errors import BadRequest, NotFound

_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}")


def check_name(value, what="name"):
    """Owner and object names are flat: no separators, no leading dot."""
    if not _NAME.fullmatch(value):
        raise BadRequest("invalid %s: %r" % (what, value))
    return value


class Store:
    def __init__(self, root):
        self.root = root

    def _dir(self, owner):
        return os.path.join(self.root, check_name(owner, "owner"))

    def _path(self, owner, name):
        return os.path.join(self._dir(owner), check_name(name))

    def put(self, owner, name, data):
        path = self._path(owner, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        tmp = path + ".tmp"
        with open(tmp, "wb") as fh:
            fh.write(data)
        os.replace(tmp, path)

    def get(self, owner, name):
        try:
            with open(self._path(owner, name), "rb") as fh:
                return fh.read()
        except FileNotFoundError:
            raise NotFound(name) from None

    def delete(self, owner, name):
        try:
            os.remove(self._path(owner, name))
        except FileNotFoundError:
            raise NotFound(name) from None

    def exists(self, owner, name):
        return os.path.isfile(self._path(owner, name))

    def stat_size(self, owner, name):
        try:
            return os.path.getsize(self._path(owner, name))
        except FileNotFoundError:
            raise NotFound(name) from None

    def list(self, owner):
        """Return the names in an owner's namespace, sorted."""
        try:
            return sorted(e.name for e in os.scandir(self._dir(owner)) if e.is_file())
        except FileNotFoundError:
            return []
