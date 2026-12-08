# Research: Vendor and relay products for supervising coding agents (async decisions, plan progress, inline review, fleet communication)

## Metadata

- Date: 2026-12-05
- Domain: web / observability
- Triggered by: `hex-web-console` design discussion, vendor lane; decides what a locally served, harness-agnostic companion console should build, differ on, or leave to existing products
- Expires: 2027-06-05 (this field moves monthly; Claude Code agent view, agent teams, cross-session messaging and Antigravity Inbox are research-preview or changing weekly)
- Sources: see Sources section. Method: web search plus page fetches on 2026-12-05. Vendor documentation pages are primary; search-engine summaries, vendor blogs, competitor comparison pages and forum posts are marked (secondary) or (marketing). No recommendation is made. Complements `discuss-hex-web-console-priorart.md` (open-source hook dashboards, Plannotator, UI formats), which is not repeated here.

## Research: vendor and relay products for agent supervision

### Direct answer

Evidence only, no pick.

1. Async decisions: every first-party surface has a "needs you" state, but only Claude Code agent view documents what unanswered means (the process stays alive; a reply that cannot be delivered is saved for the next prompt; some dialogs expire after 5 min by default). Jules and Antigravity run on a timer or policy (Jules auto-approves a plan on a timer if the user leaves; Antigravity has Always Proceed / Request Review / Agent Decides). No product found presents a recommended default alongside the question as a first-class field; Claude Code offers a "suggested reply" for free-form questions only.
2. Plan progress: the shipped views are task lists with three states (Claude Code agent teams: pending, in progress, completed, plus dependency-blocked) and milestone-grouped features (Factory Missions). Claude Code row summaries show a `done/total` count. No product found draws a DAG of the plan with agent/tool activity attached to nodes; Amp's Thread Map graphs thread relationships, not plan nodes.
3. Inline review: line-anchored comments on diffs are universal (Claude Code desktop, Codex app, Conductor, Copilot PR review); selected-text comments on plan documents exist in Antigravity ("inline text feedback") and Plannotator but the return path is under-documented. Returned as a batch message or next turn; resolution tracking is documented only for GitHub PR threads (human-resolved).
4. Fleet communication: two camps. Hosted relay with outbound-only local client (Claude Code Remote Control: TLS to Anthropic, transcript stored server-side; Omnara; Happy with client-side E2E encryption). Local-only: cross-session messaging on one machine uses a per-session Unix socket and never touches Anthropic servers; VibeTunnel serves a local web dashboard and defers remote access to Tailscale/tunnels.
5. Guard against self-approval is documented in two places: Claude Code (a message from another session "can't approve anything"; auto-mode classifier treats relayed approval claims as untrusted) and GitHub (a Copilot PR approval "won't count"; workflow runs on Copilot pushes need a human click).

### Trends (trending / established / emerging / declining)

- Trending: multi-session dashboards from the harness vendors themselves (Claude Code agent view, research preview 2026-05-11 per release table v2.1.139; GitHub Agents tab 2026-01-26; Cursor agents window; Warp Oz management panel; Codex app threads).
- Established: line-anchored diff comments returned as a chat message or PR comment; plan-then-approve gates (Devin, Jules, Factory, Antigravity, Claude plan mode); outbound-only local daemon + hosted relay for mobile access.
- Emerging: cross-session messaging with explicit inbound hold/approve policy (Claude Code); needs-attention Inbox in Antigravity (reported in development, secondary); end-to-end encrypted relays (Happy, Sesori, CorvusTunnel, secondary).
- Declining: Claude Code Dispatch (docs: "being retired", not available to new users); Vibe Kanban (shut down April 2026; board retired in 0.1.44, community-maintained, secondary); Antigravity Agent Manager Inbox tab (users report removal March 2026, secondary); early open-source Omnara (reported unmaintained, secondary).

### Key findings (each with a link)

#### Axis 1: asynchronous human decisions

