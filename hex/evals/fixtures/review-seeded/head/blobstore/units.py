"""Byte-count helpers for reports."""

KIB = 1024
MIB = KIB * 1024


def kib(n):
    """Convert a byte count to KiB."""
    return round(n / KIB)


def mib(n):
    """Convert a byte count to whole MiB."""
    return n // MIB


def format_size(n):
    """Render a byte count for people: bytes below 1 KiB, else one decimal in KiB or MiB."""
    if n < KIB:
        return "%d B" % n
    if n < MIB:
        return "%.1f KiB" % (n / KIB)
    return "%.1f MiB" % (n / MIB)
