# Lyra CLI debug reference

Use this only for human/debug commands. Agent work goes through the typed `lyra_*` tools.

## Command map

```sh
lyra status --json --concise       # graph + latest run + next action
lyra tickets list --json           # ticket summaries
lyra tickets show QuietHarbor --json     # prompt, acceptance, blockers, result
lyra tickets create --file - --json # batch DAG from stdin
lyra tickets update QuietHarbor --json [--subject T] [--prompt T] [--priority 0..4] \
                 [--acceptance T | --clear-acceptance] [--blocked-by ID]... \
                 [--clear-blocked-by] [--label T]... [--clear-labels]
lyra start --json --concise [--ticket ID]... [--tickets ID,ID] [--max-parallel N] [--dry-run]
lyra wait --run RUN --json --concise [--after-revision N] [--timeout-ms 30000]
lyra report --run RUN --json --concise
lyra gate show QuietHarbor --run RUN --json
lyra gate resolve QuietHarbor --action approve-merge --gate-id ID --run RUN --json
lyra stop --run RUN --json --concise
lyra close --run RUN --json --concise
lyra monitor --run RUN --timeout-ms N   # interactive lifecycle action
lyra graph --format mermaid|dot|json
lyra upgrade [--check] [--force] [--version TAG]
```

## State rules

- `wait` is a non-destructive poll/pass. Its timeout returns `timedOut: true` and leaves the run
  active.
- `monitor --timeout-ms` is an interactive lifecycle action; it may mark the run stopped.
- `close` removes clean run-scoped worktrees and leaves suspended worktrees in place.
- `gate resolve` requires the current gate id; stale ids are rejected without changing state.
- `tickets update` only edits `todo`/`failed` tickets, re-validates the whole graph, and writes
  nothing when rejected; `--blocked-by` and `--label` replace the entire list.
- `--ticket` may be repeated; `--tickets` is comma-separated.
- JSON errors use the `{ok:false,error:{code,message,next}}` envelope.

## Ownership

- Lead agent: typed `lyra_*` tools.
- Worker OMP: `lyra_progress`, `lyra_discover`, `lyra_finish` via the worker extension.
- Do not edit `.lyra` state, ticket JSON, or another worker's worktree by hand.
