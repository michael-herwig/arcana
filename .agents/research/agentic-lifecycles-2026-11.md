# Research: Agentic software-development lifecycles and comparable suites

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** in part, the eleven E3a charter files: `openspec-framework-analysis.md`, `spec-federation-multi-repo.md`, `plan-schema-evolution.md`, `discuss-competitive-delta.md`, `discuss-exec-perf-competitive-sdd.md`, `discuss-exec-perf-competitive-swarm.md`, `discuss-exec-perf-community-orchestration.md`, `discuss-exec-perf-priorart.md`, `discuss-exec-perf-competitive-products.md`, `discuss-finalize-teams-agent-field.md`, `discuss-finalize-teams-oss-landscape.md`. Axes 1 to 3 of `discuss-exec-perf-priorart.md` were not re-read and stay valid as written.
**Feeds:** plan_arcana_overhaul Phase 3 (finalize contribution policy, width), Phase 4 (native runtime, guards), Phase 5 (instruction diet); ADR amendments 0002, 0004, 0009, 0010, 0013, 0014, 0016, 0017, 0020; new ADR 0022 (runtime stance, derived width); `hex/DESIGN.md:268-350` refresh.
**Method:** 12 research workers (one brief each; window 2026-07 to 2026-11; retrieval 2026-11-27), one synthesis worker, 8 sceptic checks of the headline claims. Sources are vendor docs, changelogs, GitHub API and policy files. Claude Code docs pages are undated, so feature dates come from version numbers. The search budget was exhausted: workers fetched known URLs, so "not found" means "not looked for". Many pages came through a small-model fetch summary. Plan "Premise check" corrections are applied.

## Scope

Lifecycle models and comparable suites for agent-assisted software delivery: vendor and standards-body models, IDE spec modes, spec frameworks, method packs, swarm suites, first-party CLI agent features, cloud agents and PR automation, fan-out limits, and OSS policy on agent-authored changes. Not covered: security, review internals and resource limits beyond the caps below (see `security-2026-11.md`, `review-verify-land-learn-2026-11.md`, `parallelism-at-scale-2026-11.md`).

Verification labels: **first-hand** (a worker read the primary page or repo), **sceptic** (a second agent re-read it), **single** (one source), **paraphrase** (small-model fetch summary of a primary page), **unverified**.

## Direct answer

1. The field converged on hex's spine: approved plan, machine-checkable "done", author is not reviewer, isolated parallel workspaces, skills as the unit of process. This confirms ADRs 0002, 0004, 0005, 0009, 0011, 0014, 0015, 0016, 0017, 0019, 0020.
2. The field moved enforcement from prose into code, hooks and scripts, and scales ceremony by task profile. Hex does neither. The missing piece is a mechanical check that each gate ran.
3. Claude Code ships most of the orchestration layer: workflows (16 concurrent agents), 20 concurrent subagents, nesting depth 3, worktree isolation, `/goal`, `/code-review`. No hex ADR weighs it. The cap of 8 (ADR 0010) and the hand-run runtime (ADR 0013) lose their premise.
4. Width pays on decomposable work only and costs about linearly. A 2 to 4x request is a quota decision first; bursts hit ramp-limit 429s. No source measures conflict rate against agent count.
5. OSS policy on agent-authored changes hardened in August to October 2026. The finalize resolver needs a per-repo agent-contribution policy.
6. "Never merges" (ADR 0009) is a defensible camp. Spec Kit now has a gated workflow engine with fan-out, so `DESIGN.md:302` is stale. Multi-repo is unsolved elsewhere (ADR 0004 stands). Churn is high: feature-detect native commands.

## Findings

### A. Lifecycle models

**A1. Vendor models agree on six points.** (1) A human-approved plan or spec precedes autonomous work (GitHub, Spec Kit, Kiro, AI-DLC, Google, Anthropic `SPEC.md`, OpenAI Plan mode). (2) "Done" is machine-checkable (OpenAI "done when", Anthropic `/goal` and Stop hook, Spec Kit converge). (3) The author does not grade its own work. (4) Isolated parallel workspaces. (5) Repeated process is codified into skills or AGENTS.md. (6) Bounded autonomy (Google `max_model_calls=20`; Anthropic `--max-turns`, `--max-budget-usd`). First-hand, medium; several via fetch summary.

