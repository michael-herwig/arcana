"""Owner and object name rules, shared by the store and the request layer."""
import re

from .errors import BadRequest

NAME_PATTERN = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}")
TEMP_SUFFIX = ".tmp"


def check_name(value, what="name"):
    """Owner and object names are flat: no separators, no leading dot."""
    if not NAME_PATTERN.fullmatch(value):
        raise BadRequest("invalid %s: %r" % (what, value))
    return value
