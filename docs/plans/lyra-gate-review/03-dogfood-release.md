# Phase 3 — Dogfood, evidence, and release (cleanup)

**Goal:** Prove the review flow in a real OMP session, record the transcript/evidence, and ship Lyra 0.7.3 with the restored adapter.
**Depends on:** 1, 2.
**Ships behind:** no flag; the adapter/skill become the documented path after dogfood passes.

## Background (verified)

- Current Lyra release is 0.7.2; `rust/Cargo.toml` version is the release source.
- The board and CLI remain the fallback; the OMP flow must not change their semantics.
- The package symlink is currently broken; the release must leave a loadable plugin path.
- The project has no hosted CI for this surface; the local gates are `cargo test` and `cd packages/omp && npm test`.

## Tasks

### 3.1 — Fixture and transcript

- [ ] Create a throwaway fixture repo with two tickets: one that stops at plan, one that reaches review with a small diff. Use the existing test harness patterns in `rust/tests/`; do not add fixture secrets.
- [ ] Run a real lead OMP session in the fixture with the restored skill:
  - `lyra_start`
  - `lyra_wait`
  - `lyra_gate`
  - `ask` form: plan approve, then review approve-merge/no-merge
  - `lyra_gate_resolve`
- [ ] Record a short transcript in `docs/evidence/omp-review-<date>.md`: tool calls, form choices, gate ids (hashed/truncated if desired), final state, and one stale-gate retry.
- [ ] Verify the board sees the same final state; no OMP-local state is authoritative.

### 3.2 — Failure and boundary checks

- [ ] Stale gate: keep an old gate form open, resolve in another path, then submit the old gate id; confirm `stale_gate`, no state change, and the skill re-fetches.
- [ ] Reject: plan reject → re-plan; review reject → rebuild; note appears in `FEEDBACK.md`.
- [ ] `needs_input`: worker returns an exact question; the skill asks it and never synthesizes an answer.
- [ ] Headless/no-UI: `ask` unavailable; the skill emits a final answer with action list and board URL, does not resolve.
- [ ] Merge conflict: review approve-merge returns the existing merge conflict error; no false done state.

### 3.3 — Docs and release

- [ ] Update `README.md` and `packages/omp/README.md`:
  - install/link the plugin
  - the gate flow and the `ask` policy
  - board/CLI fallback
  - no out-of-band notification yet
- [ ] Bump `rust/Cargo.toml` and `packages/omp/package.json` to `0.7.3`.
- [ ] Run the release workflow, publish assets/checksums, and verify `lyra upgrade` on this machine.
- [ ] Record release evidence in `docs/evidence/omp-review-<date>.md`.

## Acceptance

- `cd rust && cargo test` passes; `cd packages/omp && npm test` passes.
- A real OMP transcript shows plan/review gates surfaced via `ask`, resolved through `lyra_gate_resolve`, with no direct `lyra approve/reject` call.
- Stale gate test returns `stale_gate` and leaves the run unchanged; reject and merge-conflict tests behave as above.
- `lyra status --json --concise` and the board show the same final ticket/run state after the OMP flow.
- Plugin loads from the documented path; no broken `@atom2ueki/lyra-omp` symlink.
- `lyra --version` is `0.7.3` after `lyra upgrade`; release assets and `SHA256SUMS` exist.
