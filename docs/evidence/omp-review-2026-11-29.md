# OMP review-flow dogfood — 2026-11-29

Run in a throwaway fixture at `/tmp/lyra-dogfood-20261129` with a real interactive OMP
session (`omp v19.2.1`, model `opencode-go/deepseek-v4.1-flash`) and the restored
`packages/omp` plugin linked through `omp plugin link ./packages/omp`.

- Lyra binary: local `rust/target/debug/lyra` at the phase-2 merge.
- Fixture store: `/tmp/lyra-dogfood-20261129/.home`.
- Fixture tickets: `HollowGlade` (Alpha), `ShiningComet` (Beta), both planned by a fake
  worker and implemented in isolated worktrees.
- OMP session: `01a22445-68c9-74e9-a05d-f83235d97ac6`.

## Main transcript

The lead agent read `skill://lyra`, then used only typed Lyra tools:

| Step | Tool call | Result |
|---|---|---|
| 1 | `lyra_status` | 2 ready tickets, no run |
| 2 | `lyra_start` | `run-20261128T222759-e50e08` |
| 3 | `lyra_wait` | `awaiting`, revision 6, `Gates: HollowGlade, ShiningComet — call lyra_gate` |
| 4 | `lyra_gate` ×2 | two plan gates, `Actions: approve, reject`, attempt 1 |
| 5 | `ask` (HollowGlade) | user chose `approve` |
| 6 | `lyra_gate_resolve` | `HollowGlade approve: running` |
| 7 | `ask` (ShiningComet) | user chose `approve` |
| 8 | `lyra_gate_resolve` | `ShiningComet approve: running` |
| 9 | `lyra_wait` | `awaiting`, revision 11, both review gates |
| 10 | `lyra_gate` ×2 | review gates, `Actions: approve-merge, approve-no-merge, reject`, attempt 2, diff `1 files, +1, -0` |
| 11 | `ask` (HollowGlade) | user chose `approve-no-merge` |
| 12 | `lyra_gate_resolve` | `HollowGlade approve-no-merge: done (run running)` |
| 13 | `ask` (ShiningComet) | user chose `approve-no-merge` |
| 14 | `lyra_gate_resolve` | `ShiningComet approve-no-merge: done (run running)` |
| 15 | `lyra_wait` | `done`, revision 14 |
| 16 | `lyra_control` | `close`; run closed at revision 15 |
| 17 | `lyra_tickets` | `HollowGlade Alpha [done]`, `ShiningComet Beta [done]` |

The ask answers recorded in the session:

```json
{"gate_id":"ed41214db1f288c9437d86965353f5f6674699ab0d7fe3eb9b03ab72a74cc112","action":"approve","note":""}
{"gate_id":"93b4ebc0e8fd23c9e1e9250143e53e0a316945fbb9f6995abca8b1503f723620","action":"approve","note":""}
{"gate_id":"39734f85f8febfd7495b3873c623f65d4d99780b9e445adaa3da9fbd6fbd3001","action":"approve-no-merge","note":""}
{"gate_id":"d48acc1594cd0f570a556fb8402daf0d90bfce230dd9d0254512ed58a3041b12","action":"approve-no-merge","note":""}
```

No `lyra approve` or `lyra reject` command appears in the session. The first
`lyra_gate_resolve` attempt used flags and failed with `missing required argument
ticketId`; the agent retried with the positional form and succeeded. Both retries stayed
on the gate path; no direct approval was used.

## Final state

`lyra status --json --concise`:

```json
{
  "graph": {"total": 2, "done": 2, "failed": 0, "ready": [], "blocked": []},
  "run": {
    "runId": "run-20261128T222759-e50e08",
    "status": "closed",
    "revision": 15
  },
  "next": "done"
}
```

The OMP run closed at revision 15 with both OMP tickets `done`. The board was checked
after the stale-gate fixture ran in the same store; `/api/state` showed counts
`done: 3`, the OMP tickets plus `NobleHeron`, and the latest run (`6ebb67`) `closed` at
revision 9. No OMP-local state exists; the store and run directory are the only state.