**A2. They split on six.** (a) Human at merge: Anthropic and hex require one; GitHub and OpenAI allow auto-merge once checks pass. (b) Gate density: AI-DLC approves per stage with profile scaling; Google and OpenAI steer upstream only. (c) Scaffolding: Anthropic removed sprints as models improved (2026-03-24); AWS and Spec Kit keep adding stages. (d) Only GitHub (Observe) and AWS (Operation) extend past merge. (e) Enforcement is model-judged (`/goal` evaluator) or deterministic (Google, OpenAI linters).

**A3. Named models.** AWS AI-DLC 2.11.5 (2026-11-25): 5 phases, 30 stages plus 3 init, 14 agents, 11 profiles (Classic 15 stages, Express 7, Bugfix 6, PoC 5); first-hand, high. GitHub guide (2026-11-06): Plan, Build, Verify, Observe, plan approval the only hard gate; paraphrase. Google (2026-11-18): 7-step durable loop, spec, plan and tests locked by a human, different-family judge, one targeted retry, then a human, automation level-gated; first-hand. OpenAI Codex guide (undated): Prepare context, Plan, Implement, Validate and review, Codify, Automate; no OpenAI lifecycle document dated in the window was found.

**A4. Non-vendor bodies.** Thoughtworks Radar Vol. 35 (2026-11-04): "Risk-tiered human oversight" in Trial; "Human-in-the-loop theater" and "Agent instruction bloat" in Caution; "Unattended overnight agentic builds" in Trial only with sandboxing, up-front specs and feedback sensors. Paraphrase; wording medium. Fowler-site "Tests as data" (2026-11-11): executable tests are the human-AI contract (paraphrase). OWASP Agent Control Standard v0.1.0: 19 lifecycle hooks, deterministic layer first (README only). Agent Skills moved to the Linux Foundation's Agentic AI Foundation 2026-10-22, governance adopted 2026-11-04 (first-hand). NIST and DORA published no phased agent lifecycle in the window; newest DORA item 2025-11-25 (low). ISO/IEC, IEEE: unverified.

**A5. Ceremony is profile-scaled; mandatory discussion gets abandoned.** BMAD 6.11.0 (2026-08-10) cut core skills from 14 to 8; tlc added a lean sibling skill; superpowers v7's question-heavy brainstorm drew issue #2530 (opened 2026-10-16, about 55 comments, open) and reverts to 6.4.2. First-hand, high. Confirms ADRs 0017 and 0020; the `hex-discuss` risk is question cadence in unattended runs.

### B. Native runtime and width

