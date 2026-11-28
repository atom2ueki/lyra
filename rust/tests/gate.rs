use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use lyra::conductor::{
    MonitorOptions, RunStatus, RunTicketStatus, StartOptions, load_state, monitor_run, save_state,
    start_run,
};
use lyra::gate::{GateAction, resolve_gate, show_gate};
use lyra::project::store_dir_for;
use lyra::project_config::ProjectConfig;
use lyra::store::{NewTicket, create_ticket, ensure_store};

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(status.success(), "git {}", args.join(" "));
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    fs::write(dir.path().join("README.md"), "test\n").unwrap();
    git(dir.path(), &["add", "README.md"]);
    git(dir.path(), &["commit", "-qm", "init"]);
    dir
}

fn worker_script(dir: &Path) -> PathBuf {
    let path = dir.join("fake-worker.sh");
    let script = r#"#!/bin/sh
set -eu
MODE="${1:-build}"
SUBJECT="${LYRA_TICKET_SUBJECT:?}"
RESULT="${LYRA_RESULT_FILE:?}"
PLAN="${LYRA_PLAN_FILE:?}"
WORKTREE="${LYRA_WORKTREE:?}"
if [ "$MODE" = "plan" ]; then
  printf '# Plan for %s\n\n1. Implement\n2. Verify\n' "$SUBJECT" > "$PLAN"
  printf 'status: done\nsummary: plan ready\nverification: plan only\nblockers:\n' > "$RESULT"
  exit 0
fi
printf '%s\n' "$SUBJECT" > "$WORKTREE/feature.txt"
git -C "$WORKTREE" add -A
git -C "$WORKTREE" commit -qm "$SUBJECT"
printf 'status: done\nsummary: implemented\nverification: file committed\nblockers:\n' > "$RESULT"
"#;
    fs::write(&path, script).unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).unwrap();
    path
}

fn write_config(repo: &Path, script: &Path) {
    let script = script.display();
    fs::write(
        repo.join("lyra.toml"),
        format!(
            r#"[project]
base_ref = "main"
max_parallel = 1
max_seconds = 30

[worker]
plan = ["sh", "{script}", "plan"]
build = ["sh", "{script}", "build"]
"#
        ),
    )
    .unwrap();
}

fn start(repo: &Path, store: &Path) -> lyra::conductor::RunState {
    let config = ProjectConfig::load(repo).unwrap();
    start_run(StartOptions {
        repo: repo.to_path_buf(),
        store: store.to_path_buf(),
        project_id: "proj-gate".to_string(),
        config,
        max_parallel: None,
        max_seconds: None,
        ticket_ids: Vec::new(),
        base_ref: None,
        dry_run: false,
        run_id: Some("run-gate".to_string()),
    })
    .unwrap()
}

fn monitor(run_dir: &Path) -> lyra::conductor::RunState {
    monitor_run(MonitorOptions {
        run_dir: run_dir.to_path_buf(),
        once: true,
        interval_ms: 10,
        timeout_ms: Some(200),
        max_parallel: None,
    })
    .unwrap()
}