## Stale-gate retry

A second run in the same fixture (`NobleHeron`,
`run-20261128T223028-6ebb67`) resolved its plan gate, then replayed the old gate id:

```text
exit=1
{
  "error": {
    "code": "stale_gate",
    "message": "stale_gate: NobleHeron gate changed; expected b75c03de93e6683ea62d94f1bb0cf8471322f85fddc84d0157e285c4a362ee63, current 5eddce44017156416a0fbf28e79e4c25c31d43a075124719248186f840b58147"
  },
  "ok": false
}
revision_before_stale=5 revision_after_stale=5
```

The ticket remained `running`; revision did not change. The skill text requires the agent
to re-fetch with `lyra_gate` and re-ask, never retry the old id. The review gate then
resolved with `approve-no-merge`, and the run closed at revision 9.

## Boundary checks

All checks are the repository's existing Rust tests:

```text
cargo test --test gate
  show_returns_gate_data_and_resolve_advances_plan ... ok
  stale_gate_is_rejected_without_state_change ... ok
  reject_requires_note_and_invalid_action_does_not_mutate ... ok
  review_approve_merge_lands_the_branch ... ok
  concurrent_resolve_of_one_gate_has_one_winner ... ok
  unrelated_ticket_change_does_not_change_gate_id ... ok

cargo test --test lifecycle merge_conflict_is_detected_without_landing_the_branch
  ... ok

cargo test --test lifecycle plan_needs_input_parks_and_keeps_the_worktree
  ... ok
```

- Reject: the gate test asserts a non-empty note is required, the worker returns to
  planning, and `FEEDBACK.md` contains the note.
- Needs input: the lifecycle test asserts the run parks and keeps the worker worktree for
  resume; the skill tells the lead agent to ask the exact question and never synthesize.
- Merge conflict: the lifecycle test asserts the merge conflict error without landing the
  branch or marking done.
- Headless/no-UI: the skill has a static-test-covered fallback that reports the gate
  summary, actions, and board URL and does not resolve.

## Plugin load

`omp plugin link ./packages/omp --json` reported `@atom2ueki/lyra-omp` at
`/Users/atom2ueki/Documents/atom2ueki/lyra/packages/omp`; the symlink under
`~/.omp/plugins/node_modules/@atom2ueki/lyra-omp` points at that directory. The dogfood
session loaded `skill://lyra` and the eight typed tools from it.

## Cleanup

The fixture is throwaway. The first OMP attempt ran without the fixture `LYRA_HOME` and
created two stray tickets in the default store for the same project id; that stray store
(`~/.lyra/stores/17158a151ebc`) was removed. The board server used for the state check was
stopped.

## Release 0.7.3

- Version bump: `rust/Cargo.toml`, `rust/Cargo.lock`, `packages/omp/package.json`.
- Release workflow: `46197189185` (`release.yml`) succeeded for
  `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`.
- macOS Apple Silicon archive built locally with
  `cargo build --release --locked --manifest-path rust/Cargo.toml` and uploaded as
  `lyra-aarch64-apple-darwin.tar.gz`.
- Published assets: the two Linux archives, the macOS archive, and `SHA256SUMS`.
- `lyra upgrade --check` reported `current: 0.7.2`, `latest: 0.7.3`; `lyra upgrade`
  installed `lyra 0.7.3` at `/Users/atom2ueki/.local/bin/lyra`.
- `omp plugin link ./packages/omp --json` and `omp plugin list --json` both report the
  adapter at version `0.7.3`, enabled, from `packages/omp`.

Release assets:

```text
lyra-aarch64-apple-darwin.tar.gz
lyra-aarch64-unknown-linux-gnu.tar.gz
lyra-x86_64-unknown-linux-gnu.tar.gz
SHA256SUMS
```
