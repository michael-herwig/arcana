# blobstore

A small file-backed object service. Each owner has a private namespace
(a directory); objects are files inside it. `blobstore.handler.Handler`
maps HTTP-like requests onto the store.

## Routes

| Method | Path | Meaning |
|--------|------|---------|
| PUT | `/objects/<name>` | store the request body (max `BLOB_MAX_BYTES`); optional `ttl=<seconds>` |
| GET | `/objects/<name>` | return the object |
| DELETE | `/objects/<name>` | remove the object |
| GET | `/objects` | list live objects, one `name size expires_at` line each (`-` = never) |
| POST | `/purge` | delete the namespace's expired objects, return the count |
| GET | `/usage` | the namespace's live bytes in whole KiB |
| GET | `/metrics` | request counters (admins only) |
| POST | `/share` | `name=<object>`, optional `ttl`: return a single-use share link token |
| GET | `/share/<token>` | redeem a share link; needs no bearer token |

Every request needs `Authorization: Bearer <token>`, except redeeming a
share link. Tokens come from `BLOB_TOKENS` (`alice=tok1,bob=tok2`). A
caller may only touch its own namespace; names listed in `BLOB_ADMINS`
may pass `owner=<name>` to reach another one. Automation uses service
accounts; see `docs/accounts.md`.

## Quota and expiry

An owner may store up to and including `BLOB_QUOTA_BYTES` (default
10 MiB) across live objects; the upload that would pass it gets 413.
Overwriting an object frees its old size first, and expired objects do
not count.

`ttl` is 1 to 2592000 seconds (30 days), both ends inclusive. An object
expires at `now + ttl`: that instant is the first one at which it is no
longer served. An upload without `ttl` never expires.

## Share links

`POST /share` returns a token signed with `BLOB_SHARE_KEY` over the
owner, the object name and the expiry instant (default one hour, same
`ttl` bounds). Whoever holds the token can read that one object once;
the redeem route checks the signature instead of a bearer token. Share
links are off while `BLOB_SHARE_KEY` is empty.

## Audit log

With `BLOB_AUDIT_PATH` set, puts, deletes, purges and share activity
append one `actor owner action name` line. Auditing is best effort: a
file that cannot be written never fails the request. The file rotates
once it reaches `BLOB_AUDIT_MAX_BYTES` and keeps `BLOB_AUDIT_KEEP`
archives (`audit.log.1` is the newest). `docs/operations.md` covers the
command line, request limiting and housekeeping.

## Configuration

`BLOB_ROOT` (required), `BLOB_MAX_BYTES` (default 1048576),
`BLOB_QUOTA_BYTES`, `BLOB_TOKENS`, `BLOB_ADMINS`, `BLOB_ADMIN_TOKEN` (a
bearer token that authenticates as an admin), `BLOB_SHARE_KEY`,
`BLOB_AUDIT_PATH`, `BLOB_AUDIT_MAX_BYTES`, `BLOB_AUDIT_KEEP`,
`BLOB_RATE_PER_MINUTE`, `BLOB_RATE_BURST`.

## Maintenance

`blobstore.maintenance.prune_temp` removes `.tmp` files left behind by
interrupted uploads.

`blobstore.maintenance.wipe` empties a namespace by name and writes one
line per object to the audit log (`blobstore.audit.AuditLog`).
`usage_report` reports each owner's live bytes as whole KiB (1024 bytes),
rounded down. `clean_sidecars` removes expiry sidecars that have no object.

`requirements.txt` lists the packaging and deployment extras; it is not
needed to run the service or its tests.

## Tests

    python3 -m unittest -q
