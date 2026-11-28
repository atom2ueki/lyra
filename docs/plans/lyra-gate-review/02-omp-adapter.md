# Phase 2 — OMP adapter + review skill (ui)

**Goal:** A lead OMP session can read a Lyra gate, show a native `ask` selection, and resolve it through typed tools; the skill encodes the review policy and never auto-answers.
**Depends on:** 1.
**Ships behind:** new plugin tools/skill; existing human `/lyra` escape hatch remains.

## Background (verified)

- `packages/omp` was removed by `bbafc39`; the installed symlink `~/.omp/plugins/node_modules/@atom2ueki/lyra-omp` points at the missing directory. The old typed tools are recoverable from `git show bbafc39^:packages/omp/...`, but they call the removed `lyra conduct` commands.
- OMP custom tools get `execute(toolCallId, params, onUpdate, ctx, signal)`, `details`, `approval`, and cancellation; they cannot open a form. `omp://custom-tools.md`.
- OMP `ask` is the interactive form surface: one HTML `<form>`, hidden inputs, radio groups, textarea, and option notes. `omp://tools/ask.md`.
- `lyra_wait` and `lyra_status` are the existing attention inputs; `agent.rs` already computes `review` for gate states. `rust/src/agent.rs:232-250`.
- The skill must be the policy layer: on `awaiting_plan` / `awaiting_review`, call `lyra_gate`, then `ask`; on `needs_input`, ask the exact question; never call raw `lyra approve/reject`.

## Tasks

### 2.1 — Restore and modernize `packages/omp`

- [x] Recreate `packages/omp` from `bbafc39^` (`package.json`, `extension/lyra.mjs`, `lib/lyra-cli.mjs`, `lib/lyra-tools.mjs`, `skills/lyra/`), then update the CLI calls to current commands (`start`, `wait`, `stop`, `close`; no `conduct`).
- [x] Keep the package `private: true`; version it with Lyra; package manifest exposes the extension.
- [x] Fix the installed symlink/README so `omp plugin` can load the package from the repo; do not vendor a second copy.
- [x] Register read tools with `approval: "read"` and write tools with `"write"`; no tool accepts an arbitrary `args: string[]`.
- [x] Keep `/lyra` as a human/debug command; agents use typed tools.

### 2.2 — Gate tools

- [x] `lyra_gate` (read):
  - input: `ticketId`, optional `runId`, `cwd`
  - calls: `lyra gate show <ticket> --json [--run]`
  - returns a concise Markdown summary + deterministic `details` from `GateView`
  - no artifact contents; paths and `diffStat` only
- [x] `lyra_gate_resolve` (write):
  - input: `ticketId`, `action` enum (`approve`, `approve-merge`, `approve-no-merge`, `reject`), `gateId`, optional `note`, optional `runId`, `cwd`
  - calls: `lyra gate resolve <ticket> --action <action> --gate-id <gateId> --json [--note] [--run]`
  - rejects `reject` without a non-empty note before invoking the CLI
  - maps `stale_gate` to an actionable error telling the agent to re-fetch, never resolve again automatically
- [x] `lyra_wait` summary must mention when a ticket is at a gate and which tool to call next; do not auto-open `ask` from a tool.
- [x] Add gate details to `lyra_status` when a run is active (gate count and ticket ids only).

### 2.3 — Review skill and `ask` form

- [x] Update `packages/omp/skills/lyra/SKILL.md` with a deterministic workflow:
  1. `lyra_wait` until gate/needs_input.
  2. On gate: call `lyra_gate`; build the `ask` form from its `details`.
  3. On plan gate: actions `approve|reject`.
  4. On review gate: actions `approve-merge|approve-no-merge|reject`; include note.
  5. On `needs_input`: ask the exact question from `lyra_tickets show` / run result; do not synthesize.
  6. Call `lyra_gate_resolve` with the returned `gate_id` and action only after confirming the ask did not time out and contains an action; an empty or timed-out form is never an approval.
  7. On `stale_gate`: re-fetch and re-ask; never auto-approve.
  8. If `ask` is unavailable/headless: final answer with gate summary, action list, and board URL; do not resolve.
- [x] Add a reviewed HTML template in the skill with:
  - hidden `gate_id`
  - `p`/`table` summary: ticket, kind, attempt, diff stat
  - radio group `action`
  - `<textarea name="note">` for reject/optional note
  - no buttons, no scripts, no full diff
  - no radio preselected, so an `ask` timeout submits no action and cannot resolve as approval
- [x] The skill must not call `lyra approve`/`lyra reject` directly; those remain human/debug commands.

### 2.4 — Tests

- [x] Restore `packages/omp/test/agent-tools.test.mjs` with a mock `lyra` executable and assert:
  - no tool accepts `args`
  - read/write approval tiers
  - `lyra_gate` parses `GateView`
  - `lyra_gate_resolve` passes `--gate-id`, action, and note
  - `lyra_wait` names a gate ticket by id and returns `details.gates` as ids
  - a timed-out or action-less ask is documented as unresolved
  - stale error maps to `isError` with `code: stale_gate` and does not retry
  - reject without note fails before calling the mock
  - aborting a wait kills the mock child (keep the old cancellation test)
- [x] Add a static skill test that the template contains `name="gate_id"`, `name="action"`, and values `approve-merge`/`approve-no-merge`/`reject`.
- [x] `cd packages/omp && npm test` passes.

## Acceptance

- `cd packages/omp && npm test` passes, including gate/stale/no-note cases.
- A mock OMP tool transcript shows `lyra_wait -> lyra_gate -> ask -> lyra_gate_resolve` and no direct `lyra approve/reject` call.
- `lyra_gate_resolve` with a stale gate returns `isError: true`, `code: stale_gate`, and leaves the fixture run state unchanged.
- The `lyra` skill template contains the hidden gate id, action radio group, and note textarea; preselects no action; and explicitly disables headless and timeout auto-resolution.
- `omp plugin` can load the restored package from `packages/omp` (or the documented local link) without a broken symlink.