fn wait_for(
    run_dir: &Path,
    status: RunTicketStatus,
    timeout: Duration,
) -> lyra::conductor::RunState {
    let deadline = Instant::now() + timeout;
    loop {
        let state = monitor(run_dir);
        if state.tickets.values().any(|ticket| ticket.status == status) {
            return state;
        }
        assert!(
            Instant::now() < deadline,
            "did not reach {status:?}: {state:#?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn setup() -> (tempfile::TempDir, PathBuf, lyra::conductor::RunState) {
    let repo = repo();
    let script = worker_script(repo.path());
    write_config(repo.path(), &script);
    let store = store_dir_for(repo.path());
    ensure_store(&store).unwrap();
    create_ticket(
        &store,
        NewTicket {
            project_id: "proj-gate".to_string(),
            subject: "Alpha".to_string(),
            prompt: "Implement Alpha".to_string(),
            blocked_by: Vec::new(),
            priority: 2,
            labels: Vec::new(),
            model_class: None,
            acceptance: Some("feature.txt exists".to_string()),
            plan: None,
            parent: None,
            origin: Some("test".to_string()),
            harness: None,
        },
    )
    .unwrap();
    let started = start(repo.path(), &store);
    let run_dir = PathBuf::from(&started.run_dir);
    let state = wait_for(
        &run_dir,
        RunTicketStatus::AwaitingPlan,
        Duration::from_secs(10),
    );
    (repo, run_dir, state)
}

#[test]
fn show_returns_gate_data_and_resolve_advances_plan() {
    let (_repo, run_dir, state) = setup();
    let ticket_id = state.tickets.keys().next().unwrap().clone();
    let gate = show_gate(&run_dir, &ticket_id).unwrap();
    assert_eq!(gate.kind, "plan");
    assert_eq!(gate.actions, vec!["approve", "reject"]);
    assert_eq!(gate.status, "awaiting_plan");
    let json = serde_json::to_value(&gate).unwrap();
    assert_eq!(json["kind"], "plan");
    assert_eq!(json["schemaVersion"], 1);
    assert!(json["gateId"].is_string());
    assert!(json["diffStat"].is_null());
    assert!(gate.artifacts.plan.as_deref().unwrap().ends_with("PLAN.md"));
    assert!(gate.artifacts.diff.is_none() || gate.diff_stat.is_some());

    let resolved = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &gate.gate_id,
        None,
    )
    .unwrap();
    assert_eq!(resolved.action, "approve");
    assert_eq!(resolved.ticket_status, "running");
    let after_plan = load_state(&run_dir).unwrap();
    assert_eq!(
        after_plan.tickets[&ticket_id].phase.as_deref(),
        Some("building")
    );
    let old_plan = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &gate.gate_id,
        None,
    )
    .unwrap_err();
    assert!(old_plan.to_string().contains("stale_gate"));

    let _state = wait_for(
        &run_dir,
        RunTicketStatus::AwaitingReview,
        Duration::from_secs(10),
    );
    let review = show_gate(&run_dir, &ticket_id).unwrap();
    assert_eq!(review.kind, "review");
    assert_eq!(
        review.actions,
        vec!["approve-merge", "approve-no-merge", "reject"]
    );
    let stat = review.diff_stat.as_ref().unwrap();
    assert_eq!(stat.files, 1);
    assert_eq!(stat.insertions, 1);
    assert_eq!(stat.deletions, 0);

    let done = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::ApproveNoMerge,
        &review.gate_id,
        None,
    )
    .unwrap();
    assert_eq!(done.ticket_status, "done");
    let done_state = load_state(&run_dir).unwrap();
    let done_ticket = &done_state.tickets[&ticket_id];
    assert_eq!(
        done_ticket.detail.as_deref(),
        Some("approved without merge")
    );
    assert!(done_ticket.result.is_some());
    let settled = monitor(&run_dir);
    assert_eq!(
        settled.status,
        RunStatus::Done,
        "run should settle after merge/no-merge approval"
    );
}

#[test]
fn stale_gate_is_rejected_without_state_change() {
    let (_repo, run_dir, state) = setup();
    let ticket_id = state.tickets.keys().next().unwrap().clone();
    let plan = show_gate(&run_dir, &ticket_id).unwrap();
    resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &plan.gate_id,
        None,
    )
    .unwrap();
    let after_approve = load_state(&run_dir).unwrap();

    let error = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &plan.gate_id,
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("stale_gate"));
    let unchanged = load_state(&run_dir).unwrap();
    assert_eq!(after_approve.revision, unchanged.revision);
    assert_eq!(
        after_approve.tickets[&ticket_id].status,
        unchanged.tickets[&ticket_id].status
    );
}

