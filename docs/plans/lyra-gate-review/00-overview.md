# OMP review gate — typed Lyra gate + in-session ask card

**Status:** SHIPPED in 0.7.3 (2026-11-29). Evidence: `docs/evidence/omp-review-2026-11-29.md`.
This plan supersedes nothing; it extends `docs/plans/agent-native-lyra/` after the 0.7 process-runner refactor removed `packages/omp`.

This is the index. Each phase has its own doc; do them **in order** (dependencies below).

---

## 1. The vision

When a Lyra run reaches `awaiting_plan`, `awaiting_review`, or `needs_input`, the lead OMP agent should surface a structured choice to the user **in the active conversation** — not send them to a separate board or CLI first.

The user picks approve / approve-without-merge / reject (or answers the exact input question). Lyra remains the source of truth; the OMP form is only a view. If the user is away or the session dies, the board still holds the gate; no decision is lost or duplicated.

The first version is deliberately **in-session only**. Out-of-band notifications and a cross-session inbox are a separate follow-up.

## 2. Current-state reality (evidence-based)

- Lyra already has gate states and actions:
  - `RunTicketStatus::AwaitingPlan` / `AwaitingReview`; `approve_ticket` maps plan approval to build, review approval to merge or no-merge. `rust/src/conductor.rs:1466-1489`.
  - `reject_ticket` re-runs plan or build with feedback. `rust/src/conductor.rs:1492-1508`.
  - CLI commands `lyra approve` / `lyra reject` exist. `rust/src/cli.rs:140-164,808-829`.
  - Board API exposes `/api/approve` / `/api/reject`, but only for the latest run and without a gate identity/stale check. `rust/src/server.rs:323-349`.
- The graph/agent layer already reports attention states:
  - `RunSummary::needs_input`, `has_gate`, and `next_action -> "review"`. `rust/src/agent.rs:232-250`.
- The OMP adapter that used to expose typed Lyra tools was removed by `bbafc39` (`packages/omp` no longer exists). An installed symlink still points at the missing directory:
  `~/.omp/plugins/node_modules/@atom2ueki/lyra-omp -> lyra/packages/omp`.
- The old adapter had six typed tools, no gate tools, and used the removed `lyra conduct` command shape. Recoverable from `git show bbafc39^:packages/omp/...`.
- OMP custom tools expose typed `execute` with `signal`, `onUpdate`, `details`, and per-tool `approval`; they do **not** provide a way for a tool to open a form. The built-in `ask` tool is the interactive form surface. `omp://custom-tools.md`, `omp://tools/ask.md`.
- Therefore the integration must be: **typed gate tool returns data → skill tells the agent to call `ask` → agent calls gate resolve tool**. A custom tool cannot pop the selection itself.
- No out-of-band notification/inbox exists. `docs/lyra-0.7-simplification.html:322` records notifications as deferred.
- OMP `ask` forms support hidden inputs, radio groups, textareas, and option notes; a hidden gate id can be carried through the answer. `omp://tools/ask.md`.

## 3. Target pattern

```text
lyra_wait (existing tool)
  -> gate status
       -> lyra_gate (typed read: gate id, summary, diff stat, artifacts, actions)
       -> skill calls OMP ask with a form
       -> user selects
       -> lyra_gate_resolve (typed write: gateId + action + note)
            -> lyra gate resolve (CLI, source of truth)
                 -> approve / reject / merge
```

Boundaries:

- **Lyra CLI owns** gate truth, claim/attempt identity, merge, and reject/rebuild.
- **OMP adapter** owns argument construction, concise projections, cancellation, and error mapping.
- **OMP `ask`** owns presentation only.
- **Skill** owns the workflow policy: never auto-answer, do not resolve without a form answer, re-fetch on stale.

## 4. Sequence (do in order — each links to its own doc)

| Phase | Doc | Gist | Depends on |
|---|---|---|---|
| **1** | `01-gate-contract.md` | Add `lyra gate show/resolve` JSON with gate identity and stale rejection | — |
| **2** | `02-omp-adapter.md` | Restore `packages/omp`; typed gate tools + skill/ask workflow + tests | 1 |
| **3** | `03-dogfood-release.md` | Dogfood a real plan/review gate, fix friction, release 0.7.3 | 1, 2 |

The CLI contract ships first because it owns truth. The adapter and skill consume it. Dogfood is last so it tests the real surface.

## 5. Decisions (CONFIRMED by user 2026-11-29)

1. **Scope is in-session only.** ✅ No out-of-band inbox or notification in this plan; the board remains the fallback when the session is gone. See phase 2.
2. **Transport is a new CLI contract.** ✅ `lyra gate show/resolve --json`; OMP does not call the board HTTP API. See phase 1.
3. **The OMP adapter returns to the Lyra repo.** ✅ Restore `packages/omp` and version it with the CLI; do not create a separate plugin repo. See phase 2.
4. **Review actions.** ✅ Plan gate: approve/reject. Review gate: approve-merge / approve-no-merge / reject. See phase 1 §1.3.
5. **A custom tool does not open the form.** ✅ The agent calls native `ask`; the skill carries the exact form policy. See phase 2 §2.2.

## 6. Non-goals / guardrails

- No out-of-band notifications, webhooks, mobile, or cross-session inbox.
- No board API changes; the board remains a separate fallback.
- No new scheduler, no worker access to gate resolution, no direct `.lyra` file edits.
- No auto-answer of `needs_input`; no gate resolution without an explicit user answer.
- No duplicate gate state in OMP; Lyra's gate id is the only identity.
- No merge without an explicit review action; stale gate ids are rejected.
- Each phase leaves `cargo test` and plugin tests green.
