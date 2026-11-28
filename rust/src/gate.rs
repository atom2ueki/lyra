use anyhow::{Result, bail};
use clap::ValueEnum;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

use crate::conductor::{
    RunLock, RunState, RunTicketStatus, approve_ticket_unlocked, load_state, reject_ticket_unlocked,
};
use crate::store::read_ticket;
use crate::worker::WorkerPaths;

pub const GATE_SCHEMA_VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GateAction {
    #[value(name = "approve")]
    Approve,
    #[value(name = "approve-merge")]
    ApproveMerge,
    #[value(name = "approve-no-merge")]
    ApproveNoMerge,
    #[value(name = "reject")]
    Reject,
}

impl GateAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::ApproveMerge => "approve-merge",
            Self::ApproveNoMerge => "approve-no-merge",
            Self::Reject => "reject",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffStat {
    pub files: usize,
    pub insertions: usize,
    pub deletions: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GateArtifacts {
    pub plan: Option<String>,
    pub result: Option<String>,
    pub diff: Option<String>,
    pub log: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GateView {
    pub schema_version: u8,
    pub run_id: String,
    pub ticket_id: String,
    pub subject: String,
    pub gate_id: String,
    pub claim_id: String,
    pub status: String,
    pub kind: String,
    pub attempt: u32,
    pub branch: String,
    pub base_ref: String,
    pub base_head: String,
    pub worktree: String,
    pub phase: Option<String>,
    pub error: Option<String>,
    pub summary: String,
    pub diff_stat: Option<DiffStat>,
    pub artifacts: GateArtifacts,
    pub actions: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GateResolution {
    pub schema_version: u8,
    pub run_id: String,
    pub ticket_id: String,
    pub gate_id: String,
    pub action: &'static str,
    pub ticket_status: String,
    pub run_status: String,
    pub message: String,
}

fn gate_id(
    run_id: &str,
    ticket_id: &str,
    claim_id: &str,
    status: RunTicketStatus,
    attempt: u32,
) -> String {
    let mut hasher = Sha256::new();
    for part in [
        run_id,
        ticket_id,
        claim_id,
        status.as_str(),
        &attempt.to_string(),
    ] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    format!("{:x}", hasher.finalize())
}

fn actions_for(status: RunTicketStatus) -> Vec<&'static str> {
    match status {
        RunTicketStatus::AwaitingPlan => vec!["approve", "reject"],
        RunTicketStatus::AwaitingReview => {
            vec!["approve-merge", "approve-no-merge", "reject"]
        }
        _ => Vec::new(),
    }
}

fn kind_for(status: RunTicketStatus) -> &'static str {
    match status {
        RunTicketStatus::AwaitingPlan => "plan",
        RunTicketStatus::AwaitingReview => "review",
        _ => "none",
    }
}

fn existing(path: &Path) -> Option<String> {
    path.exists().then(|| path.display().to_string())
}

const MAX_DIFF_BYTES: u64 = 1024 * 1024;

fn diff_stat(path: &Path) -> Option<DiffStat> {
    if fs::metadata(path).ok()?.len() > MAX_DIFF_BYTES {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let mut files = 0usize;
    let mut insertions = 0usize;
    let mut deletions = 0usize;
    let mut in_hunk = false;
    for line in text.lines() {
        if line.starts_with("diff --git ") {
            files += 1;
            in_hunk = false;
        } else if line.starts_with("@@") {
            in_hunk = true;
        } else if in_hunk && line.starts_with('+') {
            insertions += 1;
        } else if in_hunk && line.starts_with('-') {
            deletions += 1;
        }
    }
    Some(DiffStat {
        files,
        insertions,
        deletions,
    })
}

pub fn show_gate(run_dir: &Path, ticket_id: &str) -> Result<GateView> {
    let state = load_state(run_dir)?;
    gate_view(&state, ticket_id)
}

fn gate_view(state: &RunState, ticket_id: &str) -> Result<GateView> {
    let ticket = state
        .tickets
        .get(ticket_id)
        .ok_or_else(|| anyhow::anyhow!("unknown_ticket: {ticket_id} is not part of this run"))?;
    if !matches!(
        ticket.status,
        RunTicketStatus::AwaitingPlan | RunTicketStatus::AwaitingReview
    ) {
        bail!("not_at_gate: {ticket_id} is {}", ticket.status.as_str());
    }
    let stored = read_ticket(Path::new(&state.store), ticket_id)?
        .ok_or_else(|| anyhow::anyhow!("unknown_ticket: {ticket_id} is not in the ticket store"))?;
    let paths = WorkerPaths::new(Path::new(&state.run_dir), ticket_id);
    let actions = actions_for(ticket.status);
    let phase = ticket.phase.as_deref().unwrap_or(ticket.status.as_str());
    let summary = format!(
        "{} — attempt {} · {}{}",
        stored.subject,
        ticket.attempt,
        phase,
        ticket
            .detail
            .as_deref()
            .map(|detail| format!(" · {detail}"))
            .unwrap_or_default()
    );
    Ok(GateView {
        schema_version: GATE_SCHEMA_VERSION,
        run_id: state.run_id.clone(),
        ticket_id: ticket_id.to_string(),
        subject: stored.subject,
        gate_id: gate_id(
            &state.run_id,
            ticket_id,
            &ticket.claim_id,
            ticket.status,
            ticket.attempt,
        ),
        claim_id: ticket.claim_id.clone(),
        status: ticket.status.as_str().to_string(),
        kind: kind_for(ticket.status).to_string(),
        attempt: ticket.attempt,
        branch: ticket.branch.clone(),
        base_ref: state.base_ref.clone(),
        base_head: ticket.base_head.clone(),
        worktree: ticket.worktree.clone(),
        phase: ticket.phase.clone(),
        error: ticket.error.clone(),
        summary,
        diff_stat: diff_stat(&paths.diff),
        artifacts: GateArtifacts {
            plan: existing(&paths.plan),
            result: existing(&paths.result_md),
            diff: existing(&paths.diff),
            log: existing(&paths.log),
        },
        actions,
    })
}

pub fn resolve_gate(
    run_dir: &Path,
    ticket_id: &str,
    action: GateAction,
    expected_gate_id: &str,
    note: Option<&str>,
) -> Result<GateResolution> {
    let _lock = RunLock::acquire(run_dir)?;
    let state = load_state(run_dir)?;
    let ticket = state
        .tickets
        .get(ticket_id)
        .ok_or_else(|| anyhow::anyhow!("unknown_ticket: {ticket_id} is not part of this run"))?;
    let current = gate_id(
        &state.run_id,
        ticket_id,
        &ticket.claim_id,
        ticket.status,
        ticket.attempt,
    );
    if current != expected_gate_id {
        bail!(
            "stale_gate: {ticket_id} gate changed; expected {expected_gate_id}, current {current}"
        );
    }
    if !matches!(
        ticket.status,
        RunTicketStatus::AwaitingPlan | RunTicketStatus::AwaitingReview
    ) {
        bail!("not_at_gate: {ticket_id} is {}", ticket.status.as_str());
    }
    let note = note.unwrap_or("").trim();
    if action == GateAction::Reject && note.is_empty() {
        bail!("invalid_action: reject requires a non-empty --note");
    }
    match (ticket.status, action) {
        (RunTicketStatus::AwaitingPlan, GateAction::Approve)
        | (RunTicketStatus::AwaitingReview, GateAction::ApproveMerge) => {
            approve_ticket_unlocked(run_dir, ticket_id, true)?;
        }
        (RunTicketStatus::AwaitingReview, GateAction::ApproveNoMerge) => {
            approve_ticket_unlocked(run_dir, ticket_id, false)?;
        }
        (RunTicketStatus::AwaitingPlan, GateAction::Reject)
        | (RunTicketStatus::AwaitingReview, GateAction::Reject) => {
            reject_ticket_unlocked(run_dir, ticket_id, note)?;
        }
        _ => {
            bail!(
                "invalid_action: {} is not valid for {}",
                action.as_str(),
                ticket.status.as_str()
            );
        }
    }
    let next = load_state(run_dir)?;
    let next_ticket = next
        .tickets
        .get(ticket_id)
        .ok_or_else(|| anyhow::anyhow!("unknown_ticket: {ticket_id} disappeared"))?;
    Ok(GateResolution {
        schema_version: GATE_SCHEMA_VERSION,
        run_id: next.run_id.clone(),
        ticket_id: ticket_id.to_string(),
        gate_id: expected_gate_id.to_string(),
        action: action.as_str(),
        ticket_status: next_ticket.status.as_str().to_string(),
        run_status: format!("{:?}", next.status).to_lowercase(),
        message: format!("{} {}", action.as_str(), ticket_id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_id_is_stable_and_ticket_scoped() {
        let first = gate_id(
            "run-1",
            "Alpha",
            "claim-1",
            RunTicketStatus::AwaitingReview,
            2,
        );
        assert_eq!(
            first,
            gate_id(
                "run-1",
                "Alpha",
                "claim-1",
                RunTicketStatus::AwaitingReview,
                2
            )
        );
        assert_ne!(
            first,
            gate_id(
                "run-1",
                "Beta",
                "claim-1",
                RunTicketStatus::AwaitingReview,
                2
            )
        );
        assert_ne!(
            first,
            gate_id(
                "run-1",
                "Alpha",
                "claim-1",
                RunTicketStatus::AwaitingPlan,
                2
            )
        );
    }

    #[test]
    fn diff_stat_keeps_lines_that_start_with_plus_or_minus() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("DIFF.patch");
        std::fs::write(
            &path,
            "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n++i;\n--- old\n",
        )
        .unwrap();
        let stat = diff_stat(&path).unwrap();
        assert_eq!(stat.files, 1);
        assert_eq!(stat.insertions, 1);
        assert_eq!(stat.deletions, 1);
    }

    #[test]
    fn actions_match_gate_kind() {
        assert_eq!(
            actions_for(RunTicketStatus::AwaitingPlan),
            vec!["approve", "reject"]
        );
        assert_eq!(
            actions_for(RunTicketStatus::AwaitingReview),
            vec!["approve-merge", "approve-no-merge", "reject"]
        );
    }
}
