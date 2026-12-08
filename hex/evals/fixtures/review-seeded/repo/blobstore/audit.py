"""Append-only audit trail for maintenance actions."""


class AuditLog:
    def __init__(self, path):
        self.path = path

    def record(self, actor, owner, action, name):
        """Append one 'actor owner action name' line."""
        with open(self.path, "a") as fh:
            fh.write("%s %s %s %s\n" % (actor, owner, action, name))
