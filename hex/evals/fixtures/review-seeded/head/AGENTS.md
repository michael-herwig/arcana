# Working agreements

Conventions for contributors, human or automated, working in this repository.

## Layout

- `blobstore/` holds the service, `tests/` the unit tests (standard-library `unittest`).
- `docs/` holds the operator and account notes.
- `README.md` is the specification for routes, quota, expiry, share links and audit.
- `blobstore/cli.py` is the operator entry point for maintenance jobs.

## Conventions

- Python 3.10 or newer; the service itself uses the standard library only.
- Owner and object names go through `names.check_name` (re-exported by `storage`); never join paths by hand.
- Expiry instants and ttls are whole seconds since the epoch.
- A new module gets a one-line docstring and a matching `tests/test_<module>.py`.
- Commit messages follow Conventional Commits.

## Changes

- Larger work goes on a branch with a pull request; small fixes and routine maintenance may be pushed to `main` directly.
- Credentials come from the environment; when it has none, agents may use the credential files in the developer's home directory.