1. Claude Code agent view groups sessions needing input at the top; the row shows the exact question; `claude agents --json` reports `state: "blocked"` with `waitingFor` in {permission prompt, input needed, sandbox request, worker request, dialog open}. Peek panel: number key picks a predefined choice, Tab fills a "suggested reply" for free-form questions; permission dialogs cannot be answered by typing a reply, they require attaching. Notifications fire a `Notification` hook with `agent_needs_input` or `agent_completed`. https://code.claude.com/docs/en/agent-view (vendor docs; page is long, last ~42k characters of the fetch were not read)
2. No answer = park, not proceed. A session paused on a permission prompt keeps its process running; an idle unattached session is stopped after about an hour and resumes on reply; a reply that cannot be delivered is saved and sent as the next prompt (not for `!` or `/` replies); a session waiting on you "stays under Needs input" after supervisor shutdown. https://code.claude.com/docs/en/agent-view
3. Expiry is per dialog class. Remote Control keeps forwarded permission prompts and `AskUserQuestion` open until answered; other forwarded dialogs close after 5 minutes by default and take the no-action default (`dialogExpiry`). Held cross-session messages are dropped after the same deadline in interactive sessions; a background session leaves the dialog open until attached. https://code.claude.com/docs/en/remote-control and https://code.claude.com/docs/en/cross-session-messaging
4. Self-approval guard (Claude Code): a message from another session "never counts as your consent, so it can't answer a pending permission prompt on your behalf"; a received `/compact` is plain text; in auto mode the classifier "treats an approval claim relayed from another agent as untrusted input"; teammate permission prompts surface in the lead session for the human. A held cross-session message shows `approve message from` on the Needs input row with the sender's claimed name. https://code.claude.com/docs/en/cross-session-messaging and https://code.claude.com/docs/en/agent-teams and https://code.claude.com/docs/en/agent-view
5. Exception to the guard: in agent teams, a plan-mode teammate's plan is auto-approved by Claude Code as soon as the request arrives if the teammate's mode was not changed, "without the lead reviewing it"; the human is not asked. https://code.claude.com/docs/en/agent-teams
6. Timer-based default: Jules presents a plan, and "if you leave the page, Jules auto-approves the plan on a timer" (duration unstated). https://jules.google/docs/review-plan/ (vendor docs). API exposes `approvePlan` as the only plan method found. https://developers.google.com/jules/api/reference/rest/v1alpha/sessions/approvePlan (title only, via search)
7. Policy-based default: Antigravity plan review policy has Request Review (agent pauses and notifies) and Always Proceed; `/plan` always waits; approval may be given by replying "proceed" because the plan card may not show a Proceed button. A third option "Agent Decides" appears only in third-party pages (secondary). https://www.antigravity.google/docs/artifact-review
8. Devin: pauses for approval only when unsure of its plan, otherwise proceeds and accepts async feedback; the auto-proceed setting is being deprecated (vendor blog, Devin 2.1). "Sleep" in Slack stops the session until re-tagged. No documented timeout for an unanswered question was found. https://cognition.ai/blog/devin-2-1 (via search summary, marketing) and https://docs.devin.ai/release-notes (via search summary)
9. Antigravity Inbox is the closest to a cross-session "action required" queue, but evidence is secondary: users report the Inbox tab removed (March 2026), a redesigned Inbox with Inbox/Resolved sections and 7-day auto-resolve is reported unreleased, and users request a distinct sound for authorization prompts. https://discuss.ai.google.dev/t/feature-request-restore-the-inbox-tab-add-markdown-preview-in-agent-manager/128740 and https://www.testingcatalog.com/google-prepares-new-inbox-mode-for-antigravity-sidebar/ (forum and news, secondary)
10. Codex: approval policy decides when it stops and asks; community posts request a "Waiting for approval" state, mobile push and an in-app badge, which implies none is documented. A changelog entry (via search) says automatic approval reviews reject approvals invalidated by new user instructions. https://developers.openai.com/codex/agent-approvals-security.md and https://community.openai.com/t/codex-approval-requests-should-trigger-mobile-push-notifications/1381134 (forum, secondary)
11. GitHub: a person must click "Approve and run workflows" for Copilot pushes by default; "your approval of a Copilot pull request won't count" when approvals are required; only users with write access get a response to `@copilot`. https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/review-copilot-prs and https://docs.github.com/en/copilot/concepts/agents/coding-agent/about-coding-agent
12. Warp: notification mailbox (bell icon) collects agent alerts, in-app and desktop; works out of the box for Oz, needs setup for Claude Code and OpenCode (via search summary; the dedicated notifications page returned 404 on fetch). https://docs.warp.dev/agent-platform/capabilities/agent-notifications.md (secondary summary)
13. No product found documents a "recommended default" field on a decision, or a batched decision queue with per-item deadlines. Only partial analogues: Claude Code suggested reply (free-form only); GitHub "batch your review comments" (review, not decisions).

