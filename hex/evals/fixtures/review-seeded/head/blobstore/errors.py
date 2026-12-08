"""Error types; each carries the status the handler reports for it."""


class BlobError(Exception):
    status = 500


class BadRequest(BlobError):
    status = 400


class Unauthorized(BlobError):
    status = 401


class Forbidden(BlobError):
    status = 403


class NotFound(BlobError):
    status = 404


class TooLarge(BlobError):
    status = 413


class QuotaExceeded(TooLarge):
    """The owner's namespace is full; reported with the same status as an oversized object."""


class TooManyRequests(BlobError):
    status = 429


class Gone(BlobError):
    status = 410
