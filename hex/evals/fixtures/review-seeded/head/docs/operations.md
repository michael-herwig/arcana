# Operations

## Command line

`python3 -m blobstore <command>` reads the same environment as the service.

| Command | Does |
|---------|------|
| `usage <owner>...` | whole KiB held by live objects, rounded down |
| `report <owner>...` | object count and size per owner |
| `purge <owner>` | delete the owner's expired objects |
| `clean <owner>` | drop expiry sidecars whose object is gone |
| `wipe <owner> <name>...` | delete the named objects, one audit line each |
| `account <owner> <label>` | print a service-account name |
| `audit-tail [-n N]` | last lines of the audit log and the archive count |

A command that hits a missing object or an invalid name prints `error: ...`
and exits 1.

## Request limiting

`BLOB_RATE_PER_MINUTE` turns on a token bucket per caller name; 0 (the
default) leaves it off. `BLOB_RATE_BURST` is the bucket size (default 20).
A caller that runs dry gets 429 until the bucket refills. Share-link
redemption is not limited because it carries no caller.

## Metrics

Admins can read `GET /metrics`: a `blobstore_requests_total` counter per
method and status in the Prometheus text format. Methods other than GET,
PUT, POST and DELETE are counted as `OTHER`.

## Audit log

Set `BLOB_AUDIT_PATH` to keep one line per put, delete, purge and share
action. The file rotates when it reaches `BLOB_AUDIT_MAX_BYTES`; the
newest archive is `audit.log.1` and `BLOB_AUDIT_KEEP` archives are kept.
`audit-tail` prints the end of the live file.

## Expiry housekeeping

Expired objects stop being served at once but stay on disk until a purge.
Run `purge` per owner from cron. An interrupted put or delete can leave an
expiry sidecar without an object; `clean` removes those.