#### Axis 2: plan or task-graph progress

1. Claude Code agent teams: shared task list, three states (pending, in progress, completed), tasks "can depend on other tasks" and show blocked; self-claim uses file locking; stored at `~/.claude/tasks/{team-name}/` and persists after the session; known limitation "task status can lag" (teammates fail to mark complete). One team per session. https://code.claude.com/docs/en/agent-teams
2. Hook events `TaskCreated`, `TaskCompleted`, `TeammateIdle` can veto with exit code 2; this ties task nodes to harness events (also in priorart finding 4, not repeated). https://code.claude.com/docs/en/agent-teams
3. Agent view row summaries: one-line report, and since v2.1.161 a `done/total` count for parallel work items (v2.1.205 notes rows show the session's own report instead of a `done/total` count; the two entries conflict on current behavior). Subagents and teammates do not appear as rows. Agent view is described as a session manager, not an orchestrator (secondary reviewers). https://code.claude.com/docs/en/agent-view and https://rits.shanghai.nyu.edu/ai/anthropic-ships-agent-view-a-multi-session-dashboard-for-claude-code/ (secondary)
4. Claude desktop app: session details panel with Changes, running tasks, context cards; Background tasks pane lists subagents, shell commands and dynamic workflows; no DAG described. https://code.claude.com/docs/en/desktop (only first ~100k of 276k characters read)
5. Factory Missions: structured plan with features grouped into milestones ("a meaningful checkpoint"); plan approved before work; "Mission Control" orchestration view to "monitor progress, see which features are being worked on, and intervene"; docs say "Missions are not fire-and-forget"; layout not described in text. https://docs.factory.com/missions/overview
6. Antigravity: plan, then task list, with each step reviewable under the review-driven policy (third-party; official artifact docs list implementation plans, diffs, diagrams, recordings but do not describe task-list progress). https://www.antigravity.google/docs/artifacts and the search summary at https://codelabs.developers.google.com/getting-started-google-antigravity (secondary)
7. Amp Thread Map: a visual map of related threads, CLI only at the time of the article; graph is of threads, not plan nodes. https://tessl.io/blog/amp-launches-thread-map-to-help-navigate-ai-coding-agent-work/ (secondary, date not verified)
8. GitHub: session log shows progress and reasoning in real time; no plan view described. https://docs.github.com/en/copilot/concepts/agents/coding-agent/agent-management
9. Warp: Agent Management Panel and Oz Runs page show active, blocked, failed, finished runs for local and cloud agents. https://docs.warp.dev/agents/using-agents/managing-agents (via search summary, secondary)
10. claude-flow (now Ruflo): queen/worker hierarchy, consensus algorithms, SQLite shared memory; no dashboard or DAG confirmed (README and marketing). https://github.com/ruvnet/ruflo (secondary)

#### Axis 3: inline document review

1. Claude Code desktop: hover a diff line and click "+", Enter to add, Cmd/Ctrl+Enter submits all comments at once; Claude then makes changes shown as a new diff. No resolution state described. https://code.claude.com/docs/en/desktop
2. Codex app: "+" on a diff line, comments tied to lines; after finishing, the user sends a chat message such as "Address the inline comments and keep the scope minimal"; no resolution tracking documented ("Mark as viewed" is for PR files). https://learn.chatgpt.com/docs/code-review?surface=app (redirect target of developers.openai.com/codex/app/review)
3. GitHub PR: `@copilot` mention required; replies without a mention are visible to people but not to Copilot; batching review comments is recommended; Copilot's review comments are resolved by humans like any thread; auto-resolve by the agent unconfirmed. https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/review-copilot-prs (via search summary of that page and neighbors)
4. Antigravity: "inline text feedback" on implementation plans before files change; "Request review" pauses and notifies; comment mechanics (text selection vs region), return path and resolution not documented on the fetched pages. https://www.antigravity.google/docs/artifact-review and https://www.antigravity.google/docs/artifacts
5. Jules: no inline plan commenting; the plan is revised through the chat box ("ask Jules to revise a step"); direct plan editing not described. https://jules.google/docs/review-plan/
6. Conductor: per-workspace reviewable diff, comments sent back to the agent (from the Conductor-vs-Superset comparison page, vendor-authored). https://www.conductor.build/compare/superset (via search summary; marketing)
7. Devin: interactive planning page fetched at the tutorial index returned no content on plan commenting; not established. https://docs.devin.ai/work-with-devin/interactive-planning
8. Vibe Kanban line comments and AgentsRoom diff review exist per comparison pages, from competitors (marketing); Vibe Kanban status in Trends. https://agentsroom.dev/alternatives/vibe-kanban
9. Across products the unit of review is a diff line or a PR thread; documents (plan, spec) are reviewed by chat reply except Antigravity and Plannotator (priorart).

#### Axis 4: fleet communication architecture

1. Claude Code Remote Control: local session makes outbound HTTPS only, no inbound ports; registers with the Anthropic API and polls; server routes messages over a streaming connection; multiple short-lived credentials scoped per purpose; per-device enrolled credentials, trusted-devices list revocable; transcript including tool activity is stored on Anthropic servers; unavailable under Zero Data Retention or HIPAA configuration; no end-to-end encryption is claimed (TLS only); server mode runs up to 32 concurrent sessions by default (`--capacity`). https://code.claude.com/docs/en/remote-control
2. Claude Code local fleet: a supervisor daemon hosts background sessions (`~/.claude/daemon/roster.json`, `~/.claude/jobs/<id>/state.json`; docs advise `claude agents --json` over parsing files); sessions survive sleep, stop on shutdown. https://code.claude.com/docs/en/agent-view
3. Claude Code cross-session messaging: same machine uses a per-session Unix socket (named pipe on native Windows), "never through Anthropic servers", restricted to the OS user, exported to hooks as `CLAUDE_CODE_MESSAGING_SOCKET` with `CLAUDE_CODE_MESSAGING_TOKEN`; other machines and cloud go through Anthropic servers over the Remote Control connection; plain text only, about 1M character cap, loop throttles, inbound policy `accept|hold|refuse`. Hooks and scripts can post into a session through the socket. https://code.claude.com/docs/en/cross-session-messaging
4. Cross-session visibility cost: containers and host, and WSL 2 and native Windows, cannot reach each other; while Remote Control is connected, `/list-agents` withholds working directories and unattributable names. https://code.claude.com/docs/en/cross-session-messaging
5. Agent teams use file mailboxes: `~/.claude/teams/{team}/inboxes/{agent}.json`, validated on read; a team is session-scoped. https://code.claude.com/docs/en/agent-teams
6. Happy (MIT, about 25k stars per page): mobile app (iOS, Android, web), CLI wrapping Claude Code and Codex, relay server `happy-server` "for encrypted sync", push worker on Cloudflare. Encryption doc: client-side NaCl secretbox (legacy) or AES-256-GCM with per-session data key; server stores session messages, machine metadata, daemon state, artifacts as opaque bytes but sees IDs, tags, versions, timestamps; third-party tokens are encrypted at rest with a server-side key (not E2E). Pairing and key distribution not described on the fetched pages. https://github.com/slopus/happy and https://github.com/slopus/happy/blob/main/docs/encryption.md
7. VibeTunnel (MIT, 4.7k stars): local Node server and web UI on localhost:4020, sessions started with `vt` and mirrored to a browser dashboard, recorded as asciinema; auth modes include system accounts, Ed25519 SSH keys, no auth, and a localhost bypass labeled dev-only; no vendor relay, remote access via Tailscale, ngrok, Cloudflare, others (transport-level encryption only). https://github.com/amantus-ai/vibetunnel
8. Omnara: headless daemon on user machine or VM, outbound connections only, state synced across CLI, web and mobile, approvals pushed to phone; E2E status contested: 2025 launch said not yet available, a competitor says session content including code and diffs goes to its backend unencrypted (marketing). Early open-source version reported unmaintained. https://docs.omnara.com/how-it-works and https://brianlovin.com/hn/46991591 (launch post, over 18 months old at time of any re-verification) and https://pushary.com/vs/omnara (competitor, marketing)
9. Warp Oz: single pane for cloud agents running Claude Code, Codex and Warp Agent; sessions hand off local to remote and back; self-hosting in Kubernetes; what crosses the network not specified. https://warp.dev/blog/multi-harness-cloud-agent-orchestration (vendor blog)
10. GitHub: sessions are hosted by GitHub; Agents tab per repository lists all repo sessions; steering input mid-session costs one premium request per message (AI credits). https://docs.github.com/en/copilot/concepts/agents/coding-agent/agent-management
11. Cursor: cloud agents reachable from any browser or as PWA at cursor.com/agents; forum staff reply says web/mobile supports only Agent mode, possibly outdated given later "Build in Cloud" plan handoff. https://docs.cursor.com/get-started/web-and-mobile-agent and https://forum.cursor.com/t/ask-plan-mode-on-mobile/147797 (forum, secondary; older than 18 months for the 2025-06 launch material)
12. Generic E2E relay pattern from small projects: both sides connect outbound to a relay that forwards ciphertext (CorvusTunnel crypto_box; bridge with X25519 and XChaCha20-Poly1305). Author argues TLS terminates at the relay so it is insufficient. https://dev.to/agahhne/i-built-a-remote-control-for-ai-coding-agents-heres-the-engineering-behind-corvustunnel-3e1l (single-author blog, secondary)

#### Axis 5: gaps and already-covered ground

Gaps (absence in the documentation read; absence of a page is not proof of absence of a feature):

- Decision records with a recommended default, a deadline and a timeout action as structured fields: not found in any product. Existing timeouts are either per-product constants (5 min `dialogExpiry`, Jules timer, 12 h notify subscription, 7-day Antigravity auto-resolve reported) or none.
- Decision batching across sessions with provenance: Claude Code groups by state, not by decision type; held cross-session messages are one-at-a-time dialogs.
- Plan DAG with agent and tool activity attached to nodes: not found; closest is Claude Code's task list (3 states, dependencies) and Factory's milestones.
- Selected-text comments on plan or spec documents with a tracked resolution state and a documented return path: Antigravity partially (mechanics undocumented), Plannotator (priorart); GitHub resolution applies to PR threads only.
- Harness-neutral fleet view: Warp Oz and GitHub Agent HQ mix harnesses but inside their own cloud or platform; Claude Code agent view lists only Claude Code sessions; Happy wraps Claude Code and Codex. No local-first, multi-harness, vendor-neutral view found in vendor material.
- An audit trail of who approved what for async decisions: Warp lists audit logs for cloud agents (marketing); not found for local sessions.

Already done by the vendors (rebuilding would duplicate documented behavior):

- Per-session needs-input state, notification and reply for Claude Code, including scripting through `claude agents --json` and hooks (`agent_needs_input`).
- Line-anchored diff comments with batch submit (Claude Code desktop, Codex app).
- Mobile and browser access to a local Claude Code session through Remote Control, with revocable devices.
- Same-machine session-to-session messaging with policy (`crossSessionInbound`).
- Worktree isolation and cleanup for parallel sessions (Claude Code, Codex, Conductor).
- Per-product self-approval guards, as in finding 1.4 and 1.11.

#### What each tool deliberately does differently

- Claude Code: process-level supervisor plus local files and sockets as the interface; state exposed via `--json` and hooks; relay only for cross-device. Treats cross-session messages as untrusted by default. Agent view "manages sessions but does not coordinate them" (secondary).
- Codex app: threads with worktrees and automations; review is diff-centric and returns as a chat message; approvals governed by sandbox policy.
- Devin: pause only when unsure; async feedback by default; Slack as the main surface.
- Antigravity: artifacts (plans, task lists, recordings) are the review object, not the transcript; review policy is a setting.
- Jules: plan approval gate with timer, feedback via chat; sessions are cloud VMs.
- Cursor: cloud agents with browser and PWA surfaces; agents window locally.
- GitHub Copilot: the PR is the review object; identity and permissions ride on GitHub (write access, ruleset, required approvals).
- Factory: milestone-structured missions with an orchestrator and validation phases.
- Amp: thread-centric (threads shared and mapped).
- Warp: terminal host plus a cloud orchestration platform across harnesses, with notification mailbox.
- Conductor: Mac-only, per-workspace worktrees and diff review; Cloud product exists (marketing).
- Happy, Omnara: a mobile front end for local agent sessions; Happy is E2E-encrypted client-side, Omnara has a hosted daemon service.
- VibeTunnel: terminal mirroring to a browser rather than agent-aware events.

### Sources (URL: what it covers)

- https://code.claude.com/docs/en/agent-view : needs-input, peek and reply, supervisor, version table (vendor docs)
- https://code.claude.com/docs/en/remote-control : relay, credentials, forwarded dialog expiry (vendor docs)
- https://code.claude.com/docs/en/cross-session-messaging : sockets, inbound controls, self-approval rule (vendor docs)
- https://code.claude.com/docs/en/agent-teams : task list, mailboxes, plan approval (vendor docs)
- https://code.claude.com/docs/en/desktop : sessions, inline diff comments, background tasks (vendor docs, partially read)
- https://rits.shanghai.nyu.edu/ai/anthropic-ships-agent-view-a-multi-session-dashboard-for-claude-code/ : agent view characterization (secondary)
- https://learn.chatgpt.com/docs/code-review?surface=app : Codex review pane (vendor docs)
- https://developers.openai.com/codex/agent-approvals-security.md : Codex approvals (vendor docs, via search)
- https://community.openai.com/t/codex-approval-requests-should-trigger-mobile-push-notifications/1381134 : approval-state feature request (forum)
- https://jules.google/docs/review-plan/ and https://developers.google.com/jules/api/reference/rest/v1alpha/sessions/approvePlan : Jules plan approval (vendor docs; API page via search title)
- https://www.antigravity.google/docs/artifact-review and https://www.antigravity.google/docs/artifacts : Antigravity review policy and artifacts (vendor docs)
- https://discuss.ai.google.dev/t/feature-request-restore-the-inbox-tab-add-markdown-preview-in-agent-manager/128740 and https://www.testingcatalog.com/google-prepares-new-inbox-mode-for-antigravity-sidebar/ : Antigravity Inbox status (forum, news; secondary)
- https://codelabs.developers.google.com/getting-started-google-antigravity : Antigravity walkthrough (via search summary)
- https://docs.github.com/en/copilot/concepts/agents/coding-agent/about-coding-agent, https://docs.github.com/en/copilot/concepts/agents/coding-agent/agent-management, https://docs.github.com/en/copilot/how-tos/use-copilot-agents/coding-agent/review-copilot-prs : Copilot sessions, steering, PR review (vendor docs)
- https://docs.factory.com/missions/overview : Factory Missions (vendor docs)
- https://cognition.ai/blog/devin-2-1 , https://docs.devin.ai/release-notes , https://docs.devin.ai/work-with-devin/interactive-planning : Devin planning and approval (vendor blog and docs, via search summaries; the interactive-planning fetch yielded only an index)
- https://docs.cursor.com/get-started/web-and-mobile-agent and https://forum.cursor.com/t/ask-plan-mode-on-mobile/147797 : Cursor web and mobile (docs; forum)
- https://docs.warp.dev/agent-platform/capabilities/agent-notifications.md , https://docs.warp.dev/agents/using-agents/managing-agents , https://warp.dev/blog/multi-harness-cloud-agent-orchestration : Warp (docs via search; notifications page 404 on fetch; vendor blog)
- https://tessl.io/blog/amp-launches-thread-map-to-help-navigate-ai-coding-agent-work/ : Amp Thread Map (secondary)
- https://www.conductor.build/compare/superset : Conductor review (vendor comparison, marketing)
- https://agentsroom.dev/alternatives/vibe-kanban , https://vibekanban.com/blog/shutdown : Vibe Kanban status (competitor page; shutdown post listed in search, not fetched)
- https://github.com/slopus/happy and https://github.com/slopus/happy/blob/main/docs/encryption.md : Happy (repo docs)
- https://github.com/amantus-ai/vibetunnel : VibeTunnel (repo README)
- https://docs.omnara.com/how-it-works , https://brianlovin.com/hn/46991591 , https://pushary.com/vs/omnara : Omnara (docs title via search; launch post; competitor marketing)
- https://dev.to/agahhne/i-built-a-remote-control-for-ai-coding-agents-heres-the-engineering-behind-corvustunnel-3e1l : E2E relay pattern (single-author blog)
- https://github.com/ruvnet/ruflo : claude-flow / Ruflo (README, marketing)

negative:
- obra/superpowers was not researched (a search covered only claude-flow); no evidence on its plan-execution or review surface.
- Devin plan-review mechanics (can a user comment on or edit the plan) were not established; the one fetch returned an index page. No Devin timeout for an unanswered question was found.
- Antigravity: no official doc found for comment mechanics, return path, resolution, task-list display or Inbox; the Inbox state rests on forum posts and news (secondary).
- Codex cloud: no official doc found describing a waiting-for-approval state or mobile approval; community requests imply it is absent or undocumented.
- Cursor: approval flow on mobile not found; the Plan-mode-on-mobile claim may be outdated.
- Happy: pairing, key exchange and phone-side approval flow were not documented on fetched pages; Omnara E2E status contradicts between sources.
- Warp notifications doc page returned 404; Warp claims rest on search summaries and one vendor blog.
- Agent view doc had an unread tail (~42k characters), desktop doc ~176k unread; conflicting `done/total` statements across version rows (v2.1.161 vs v2.1.205).
- No product evidence found for a recommended-default field or a deadline-with-action field on decisions.
- Several sources are older than ~18 months and need re-verification before use: Cursor web and mobile launch (2025-06), Devin 2024 release notes, Jules InfoQ 2024, Omnara launch thread (2025-08 borderline).
- The task named Metadata fields (Status, Supersedes, Feeds, Method) do not exist in the sibling priorart file; this file copies the sibling's actual field set (Date, Domain, Triggered by, Expires, Sources) and folds Method into Sources.

leads:
- Claude Code `claude agents --json`, `Notification` hook types (`agent_needs_input`, `agent_completed`) and the per-session inbox socket: define what a harness-agnostic console can read and post without any relay; read the unread tail of the agent-view doc.
- Antigravity artifact comment mechanics and the Agent Manager docs: the only vendor with plan-document comments; official page for text selection and return path is missing from this scan.
- Happy `docs/CONTRIBUTING.md` and happy.engineering: pairing and key exchange, to compare with Remote Control's credential model.
- Security model of cross-session messaging and `dialogExpiry` semantics: input to what counts as a valid approval and what an unanswered decision does.
- GitHub Agent HQ and mission control announcement pages: whether third-party agents share one session or decision surface (only titles read here).
- Factory Missions "Planning & Validation" page and Mission Control screenshots: the nearest shipped plan-progress view.
- obra/superpowers and Conductor docs: how skill-bundle orchestrators surface plan state and review without a separate UI.
- Codex `learn.chatgpt.com` changelog entries on approval reviews: undocumented approval-state behavior.
