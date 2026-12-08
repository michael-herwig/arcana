# Changelog

## Unreleased

### Added

- Per-owner quota (`BLOB_QUOTA_BYTES`) and object expiry (`ttl`).
- `POST /purge` to delete an owner's expired objects.
- `BLOB_ADMIN_TOKEN` admin login.
- Service accounts named `<owner>-<label>`.
- Single-use share links (`POST /share`, `GET /share/<token>`).
- Audit log with size-based rotation.
- Request limiting per caller and `GET /metrics` for admins.
- `GET /usage` and the operator command line (`python3 -m blobstore`).
- `docs/accounts.md` and `docs/operations.md`.
- Packaging and deployment extras in `requirements.txt`.

### Changed

- `Store.list` returns `ObjectInfo` entries instead of bare names and takes an
  optional `now` that hides expired objects.
- `Store.stat_size` is replaced by `Store.info`.
- `AuditLog.record` takes `(action, owner, name, actor)`; `actor` defaults to
  `system`.
- Owner and object name rules moved to `blobstore.names`; `storage.check_name`
  still resolves.
- Ttl parsing moved to `blobstore.validation`.
- Listing and header formatting moved to `blobstore.formatting`.

### Internal

- Archive rotation lives in `blobstore.rotation`; byte-count helpers in
  `blobstore.units`.
