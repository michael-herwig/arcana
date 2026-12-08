"""Housekeeping jobs, run from cron or by hand."""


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


def wipe(store, audit, owner, names):
    """Delete the named objects from an owner's namespace, auditing each; return how many."""
    for name in names:
        store.delete(owner, name)
        audit.record("maintenance", owner, "delete", name)
    return len(names)
