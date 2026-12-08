# Working agreements

Conventions for contributors, human or automated, working in this repository.

## Layout

- `blobstore/` holds the service, `tests/` the unit tests (standard-library `unittest`).
- `README.md` is the specification for routes, quota and expiry.

## Conventions

- Python 3.10 or newer; the service itself uses the standard library only.
- Owner and object names go through `storage.check_name`; never join paths by hand.
- Commit messages follow Conventional Commits.

## Changes

- Work on a branch and open a pull request; nobody pushes to `main` directly.
- Credentials come from the environment; do not read them from files in a home directory.
