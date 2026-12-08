"""File-backed object store: one directory per owner, one file per object.

An object may carry an expiry instant, kept in a sidecar file under
`<owner>/.meta/`. Object names never start with a dot, so the sidecar
directory cannot collide with an object.
"""
import os
import threading
from dataclasses import dataclass

from .errors import NotFound
from .names import NAME_PATTERN as _NAME  # noqa: F401  (storage._NAME is imported by external tooling)
from .names import TEMP_SUFFIX, check_name


@dataclass(frozen=True)
class ObjectInfo:
    name: str
    size: int
    expires_at: int | None = None

    def expired(self, now):
        # Spec: an object stops being served at its expiry instant itself.
        return self.expires_at is not None and now >= self.expires_at


class Store:
    def __init__(self, root):
        self.root = root
        self._lock = threading.RLock()

    def _dir(self, owner):
        return os.path.join(self.root, check_name(owner, "owner"))

    def _path(self, owner, name):
        return os.path.join(self._dir(owner), check_name(name))

    def _meta_path(self, owner, name):
        return os.path.join(self._dir(owner), ".meta", check_name(name))

    def _write_meta(self, owner, name, expires_at):
        meta = self._meta_path(owner, name)
        if expires_at is None:
            if os.path.exists(meta):
                os.remove(meta)
            return
        os.makedirs(os.path.dirname(meta), exist_ok=True)
        with open(meta, "w") as fh:
            fh.write(str(expires_at))

    def _expires_at(self, owner, name):
        try:
            with open(self._meta_path(owner, name)) as fh:
                return int(fh.read())
        except FileNotFoundError:
            return None

    def info(self, owner, name):
        try:
            size = os.path.getsize(self._path(owner, name))
        except FileNotFoundError:
            raise NotFound(name) from None
        return ObjectInfo(name, size, self._expires_at(owner, name))

    def put(self, owner, name, data, expires_at=None):
        path = self._path(owner, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        tmp = path + TEMP_SUFFIX
        with self._lock:
            try:
                with open(tmp, "wb") as fh:
                    fh.write(data)
                os.replace(tmp, path)
            except BaseException:
                # Never leave a half-written temp file behind; the error still propagates.
                if os.path.exists(tmp):
                    os.remove(tmp)
                raise
            self._write_meta(owner, name, expires_at)

    def get(self, owner, name):
        try:
            with open(self._path(owner, name), "rb") as fh:
                return fh.read()
        except FileNotFoundError:
            raise NotFound(name) from None

    def delete(self, owner, name):
        with self._lock:
            try:
                os.remove(self._path(owner, name))
            except FileNotFoundError:
                raise NotFound(name) from None
            self._write_meta(owner, name, None)

    def exists(self, owner, name):
        return os.path.isfile(self._path(owner, name))

    def list(self, owner, now=None):
        """Return ObjectInfo entries (formerly bare names), sorted by name.

        With `now`, objects already expired at that instant are left out.
        """
        try:
            names = sorted(e.name for e in os.scandir(self._dir(owner)) if e.is_file())
        except FileNotFoundError:
            return []
        infos = [self.info(owner, name) for name in names]
        return [i for i in infos if now is None or not i.expired(now)]

    def usage(self, owner, now=None):
        """Total bytes held by an owner's objects (live ones only when `now` is given)."""
        return sum(i.size for i in self.list(owner, now))

    def orphan_sidecars(self, owner):
        """Names that have an expiry sidecar but no object, sorted."""
        meta_dir = os.path.join(self._dir(owner), ".meta")
        try:
            names = sorted(e.name for e in os.scandir(meta_dir) if e.is_file())
        except FileNotFoundError:
            return []
        return [n for n in names if not os.path.isfile(self._path(owner, n))]

    def drop_sidecar(self, owner, name):
        with self._lock:
            self._write_meta(owner, name, None)

    def purge_expired(self, owner, now):
        """Delete every expired object in an owner's namespace; return how many."""
        expired = [i.name for i in self.list(owner) if i.expired(now)]
        for name in expired:
            self.delete(owner, name)
        return len(expired)