#[test]
fn reject_requires_note_and_invalid_action_does_not_mutate() {
    let (_repo, run_dir, state) = setup();
    let ticket_id = state.tickets.keys().next().unwrap().clone();
    let gate = show_gate(&run_dir, &ticket_id).unwrap();
    let before = load_state(&run_dir).unwrap();

    let error = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Reject,
        &gate.gate_id,
        Some("   "),
    )
    .unwrap_err();
    assert!(error.to_string().contains("invalid_action"));
    assert_eq!(before.revision, load_state(&run_dir).unwrap().revision);

    let error = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::ApproveMerge,
        &gate.gate_id,
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("invalid_action"));
    assert_eq!(before.revision, load_state(&run_dir).unwrap().revision);

    let resolved = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Reject,
        &gate.gate_id,
        Some("tighten the plan"),
    )
    .unwrap();
    assert_eq!(resolved.action, "reject");
    let rejected = load_state(&run_dir).unwrap();
    assert_eq!(
        rejected.tickets[&ticket_id].phase.as_deref(),
        Some("planning")
    );
    let feedback =
        fs::read_to_string(run_dir.join("workers").join(&ticket_id).join("FEEDBACK.md")).unwrap();
    assert!(feedback.contains("tighten the plan"));
    let after_reject = load_state(&run_dir).unwrap();
    let stale = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &gate.gate_id,
        None,
    )
    .unwrap_err();
    assert!(stale.to_string().contains("stale_gate"));
    assert_eq!(
        after_reject.revision,
        load_state(&run_dir).unwrap().revision
    );
}
#[test]
fn review_approve_merge_lands_the_branch() {
    let (repo, run_dir, state) = setup();
    let ticket_id = state.tickets.keys().next().unwrap().clone();
    let plan = show_gate(&run_dir, &ticket_id).unwrap();
    resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &plan.gate_id,
        None,
    )
    .unwrap();
    wait_for(
        &run_dir,
        RunTicketStatus::AwaitingReview,
        Duration::from_secs(10),
    );
    let review = show_gate(&run_dir, &ticket_id).unwrap();
    let resolution = resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::ApproveMerge,
        &review.gate_id,
        None,
    )
    .unwrap();
    assert_eq!(resolution.ticket_status, "done");
    let done = load_state(&run_dir).unwrap();
    let done_ticket = &done.tickets[&ticket_id];
    assert_eq!(done_ticket.detail.as_deref(), Some("approved and merged"));
    assert!(done_ticket.result.is_some());
    let settled = monitor(&run_dir);
    assert_eq!(settled.status, RunStatus::Done);
    assert!(repo.path().join("feature.txt").exists());
}
#[test]
fn concurrent_resolve_of_one_gate_has_one_winner() {
    let (_repo, run_dir, state) = setup();
    let ticket_id = state.tickets.keys().next().unwrap().clone();
    let plan = show_gate(&run_dir, &ticket_id).unwrap();
    resolve_gate(
        &run_dir,
        &ticket_id,
        GateAction::Approve,
        &plan.gate_id,
        None,
    )
    .unwrap();
    let _state = wait_for(
        &run_dir,
        RunTicketStatus::AwaitingReview,
        Duration::from_secs(10),
    );
    let review = show_gate(&run_dir, &ticket_id).unwrap();
    let barrier = Arc::new(Barrier::new(3));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let run_dir = run_dir.clone();
        let ticket_id = ticket_id.clone();
        let gate_id = review.gate_id.clone();
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            resolve_gate(
                &run_dir,
                &ticket_id,
                GateAction::ApproveNoMerge,
                &gate_id,
                None,
            )
            .map(|_| ())
        }));
    }
    barrier.wait();
    let results: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    let loser = results.iter().find(|result| result.is_err()).unwrap();
    assert!(
        loser
            .as_ref()
            .unwrap_err()
            .to_string()
            .contains("stale_gate")
    );
    assert_eq!(monitor(&run_dir).status, RunStatus::Done);
}
#[test]
fn unrelated_ticket_change_does_not_change_gate_id() {
    let (_repo, run_dir, state) = setup();
    let ticket_id = state.tickets.keys().next().unwrap().clone();
    let before = show_gate(&run_dir, &ticket_id).unwrap();
    create_ticket(
        Path::new(&state.store),
        NewTicket {
            project_id: "proj-gate".to_string(),
            subject: "Unrelated".to_string(),
            prompt: "unrelated".to_string(),
            blocked_by: Vec::new(),
            priority: 2,
            labels: Vec::new(),
            model_class: None,
            acceptance: None,
            plan: None,
            parent: None,
            origin: Some("test".to_string()),
            harness: None,
        },
    )
    .unwrap();
    let mut bumped = load_state(&run_dir).unwrap();
    save_state(&mut bumped).unwrap();
    let after = show_gate(&run_dir, &ticket_id).unwrap();
    assert_eq!(before.gate_id, after.gate_id);
}
