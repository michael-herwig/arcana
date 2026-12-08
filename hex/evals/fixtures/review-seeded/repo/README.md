# blobstore

A small file-backed object service. Each owner has a private namespace
(a directory); objects are files inside it. `blobstore.handler.Handler`
maps HTTP-like requests onto the store.

## Routes

| Method | Path | Meaning |
|--------|------|---------|
| PUT | `/objects/<name>` | store the request body (max `BLOB_MAX_BYTES`) |
| GET | `/objects/<name>` | return the object |
| DELETE | `/objects/<name>` | remove the object |
| GET | `/objects` | list the namespace, one name per line |

Every request needs `Authorization: Bearer <token>`. Tokens come from
`BLOB_TOKENS` (`alice=tok1,bob=tok2`). A caller may only touch its own
namespace; names listed in `BLOB_ADMINS` may pass `owner=<name>` to reach
another one.

## Configuration

`BLOB_ROOT` (required), `BLOB_MAX_BYTES` (default 1048576), `BLOB_TOKENS`,
`BLOB_ADMINS`.

## Maintenance

`blobstore.maintenance.prune_temp` removes `.tmp` files left behind by
interrupted uploads.

`blobstore.maintenance.wipe` empties a namespace by name and writes one
line per object to the audit log (`blobstore.audit.AuditLog`).

`requirements.txt` lists the packaging and deployment extras; it is not
needed to run the service or its tests.

## Tests

    python3 -m unittest -q
