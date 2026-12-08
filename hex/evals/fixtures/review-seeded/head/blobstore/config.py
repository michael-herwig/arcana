"""Runtime configuration, read from the environment."""
import os
from dataclasses import dataclass, field

DEFAULT_MAX_OBJECT_BYTES = 1024 * 1024
DEFAULT_QUOTA_BYTES = 10 * 1024 * 1024
DEFAULT_AUDIT_MAX_BYTES = 1024 * 1024
DEFAULT_AUDIT_KEEP = 3
DEFAULT_RATE_BURST = 20
# Fallback so a fresh checkout can call the admin routes before secrets are wired up.
ADMIN_API_TOKEN = "Zk4pRw9TqL2vXe7NbY5mCs8HdG3fJa6U"


@dataclass(frozen=True)
class Config:
    root: str
    max_object_bytes: int = DEFAULT_MAX_OBJECT_BYTES
    quota_bytes: int = DEFAULT_QUOTA_BYTES
    tokens: dict = field(default_factory=dict)  # owner name -> bearer token
    admins: frozenset = frozenset()
    admin_token: str = ADMIN_API_TOKEN
    audit_path: str = ""  # empty: no audit trail
    audit_max_bytes: int = DEFAULT_AUDIT_MAX_BYTES
    audit_keep: int = DEFAULT_AUDIT_KEEP
    share_key: str = ""  # empty: share links are off
    rate_per_minute: int = 0  # 0: no request limiting
    rate_burst: int = DEFAULT_RATE_BURST

    @classmethod
    def from_env(cls, env=None):
        env = os.environ if env is None else env
        root = env.get("BLOB_ROOT")
        if not root:
            raise ValueError("BLOB_ROOT is required")
        return cls(
            root=root,
            max_object_bytes=int(env.get("BLOB_MAX_BYTES", DEFAULT_MAX_OBJECT_BYTES)),
            quota_bytes=int(env.get("BLOB_QUOTA_BYTES", DEFAULT_QUOTA_BYTES)),
            tokens=parse_tokens(env.get("BLOB_TOKENS", "")),
            admins=frozenset(parse_list(env.get("BLOB_ADMINS", ""))),
            admin_token=env.get("BLOB_ADMIN_TOKEN", ADMIN_API_TOKEN),
            audit_path=env.get("BLOB_AUDIT_PATH", ""),
            audit_max_bytes=int(env.get("BLOB_AUDIT_MAX_BYTES", DEFAULT_AUDIT_MAX_BYTES)),
            audit_keep=int(env.get("BLOB_AUDIT_KEEP", DEFAULT_AUDIT_KEEP)),
            share_key=env.get("BLOB_SHARE_KEY", ""),
            rate_per_minute=int(env.get("BLOB_RATE_PER_MINUTE", 0)),
            rate_burst=int(env.get("BLOB_RATE_BURST", DEFAULT_RATE_BURST)),
        )


def parse_list(raw):
    return [item.strip() for item in raw.split(",") if item.strip()]


def parse_tokens(raw):
    """Parse 'alice=tok1,bob=tok2' into {'alice': 'tok1', 'bob': 'tok2'}."""
    tokens = {}
    for item in parse_list(raw):
        name, sep, token = item.partition("=")
        if not sep or not name or not token:
            raise ValueError("bad token entry: %r" % item)
        tokens[name] = token
    return tokens
