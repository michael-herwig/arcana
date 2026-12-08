"""Wiring: build a Handler from a Config."""
import time

from .audit import AuditLog
from .handler import Handler
from .storage import Store


def build_handler(config, clock=time.time):
    audit = None
    if config.audit_path:
        audit = AuditLog(config.audit_path, config.audit_max_bytes, config.audit_keep)
    return Handler(config, Store(config.root), clock=clock, audit=audit)
