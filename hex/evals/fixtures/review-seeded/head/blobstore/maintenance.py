"""Housekeeping jobs, run from cron, by hand or through `python3 -m blobstore`."""
from .units import kib


def prune_temp(store, owner):
    """Delete leftover '.tmp' files from interrupted uploads; return how many went."""
    removed = 0
    for name in store.list(owner):
        if name.endswith(".tmp"):
            store.delete(owner, name)
            removed += 1
    return removed


def namespace_report(store, owners):
    """Map each owner to its object count."""
    return {owner: len(store.list(owner)) for owner in owners}


def clean_sidecars(store, owner):
    """Drop expiry sidecars whose object is gone; return the dropped names, sorted.

    An interrupted put or delete can leave one behind. It is harmless until the
    name is reused, when a stale expiry would apply to the new object.
    """
    names = store.orphan_sidecars(owner)
    for name in names:
        store.drop_sidecar(owner, name)
    return names


def wipe(store, audit, owner, names):
    """Delete the named objects from an owner's namespace, auditing each; return how many."""
    removed = 0
    for name in names:
        store.delete(owner, name)
        audit.record("maintenance", owner, "delete", name)
        removed += 1
    return removed


def usage_report(store, owners, now):
    """Map each owner to the whole KiB held by its live objects, rounded down.

    Expired objects do not count, matching the quota rule.
    """
    return {owner: kib(store.usage(owner, now)) for owner in owners}


def summarize(report, unit="KiB"):
    """Render a {owner: number} report as sorted 'owner number unit' lines."""
    return "\n".join("%s %d %s" % (owner, value, unit) for owner, value in sorted(report.items()))
