"""Operator commands: python3 -m blobstore <command>."""
import argparse
import sys
import time

from .accounts import account_name
from .audit import AuditLog, NullAudit
from .config import Config
from .errors import BlobError
from .maintenance import clean_sidecars, namespace_report, summarize, usage_report, wipe
from .rotation import archives
from .storage import Store
from .units import format_size


def build_parser():
    parser = argparse.ArgumentParser(prog="blobstore", description="Operate a blobstore root.")
    sub = parser.add_subparsers(dest="command", required=True)
    for name, text in (("usage", "live KiB per owner"), ("report", "object count and size per owner")):
        p = sub.add_parser(name, help=text)
        p.add_argument("owners", nargs="+")
    p = sub.add_parser("purge", help="delete an owner's expired objects")
    p.add_argument("owner")
    p = sub.add_parser("clean", help="drop expiry sidecars whose object is gone")
    p.add_argument("owner")
    p = sub.add_parser("wipe", help="delete named objects, one audit line each")
    p.add_argument("owner")
    p.add_argument("names", nargs="+")
    p = sub.add_parser("account", help="print a service-account name")
    p.add_argument("owner")
    p.add_argument("label")
    p = sub.add_parser("audit-tail", help="print the last lines of the audit log")
    p.add_argument("-n", type=int, default=10)
    return parser


def _audit(config):
    if not config.audit_path:
        return NullAudit()
    return AuditLog(config.audit_path, config.audit_max_bytes, config.audit_keep)


def main(argv=None, env=None, out=None, clock=time.time):
    out = out or sys.stdout
    args = build_parser().parse_args(argv)
    if args.command == "account":
        print(account_name(args.owner, args.label), file=out)
        return 0
    config = Config.from_env(env)
    store = Store(config.root)
    now = int(clock())
    try:
        if args.command == "usage":
            print(summarize(usage_report(store, args.owners, now)), file=out)
        elif args.command == "report":
            counts = namespace_report(store, args.owners)
            for owner in args.owners:
                print("%s %d objects %s" % (owner, counts[owner], format_size(store.usage(owner))), file=out)
        elif args.command == "purge":
            print("purged %d" % store.purge_expired(args.owner, now), file=out)
        elif args.command == "clean":
            names = clean_sidecars(store, args.owner)
            print("dropped %d sidecars" % len(names), file=out)
        elif args.command == "wipe":
            print("removed %d" % wipe(store, _audit(config), args.owner, args.names), file=out)
        elif args.command == "audit-tail":
            if not config.audit_path:
                print("audit log is not configured", file=sys.stderr)
                return 1
            try:
                with open(config.audit_path) as fh:
                    lines = fh.read().splitlines()
            except FileNotFoundError:
                lines = []
            for line in lines[-args.n:] if args.n > 0 else []:
                print(line, file=out)
            print("archives: %d" % len(archives(config.audit_path)), file=out)
    except BlobError as exc:
        print("error: %s" % exc, file=sys.stderr)
        return 1
    return 0
