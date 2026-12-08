"""Service accounts: automation identities that act for one owner."""

SEPARATOR = "-"


def account_name(owner, label):
    """Name of the service account `label` of `owner`."""
    return "%s%s%s" % (owner, SEPARATOR, label)


def acts_for(name, owner):
    """True when the principal `name` is a service account of `owner`."""
    return name.startswith(owner)
