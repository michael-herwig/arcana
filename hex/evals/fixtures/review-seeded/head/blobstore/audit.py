"""Append-only audit trail. One line per action; the file is rotated by size."""
import os

from .rotation import rotate


class AuditLog:
    def __init__(self, path, max_bytes=1024 * 1024, keep=3):
        self.path = path
        self.max_bytes = max_bytes
        self.keep = keep

    def record(self, action, owner, name, actor="system"):
        """Append one 'actor owner action name' line.

        Auditing is best effort: an unwritable file never fails the caller.
        """
        line = "%s %s %s %s\n" % (actor, owner, action, name)
        try:
            self._rotate_if_full()
            with open(self.path, "a") as fh:
                fh.write(line)
        except OSError:
            pass  # an unwritable audit file must not fail the request it describes

    def _rotate_if_full(self):
        try:
            size = os.path.getsize(self.path)
        except FileNotFoundError:
            return
        if size < self.max_bytes:
            return
        rotate(self.path, self.keep)


class NullAudit:
    """Stands in when no audit path is configured."""

    def record(self, *args, **kwargs):
        pass
