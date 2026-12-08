"""Response bodies and headers."""


def format_listing(infos):
    """One 'name size expires_at' line per object; '-' marks no expiry."""
    return "\n".join("%s %d %s" % (i.name, i.size, i.expires_at or "-") for i in infos)


def object_headers(info):
    headers = {"Content-Length": str(info.size)}
    if info.expires_at is not None:
        headers["X-Expires-At"] = str(info.expires_at)
    return headers
