# Lyra OMP adapter

Typed OMP surface for the standalone Lyra conductor. The adapter shells out to the `lyra`
binary and owns no state.

## Agent tools

The lead agent uses eight domain tools; none accepts a raw CLI argument array:

| Tool | Approval | Purpose |
|---|---|---|
| `lyra_status` | read | Project graph + latest/named run summary, gates, next action |
| `lyra_tickets` | write | List/show tickets, or update a `todo`/`failed` ticket (subject, prompt, acceptance, priority, blockedBy, labels) |
| `lyra_tickets_create` | write | Create a validated batch of tickets with dependency keys |
| `lyra_start` | write | Start a run and return a `runId` immediately |
| `lyra_wait` | write | Bounded wait; returns `timedOut` without stopping the run |
| `lyra_gate` | read | Read a plan/review gate: gate id, kind, actions, phase, diff stat, artifact paths |
| `lyra_gate_resolve` | write | Resolve a gate after the user answers the ask form; stale ids are rejected |
| `lyra_control` | write | Stop or close an explicit `runId` |

`lyra_gate` does not open UI. When a gate is reported, the `lyra` skill tells the agent to call the
native `ask` tool with a form, then call `lyra_gate_resolve` with the returned `gate_id`. The form
owns presentation; Lyra owns the gate and merge state. The form preselects no action: an `ask`
timeout or cancellation has no action and must not be resolved. If `ask` is unavailable, the agent
reports the gate summary, allowed actions, and board URL instead of resolving. The board and CLI
remain the fallback; there is no out-of-band notification yet.

Install the core CLI first (`cd rust && cargo install --path .`), or set `LYRA_BIN` to an absolute
command:

```sh
# from the Lyra repository root
cd rust && cargo install --path .
cd .. && omp plugin link ./packages/omp
# restart omp or /reload-plugins
omp plugin list --json | jq '.npm[] | select(.name == "@atom2ueki/lyra-omp")'
```

`/lyra <command>` is a human/debug escape hatch that runs the CLI directly. Agents should use the
typed tools instead; workers use the separate worker extension and must not call this CLI.

Run the adapter tests with:

```sh
cd packages/omp && npm test
```
