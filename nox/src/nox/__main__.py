"""`python -P -m nox`: the same shell the zipapp's own `__main__.py` calls.

Spell it `-P`: bare `-m` puts the cwd first on `sys.path`, so inside a checked-out
branch it could import a branch-authored `nox` package. The zipapp puts the archive first.
"""

from nox.cli import main

raise SystemExit(main())
