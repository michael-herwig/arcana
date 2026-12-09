<p align="center">
  <img src="assets/arcana.svg" width="128" alt="arcana logo — an isometric cube with a gold outline and a cyan facet">
</p>

<h1 align="center">arcana</h1>

<p align="center">
  Personal grimoire — AI skills, rules &amp; agents, published with
  <a href="https://grimoire.rs"><code>grim</code></a>.
</p>

---

Every artifact here ships as a versioned OCI package under
`ghcr.io/michael-herwig/arcana/<name>`: add it with
[`grim`](https://grimoire.rs), pin it in a lockfile, update it like any
other dependency. Skills are plain markdown — client-neutral by design,
developed against Claude Code.

## hex — swarm orchestration

The flagship bundle: nine slash commands that take a feature from idea to
reviewed, ready-to-merge code with a tiered multi-agent swarm — not a single
agent following a script. The merge stays yours.

Per project, from the repository root:

```sh
grim init
grim add ghcr.io/michael-herwig/arcana/hex
```

Or globally, for every project: `grim add -g ghcr.io/michael-herwig/arcana/hex`.

| Command | Phase |
|---|---|
| `/hex-init` | Audit &amp; bootstrap a project for the swarm |
| `/hex-discuss` | Talk it through first — elaborate, grill, research; drains to a plan, an ADR, a goal loop, or a no |
| `/hex-loop` | Turn a settled goal into one paste-ready autonomous-run prompt |
| `/hex-plan` | Decompose a feature into a reviewed, contract-first TDD plan |
| `/hex-execute` | Implement it — parallel git worktrees, review-fix loop, commit |
| `/hex-review` | Pre-merge review (a client finder or the reviewer panel, plus a cross-model adversary) — findings and a verdict, never auto-fixes |
| `/hex-finalize` | Recompose the approved branch into a clean series, push, ready the PR — merge stays yours |
| `/hex-architect` | ADRs and trade-off analysis for hard-to-reverse decisions |
| `/hex-retro` | Consolidate recorded friction into a ledger and proposals |

Every orchestrator scales worker count, model choice, and review breadth
through one shared `low|medium|high|xhigh|max` tier grammar (`auto` by default), and
asks for exactly **one approval** before any work starts — no mid-flow
questions.

An opt-in second bundle, `hex-native`, adds a guard hook, permission rules and
nine worker agent definitions; it needs grim 0.17 or later. The recipe for an
unattended run is in [`hex/README.md`](hex/README.md#unattended-runs).

The full story — tier grammar, two-layer swarm memory, and how hex
compares to [spec-kit](https://github.com/github/spec-kit) and
[OpenSpec](https://openspec.dev) — lives in [`hex/README.md`](hex/README.md).

## nox — cross-model adversarial review

A change reviewed by the model that wrote it is not reviewed. `nox` runs
the review under a *different* AI harness — Claude Code, Codex, Copilot CLI
or OpenCode — headlessly, from an ephemeral git worktree built out of
synthetic commits with every instruction file, hook and agent-config file
neutralized. The reviewer sees the change, not your repository's
instructions.

Per project, from the repository root:

```sh
grim init
grim add ghcr.io/michael-herwig/arcana/nox
```

Or globally, for every project: `grim add -g ghcr.io/michael-herwig/arcana/nox`.

One skill, `nox-review`, plus the zero-dependency Python zipapp it shells
to; scopes are `code-diff` and `plan-artifact`, so it satisfies hex's
[adversary contract](hex/hex-core/references/adversary.md#adversary-contract)
as `/hex-review`'s cross-model gate. Findings come back as prose, stamped
untrusted, under a `containment:` line saying what the run actually
established rather than what it assumed. Details in
[`nox/README.md`](nox/README.md).

nox rides arcana's single release train: one `v*` tag publishes hex and nox
together, so nox's version is the arcana tag rather than a cadence of its
own.

## Layout

```
assets/   arcana logo (SVG source)
hex/      the hex and hex-native bundles — eleven skills, one rule, a hook,
          permission rules and nine agents
nox/      the nox bundle — the nox-review skill + the Python it ships
crates/   the hex CLI, hex-ui (web console components), hex-testkit
.agents/  hex dogfooding hex: the ADRs, plans, and research behind it
```

## License

Apache-2.0.
