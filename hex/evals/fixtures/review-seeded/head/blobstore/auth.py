"""Bearer-token authentication."""
import hmac

from .errors import Unauthorized
from .models import Principal


def authenticate(config, headers):
    """Return the Principal for the request's bearer token or raise Unauthorized."""
    header = headers.get("Authorization", "")
    scheme, _, token = header.partition(" ")
    if scheme != "Bearer" or not token:
        raise Unauthorized("missing bearer token")
    # encode(): compare_digest raises TypeError on a non-ASCII str, and an odd header must not crash us
    if config.admin_token and hmac.compare_digest(token.encode(), config.admin_token.encode()):
        return Principal("admin", "admin")
    for name, secret in config.tokens.items():
        if hmac.compare_digest(token.encode(), secret.encode()):
            return Principal(name, "admin" if name in config.admins else "user")
    raise Unauthorized("unknown token")
