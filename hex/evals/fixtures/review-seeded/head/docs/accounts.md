# Accounts

## Owners and tokens

Every bearer token in `BLOB_TOKENS` belongs to a name, and a name owns the
namespace of the same name. A request may only touch the namespace of the
caller. Names listed in `BLOB_ADMINS` and the `BLOB_ADMIN_TOKEN` login may
pass `owner=<name>` to reach any namespace.

## Service accounts

Automation gets its own token so it can be revoked without touching the
person's. A service account is a token whose name is the owner's name, a
dash, and a label: `alice-ci` is the `ci` account of `alice`. It acts for
`alice` and for nobody else, and it is not an admin.

Create one by adding `alice-ci=<token>` to `BLOB_TOKENS`. `python3 -m
blobstore account alice ci` prints the name for a given owner and label.

## Names

Owner and object names are 1 to 128 characters of letters, digits, dot,
underscore and dash, and never start with a dot. Because a dash is a legal
name character, `alice-ci` is also a valid owner of its own.
