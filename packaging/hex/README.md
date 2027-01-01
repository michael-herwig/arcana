# hex

`hex` is the command-line tool behind the hex agent skills of the arcana repository. It keeps the project state that the skills read and write, so a swarm of AI agents can plan, execute, review and land work. State lives in files, not in conversation memory.

## What it does

The subcommands fall into five groups.

- **Project state.** `status`, `kb`, `config`, `doctor` and `lint` report the hex state, record checks, resolve preferences and validate records.
- **Plans and work.** `plan`, `width`, `brief`, `next` and `worktree` lint and transition plans, derive worker width, print step briefs and manage pipeline worktrees.
- **Review and landing.** `review`, `finalize` and `handoff` handle review ranges, the finding ledger, verdicts, the pre-finalize backup ref and the closing block.
- **Goal loops.** `goal`, `queue`, `track`, `consent` and `retro` run unattended loops, keep the decision queue, verify the human's signed answers and hold the friction inbox.
- **Guards and servers.** `guard` is the hook that enforces hex state, `mcp` serves the MCP tools and the session console, and `gate` runs the gate daemon.

## Who uses it

- The hex skills call `hex` for every deterministic check, such as plan linting and state lookup.
- The `hex-mcp` MCP server and its local web console run from `hex mcp`.
- The gate daemon, `hex gate`, pairs a human's browser and relays signed consent answers.

## Console over SSH

The console listens on `127.0.0.1` on a port the system picks. Fix the port to keep one SSH forward across sessions: set `HEX_CONSOLE_PORT` where the agent runs, or pass `hex mcp --port <port>`.

```sh
# on the remote machine, before the agent starts
export HEX_CONSOLE_PORT=39611
# on your machine
ssh -L 39611:127.0.0.1:39611 <host>
```

When the port cannot be bound, for example because a second session holds it, the console takes a free one and prints a `warning:` line on stderr. The console links carry the real port.

## Platforms

Six platforms, built from the release archives of the GitHub Release:

- Linux amd64 and arm64 (static musl builds)
- macOS amd64 and arm64
- Windows amd64 and arm64

## Signing

Every platform of a release is signed keylessly and carries a CycloneDX SBOM attestation. Both are verified before the floating tags move.

## Licence

Apache-2.0.

## Read more

- [Repository](https://github.com/michael-herwig/arcana)
- [hex skills and bundles](https://github.com/michael-herwig/arcana/blob/main/hex/README.md)
- [Design constitution](https://github.com/michael-herwig/arcana/blob/main/hex/DESIGN.md)
- [Console decision record](https://github.com/michael-herwig/arcana/blob/main/.agents/adrs/adr_0030_hex_console.md)
- [Changelog](https://github.com/michael-herwig/arcana/blob/main/CHANGELOG.md)
- [Issues](https://github.com/michael-herwig/arcana/issues)
