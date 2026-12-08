"""Runtime configuration, read from the environment."""
import os
from dataclasses import dataclass, field

DEFAULT_MAX_OBJECT_BYTES = 1024 * 1024


@dataclass(frozen=True)
class Config:
    root: str
    max_object_bytes: int = DEFAULT_MAX_OBJECT_BYTES
    tokens: dict = field(default_factory=dict)  # owner name -> bearer token
    admins: frozenset = frozenset()

    @classmethod
    def from_env(cls, env=None):
        env = os.environ if env is None else env
        root = env.get("BLOB_ROOT")
        if not root:
            raise ValueError("BLOB_ROOT is required")
        return cls(
            root=root,
            max_object_bytes=int(env.get("BLOB_MAX_BYTES", DEFAULT_MAX_OBJECT_BYTES)),
            tokens=parse_tokens(env.get("BLOB_TOKENS", "")),
            admins=frozenset(parse_list(env.get("BLOB_ADMINS", ""))),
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
