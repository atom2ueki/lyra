# Phase 1 — Gate CLI contract (backend)

**Goal:** `lyra gate show` returns everything an OMP review card needs, and `lyra gate resolve` performs the existing approve/reject actions only when the requested gate identity is still current.
**Depends on:** nothing.
**Ships behind:** no user-visible flag; additive commands. Existing `lyra approve` / `lyra reject` remain for humans.

## Background (verified)

- Gate decisions already exist: `approve_ticket` maps `AwaitingPlan -> build`, `AwaitingReview -> merge|no-merge`; `reject_ticket` re-runs plan/build. `rust/src/conductor.rs:1466-1508`.
- CLI flags exist for `approve`/`reject` but no read model and no gate identity. `rust/src/cli.rs:140-164,808-829`.
- `RunTicketState` has `status`, `claim_id`, `attempt`, `phase`, `branch`, `worktree`, `result`, `error`. `rust/src/conductor.rs:79-108`.
- `WorkerPaths` exposes `plan`, `result_md`, `diff`, `log` and artifact paths. `rust/src/worker.rs:16-40`.
- The board API can approve/reject but only against the latest run and with no stale check. `rust/src/server.rs:323-349`.
- `sha2` is already a Lyra dependency (`rust/Cargo.toml`).

## Tasks

### 1.1 — Gate read model (`rust/src/gate.rs`)

- [x] Add `GateAction` (`Approve`, `ApproveMerge`, `ApproveNoMerge`, `Reject`) with clap kebab-case values and status validation in `resolve_gate`.
- [x] Add `gate_id(run_id, ticket_id, claim_id, status, attempt) -> String`: SHA-256 over the five fields joined by `\0` (existing `sha2` dependency); no timestamps or unrelated run revision.
- [x] Add `GateView` (`serde` camelCase):
  - `schemaVersion`, `runId`, `ticketId`, `subject`, `gateId`, `claimId`, `status`, `kind` (`plan|review`), `attempt`
  - `branch`, `baseRef`/`baseHead`, `worktree`, `phase`, `error`
  - `summary` (ticket subject + phase/detail), `diffStat` (files/insertions/deletions or null)
  - `artifacts`: `plan`, `result`, `diff`, `log` paths (strings or null)
  - `actions`: allowed action values for this gate
- [x] `show_gate(run_dir, ticket_id) -> Result<GateView>`: load state, ensure the ticket is in the run and at `AwaitingPlan`/`AwaitingReview`, compute gate id, load `WorkerPaths`, compute `diffStat` by reading `DIFF.patch` (count `diff --git`, `+`, `-` lines; cap output size).
- [x] Do not include artifact contents or secret values in `GateView`; only paths and stats.

### 1.2 — Resolve with stale protection (`rust/src/gate.rs`)

- [x] `resolve_gate(run_dir, ticket_id, action, expected_gate_id, note) -> Result<GateResolution>`:
  - load state and compute the current gate id;
  - reject with a machine-readable `stale_gate` error if `expected_gate_id` does not match;
  - validate the action against the current gate kind;
  - call `approve_ticket` / `reject_ticket` (single source of truth) and return the updated ticket/run status;
  - require a non-empty note for `Reject`.
- [x] Gate errors are prefixed (`stale_gate:`, `not_at_gate:`, `invalid_action:`, `unknown_ticket:`) and `main` maps them to `{"ok":false,"error":{"code","message"}}` with exit 1 when `--json` is set.

### 1.3 — CLI surface (`rust/src/cli.rs`)

- [x] Add a `Gate` command group with:
  - `lyra gate show <ticket> [--run <id>] [--json] [--concise]`
  - `lyra gate resolve <ticket> --action approve|approve-merge|approve-no-merge|reject --gate-id <id> [--note <text>] [--run <id>] [--json]`
- [x] `show` prints the human summary when not `--json` (ticket, kind, attempt, actions, diff stat, artifact paths).
- [x] `resolve` prints the updated run summary or the gate JSON; it must not print raw diffs.
- [x] Keep the existing `approve` / `reject` commands unchanged; document that `gate resolve` is the agent-safe path with stale protection.

### 1.4 — Tests (`rust/tests/gate.rs`)

- [x] Build a fixture run at a plan gate; assert `gate show --json` has the expected `kind`, `actions`, `gateId`, and null/defined artifact paths.
- [x] Resolve plan `approve`; assert the ticket moves to build (`phase: building`) and the gate id is no longer valid.
- [x] Resolve review `approve-no-merge` and `approve-merge` in separate fixtures; assert ticket `done`, result/detail, and branch merge behavior.
- [x] Reject with a note; assert the phase re-runs and the old gate id returns `stale_gate` with no state change.
- [x] Assert unrelated ticket state changes do not change this ticket's gate id.
- [x] Assert invalid action for gate kind returns `invalid_action` without updating state.

## Acceptance

- `cd rust && cargo test --test gate` passes.
- `cd rust && cargo test` passes.
- In a fixture run at `awaiting_review`, `lyra gate show <ticket> --json` returns `kind:"review"`, all three actions, `gateId`, and a `diffStat`; `lyra gate resolve <ticket> --action approve-no-merge --gate-id <id> --json` exits 0 and the ticket is `done`.
- Repeating the same resolve with the old gate id exits non-zero with `stale_gate` and leaves `state.json` unchanged.
- No diff or artifact content appears in `gate show` output.