**B1. Claude Code caps (sceptic).** Workflows: 16 concurrent agents by default (fewer on low-CPU hosts; env 1 to 256, v2.1.269+), 1,000 agents per run, 4,096 items per `parallel()` or `pipeline()` call, no mid-run user input. Subagents: 20 concurrent (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`, v2.1.217+; ultracode sessions exempt); at the cap a spawn fails and tells Claude not to retry. Nesting default 3 since v2.1.219. The per-session cap of 200 was removed in v2.1.224. `/batch` runs 5 to 30 worktree subagents. Agent teams: "no hard limit", docs advise 3 to 5. Premise check: sub-agents never get `Workflow` or `ScheduleWakeup`. Pages undated.

**B2. Other vendors publish almost no numeric caps.** Codex `agents.max_concurrent_threads_per_session` defaults unset. Cursor: cloud agents "as many agents as you want", subagents nest one level. Copilot: no concurrency limit documented; 59 minutes applies to Actions-backed sessions only. Gemini subagents cannot nest. First-hand, medium.

**B3. Rate-limit traps (sceptic).** API 429 `ramp_limit_exceeded` follows a sharp usage increase even under ITPM and OTPM limits. A spend cap returns 429 with no retry-after. In `claude -p`, the Agent SDK, background sessions and teammates, an agent at a subscription usage limit fails instead of pausing. `protocol.md` has no stagger or retry-after rule.

**B4. Cost scales about linearly (sceptic).** "Agent teams use approximately 7x more tokens than standard sessions when teammates run in plan mode"; separately, tokens are "roughly proportional to team size". Agent view: ten agents use quota about ten times as fast. Cursor: five subagents about 5x. Workflows above 25 agents or 1.5M projected tokens get an advisory flag. Seat quota sizes are unpublished, so 16 to 32 workers against a 5-hour or weekly window is unknown.

**B5. Width pays on decomposable work only; the serial integrator saturates.** Google study: independent multi-agent systems amplify errors 17.2x, centralized 4.4x, sequential planning degrades 39 to 70%. Cursor (2026-01-14): locks cut 20 agents to the throughput of 2 to 3; a dedicated integrator "created more bottlenecks than it solved". Anthropic C compiler (2026-02-05): 16 agents gave no speedup on one shared bug. Faros (2025-07-23): PR review time +91%. Mostly pre-window vendor self-report. Supports ADR 0002; hex's single integration gate and single review match the measured bottleneck.

**B6. Native features that replace hand-run prose.** `/goal` is a session-scoped prompt-based Stop hook whose evaluator reads only the transcript. `/code-review` has a multi-agent `ultra` level. Workflows are resumable and keep intermediate results out of the lead's context. Codex has subagents, plan mode, goals and review (launch dates unknown). Removed or renamed: Claude Code Ultraplan; "routine" became "cloud scheduled task" (v2.1.332, 2026-11-25); unpaid and Google One Gemini CLI users moved to Antigravity CLI (2026-06-18); Jules winds down 2026-12-31. `/ship` and `/steward` are bundled skills whose no-merge block is not absolute (premise check).

### C. Frameworks, packs, swarms

**C1. Spec Kit 1.4.5 (2026-11-25).** 53 releases since v0.13.0. Workflow engine with gates, loops, per-step `reasoning_effort` and model, and a `fan-out` step whose `max_concurrency` sizes a thread pool (default 1). Core `/speckit.implement` is unchanged: it lets `[P]` tasks "run together" without defining how. Worktree and DAG scheduling stay in community extensions. Issue #1008 was a stale-bot closure, not a rationale. 151,878 stars. First-hand, sceptic partly.

**C2. OpenSpec v2.2.0 (2026-11-24).** 21 releases after v1.6.0. v2.0.0 (2026-11-11) removed all `/opsx:*` commands and installs skills in `.agents/skills/`. Nested specs first-class; unpaired RENAMED refused; verify is still one non-blocking agent step. Stores beta, "no sync". 75,859 stars (61,688 on 2026-07-20). First-hand, high.

**C3. Multi-repo is unsolved elsewhere.** OpenSpec #725 open (last comment 2026-09-08). Spec Kit has a community `multirepo` extension (1 star). GSD has `planning.sub_repos`. No core mechanism in any tool found. Extension claims are the author's text.

**C4. Other frameworks (all first-hand, retrieved 2026-11-27).** GSD: original repo archived, continues as gsd-core v1.23.0 with parallel worktree waves. Spec Kitty: 4.0.0 rc8 (2026-11-09), dependency gating documented. BMAD 6.12.4: story skills deprecated for one `bmad-build` loop; bmad-loop (v0.13.2) is an official module, a deterministic Python orchestrator "no LLM in the control loop", review max 3 rounds. tlc-spec-driven 4.1.0: Python gate scripts, two human approvals. bmad-autonomous-development dormant since 2026-04-19. Self-reported: google/elephant-goldfish-model (23,266 stars; reviewers critique a spec without the conversation); pullboard (850 stars; atomic claims, worktree per agent, verifier pins the exact commit).

**C5. Method packs and marketplaces.** superpowers 327,836 stars (v7.0.2), mostly prose with thin helper scripts. grill-me lives in mattpocock/skills (333,893 stars); its `implement-spec` runs implementers in parallel worktrees. addyosmani/agent-skills 120,682 stars, with hooks and evals. claude-brainstorm (16 stars) is the only pack enforcing a phase by hook. Official marketplace 317 entries, community 2,280. `claude plugin details` prints always-on token cost. "Discussion mode is an unclaimed niche" is obsolete. First-hand, high.

**C6. Prose gates drift; scaled suites carry gates in code.** metaswarm: Plan Review Gate never invoked (#89, 2026-11-08), Override passed open blockers (#68, 2026-11-07), reviewers ran without their rubric (#105, 2026-11-10). opencode-swarm: about 6,379 `.ts` against 1,338 `.md` files, tool-based phase gates. The most frequent complaint class across suites is gates documented but not invoked. First-hand; see corrections.

**C7. Swarm suites.** opencode-swarm is v7.205.11, not "v8"; metaswarm replaced its 3-iteration cap with severity-gated iteration (v0.13.0); am-will/swarms and affaan-m/claude-swarm are silent; vibe-kanban sunset (2026-04-10); Roo Code archived (2026-05-15). "Only metaswarm nests" is obsolete.

### D. IDE modes and cloud agents

**D1. IDE modes (first-hand, pages mostly undated).** Kiro writes requirements.md, design.md, tasks.md; "run all" runs independent tasks in parallel waves. Antigravity added `/plan` (2026-09-22) and `/swarm`. Cascade was removed 2026-09-08; Kilo's Orchestrator is deprecated; Zed has no plan mode. Cursor, Junie, Cline and Copilot write Markdown plans with approval before build.

**D2. Cloud agents.** GitHub Agent Merge (2026-11-17); Copilot review "Adaptive" effort (Lite, Balanced, Max). Cursor Bugbot reviews incrementally by default, autofix max 3 attempts per PR. Devin Review is incremental with a full re-review fallback on large changes; auto-merge since 2026-04-08. Kiro autonomous: "Kiro never merges changes automatically". Amazon Q Developer IDE plugins end 2027-04-30.

### E. OSS policy on agent-authored changes

| Project | Rule | Date | Verification |
|---|---|---|---|
| Kubernetes | no AI co-author or assisted-by trailers; AI-generated commit messages not allowed; disclose in PR | 2025-12-15, tightened 2026-04-01 | sceptic |
| Rust | LLMs may not create PR descriptions or comments; LLM code only as a pre-arranged, disclosed experiment | 2026-08-05 | sceptic |
| Node.js | PRs by automated tooling banned unless approved in advance; no trailer named | 2026-08-12, 2026-08-28 | sceptic |
| Linux | `Assisted-by` removed; "AI agents MUST NOT add Signed-off-by tags" | authored 2026-10-13 | sceptic |
| Zephyr | mandatory `Assisted-by:` trailer; agents must not add Signed-off-by | undated | first-hand |
| Debian | GR option 5 won 281 to 126: neither endorsed nor prohibited | 2026-08-28 | first-hand |
| QEMU, NetBSD, Gentoo | ban or presume tainted | pre-window | first-hand |
| Git | a bugfix's test goes in the same commit | 2026-10-12 | single |

`finalize.md:190-193` signs pre-gate commits with `Signed-off-by`; `hex-finalize/SKILL.md:252-260` preserves `Co-authored-by`. Neither knows a target's ban list. No OSS project was found accepting stacked PRs for agent output (low).

### F. Independent verification

Sashiko (Google, 2026-11-19): patches merged clean needed a 60-day fix 0.9% of the time against 7.6% for patches merged over a critical warning; each reviewer also emits "ruled out" concerns and the lead audits dismissals as well as claims. HydraFusion (GitHub, 2026-09-04) uses a tool-less critic from another model family. Vendor self-report, medium. Supports ADRs 0011 and 0016; hex has no "ruled out" list.

### G. Re-verified hex files

`hex/DESIGN.md:268-350` is partly stale (stars 122k to 151,878; "34 client integrations" to about 41; the round 5 differentiation; the v0.13.0 anchor). `plan-schema-evolution.md`: the dotted sub-row table is superseded by the Pipeline table (`plan.md:154`). `discuss-exec-perf-competitive-products.md`: Amazon Q section obsolete, sandbox claim cited the wrong product, "vendors leave decomposition to humans" false. `discuss-finalize-teams-oss-landscape.md`: history rules valid; Zephyr squash claim unconfirmed.

## Sceptic corrections

- **Linux date.** One worker gave 2026-10-14. The commit patch header reads "Tue, 13 Oct 2026"; committer date unverified, so 2026-10-14 is unconfirmed.
- **metaswarm fixes.** The synthesis said the fixes "moved into JS and Go". The sceptic found them mostly markdown rule and prompt changes plus shell-test guards; one proposal embeds rubrics in agent definitions via a generator with a drift check; a runtime hook was ruled out of scope. Fix PRs not read. "Gates moved into code" holds for opencode-swarm, bmad-loop and tlc, not metaswarm.
- **Google study.** "260 configurations" is arXiv v3 (2026-04-08); v1 and the blog say 180. Factors were read from the blog and abstract, not the paper tables.
- **Spec Kit.** The engine did not arrive in 1.4.5; fan-out defaults to sequential; core implement is not an engine step.
- **Workflow limits.** The 16 default is lower on hosts with fewer CPUs; the override needs v2.1.269+; "research preview" comes from the May digest, not the current page.
- **Usage-limit pause.** Pause covers subscription limits only, not API 429s; an agent still fails if the reset is over 24 hours away or two waits are used.
- **Sub-agent caps.** Ultracode sessions are exempt; the no-retry wording is a paraphrase.
- **Kubernetes and Rust.** Kubernetes bans trailers, large AI-generated PRs and AI commit messages (rule predates the window). Rust's ban covers PR descriptions, issue bodies and comments.
- **Premise check.** Sub-agents lose `Workflow` and `ScheduleWakeup`; documented sub-agent hooks are settings, managed-policy and plugin hooks, not skill-frontmatter hooks; `/ship` and `/steward` can merge in auto mode.
- **Repo claims.** Cursor "batch commit" is unconfirmed by docs; the Copilot 59-minute limit is Actions-backed only.

## Open items

- Re-run discovery with a search budget; every worker used guessed URLs.
- No data on conflict or integration-failure rate against agent count. Fix: a local run at 8, 16 and 32 workers measuring tokens, conflicts and review time.
- Preview status of workflows, agent teams and agent view after week 37 not read; Codex subagent launch date and depth unknown.
- Radar and OWASP wording rests on fetch paraphrases; ISO/IEC, IEEE, AI-DLC per-stage artifacts, Kiro gate semantics and the Kiro July to October changelog unread.
- Whether hex-loop has a budget halt with one retry then a human was not checked.
- metaswarm fix PRs, Spec Kitty 4.0 stable date, GSD move rationale unknown. Star counts are snapshots without trend.

## Sources

Plan ledger: "Evidence ledger, E3a lifecycles and comparable suites", "Premise check" and "Critic pass" in the lead's plan notes (not in the repository). Manifest: `.agents/plans/plan_arcana_overhaul.md`, "Research landing manifest". Repo files: `hex/README.md:48-188`, `hex/DESIGN.md:268-350`, `hex/hex-core/references/finalize.md:190-193`, `hex/hex-finalize/SKILL.md:252-260`, `hex/hex-init/assets/templates/plan.md:154`, and the eleven superseded files in `.agents/research/`.

- Claude Code docs: https://code.claude.com/docs/en/ pages workflows, sub-agents, env-vars, costs, agent-teams, agent-view, goal, best-practices, discover-plugins, changelog
- https://platform.claude.com/docs/en/api/rate-limits ; https://arxiv.org/abs/2512.08296 ; https://research.google/blog/towards-a-science-of-scaling-agent-systems-when-and-why-agent-systems-work/
- https://cursor.com/blog/scaling-agents ; https://www.anthropic.com/engineering/building-c-compiler ; https://www.anthropic.com/engineering/multi-agent-research-system ; https://www.faros.ai/blog/ai-software-engineering
- https://cloud.google.com/blog/products/application-development/lessons-from-building-sashiko-an-agentic-code-review-system ; https://cloud.google.com/blog/topics/developers-practitioners/how-to-build-durable-agentic-systems-with-google-antigravity-from-instructions-to-loops
- https://github.blog/ai-and-ml/github-copilot/beyond-code-generation-a-developers-guide-to-agentic-engineering/ ; https://github.blog/ai-and-ml/github-copilot/project-hydrafusion-frontier-quality-via-multi-model-orchestration/ ; https://github.blog/changelog/2026-11-17-copilot-code-review-adaptive-effort-secret-detection-and-more/
- GitHub repos: awslabs/aidlc-workflows, github/spec-kit, Fission-AI/OpenSpec (issue 725), open-gsd/gsd-core, spec-kitty/spec-kitty, bmad-code-org/BMAD-METHOD and bmad-loop, dsifry/metaswarm (issues 89, 68, 105), ZaxbyHub/opencode-swarm, obra/superpowers (issue 2530), mattpocock/skills, addyosmani/agent-skills, google/elephant-goldfish-model, pullboard-dev/pullboard
- Product docs: kiro.dev/docs/specs and /autonomous-agent; docs.devin.ai Devin Review; cursor.com/docs/bugbot; docs.github.com Copilot coding agent; antigravity.google/docs/changelog
- https://www.thoughtworks.com/radar/techniques/risk-tiered-human-oversight ; https://martinfowler.com/articles/tests-as-data.html ; https://genai.owasp.org/resource/securing-agentic-applications-v2/ ; https://www.linuxfoundation.org/press/agentic-ai-foundation-announces-four-new-projects-agent-skills-open-responses-openenv-and-opensandbox
- Policy: https://github.com/kubernetes/community/blob/master/contributors/guide/pull-requests.md ; https://github.com/rust-lang/rust-forge/blob/master/src/policies/llm-usage.md ; https://github.com/nodejs/node/blob/main/doc/contributing/ai-guidelines.md ; https://github.com/torvalds/linux/commit/1e035297ffdadf2184c3c773b8c098e372324aaf ; https://lwn.net/Articles/1099594/ ; https://www.debian.org/vote/2026/vote_002
