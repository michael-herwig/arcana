"""Request-parameter parsing shared by the routes."""
from .errors import BadRequest

MAX_TTL_SECONDS = 30 * 24 * 3600


def parse_int(raw, what):
    try:
        return int(raw)
    except ValueError:
        raise BadRequest("%s must be an integer" % what) from None


def parse_ttl(raw, maximum=MAX_TTL_SECONDS):
    """Return the ttl in seconds, or None when the request carries none."""
    if raw is None:
        return None
    ttl = parse_int(raw, "ttl")
    if not 1 <= ttl <= maximum:  # spec: 1 second to 30 days, both ends inclusive
        raise BadRequest("ttl must be between 1 and %d seconds" % maximum)
    return ttl


def require_param(params, key):
    value = params.get(key)
    if not value:
        raise BadRequest("missing parameter: %s" % key)
    return value
