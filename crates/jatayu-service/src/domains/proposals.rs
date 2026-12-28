//! Proposals: work the assistant prepared and did not do, waiting for a yes
//! or a no. See `jatayu_core::proposal` and `docs/plans/dreaming.md`.
//!
//! Six commands. Accepting is the one with rules in it, and they live in the
//! vault -- except for mail, whose "yes" is a send and belongs to the outbox.

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};
use jatayu_core::id::DraftId;
use jatayu_core::mail::Draft;
use jatayu_core::notice::NoticeState;
use jatayu_core::proposal::{
    DeclineReason, Outcome, Payload, Proposal, ProposalKind, ProposedRecord, send_fingerprint,
};
use jatayu_core::store::proposals::ProposalQuery;
use jatayu_core::{ProposalId, Vault};
use jiff::Timestamp;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposals {
    #[serde(default)]
    pub query: ProposalQuery,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposalRef {
    pub id: ProposalId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accept {
    pub id: ProposalId,
    /// The record as the person changed it before saying yes. Absent means
    /// as proposed.
    #[serde(default)]
    pub edited: Option<ProposedRecord>,
    /// For a memory: accepted as *true*, from the memory list, rather than
    /// merely "keep that".
    #[serde(default)]
    pub confirm: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decline {
    pub id: ProposalId,
    #[serde(default)]
    pub reason: Option<DeclineReason>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenProposals {
    /// Which proposals to mark. Empty means every pending one.
    #[serde(default)]
    pub ids: Vec<ProposalId>,
}

async fn list_proposals(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Proposals,
) -> CommandResult<Vec<Proposal>> {
    svc.on_vault_listing(move |vault| vault.proposals(&args.query)).await
}

async fn get_proposal(svc: Arc<Service>, _ctx: Ctx, args: ProposalRef) -> CommandResult<Proposal> {
    svc.on_vault(move |vault| vault.proposal(args.id)).await
}

/// Accept a proposal.
///
/// Every kind but one goes straight to [`jatayu_core::Vault::accept_proposal`],
/// which carries the rules: validate, check references, save through the
/// domain's own path, close. `Mail` is the exception -- sending is the
/// outbox's job, not the vault's, so its "yes" is handled here: the draft is
/// queued to send through exactly [`crate::domains::mail::queue_send`], the
/// same tail a person's own "send" in the composer runs, and the proposal is
/// closed on the result rather than inside the vault call.
///
/// Either way, a successful accept also raises a second [`Change`] for the
/// record it saved -- the task, block, memory, routine, note, skill or
/// draft -- beside the `Proposal` change the command table raises for every
/// write in this file, so a window showing that list refreshes without
/// having to special-case where a row came from.
async fn accept_proposal(svc: Arc<Service>, ctx: Ctx, args: Accept) -> CommandResult<Proposal> {
    let vault = svc.require()?;
    let id = args.id;
    let proposal = blocking({
        let vault = vault.clone();
        move || Ok(vault.proposal(id)?)
    })
    .await?;
    if !proposal.is_pending() {
        return Err(CommandError::new(codes::INVALID, "You already answered this suggestion."));
    }

    let accepted = match proposal.payload {
        Payload::SendMail { draft_id, fingerprint } => {
            accept_mail_proposal(&svc, &vault, id, draft_id, fingerprint).await?
        }
        _ => {
            let now = svc.now();
            blocking(move || Ok(vault.accept_proposal(id, args.edited, args.confirm, now)?)).await?
        }
    };

    if let Some((kind, op, saved_as)) = change_for_accept(&accepted) {
        // The id comes from `accepted.outcome`'s own `saved_as`, as it did
        // before the collector existed, and deliberately not from `touched`.
        // Reading it back out of the collector looked equivalent and is not:
        // `save_memory` evicts over the cap by *deleting* rows, and each
        // deletion reports itself, so a scrape of every `Memory` the command
        // touched announces the evicted memories as though this accept had
        // created them. What this event is for is the one record the
        // proposal saved, which is exactly what `saved_as` names.
        let origin = ctx.origin();
        // A catch-up with somebody new made their card too, and the shelf is
        // as much in need of reloading as the log.
        if let Payload::Create { record: ProposedRecord::Log(log) } = &accepted.payload
            && let Some(contact) = &log.new_contact
        {
            svc.events().changed(Change {
                kind: Kind::Item,
                op: Op::Created,
                id: Some(contact.id.to_string()),
                ids: Vec::new(),
                origin: origin.clone(),
            });
        }
        // What was measured in a meeting goes with its note.
        if kind == Kind::Note && op == Op::Deleted {
            svc.events().changed(Change {
                kind: Kind::Observation,
                op,
                id: None,
                ids: Vec::new(),
                origin: origin.clone(),
            });
        }
        svc.events().changed(Change { kind, op, id: Some(saved_as), ids: Vec::new(), origin });
    }
    Ok(accepted)
}

/// The `(Kind, Op)` of the second [`Change`] a successful accept raises, for
/// the record the proposal actually saved or removed -- `None` for anything
/// that did not finish `Accepted` (there is nothing to report for a decline
/// raised from inside the vault call, which answers `Err` instead).
fn change_for_accept(proposal: &Proposal) -> Option<(Kind, Op, String)> {
    let Outcome::Accepted { saved_as, .. } = &proposal.outcome else { return None };
    let kind = match proposal.kind {
        ProposalKind::Task => Kind::Task,
        ProposalKind::Block => Kind::Block,
        ProposalKind::Memory => Kind::Memory,
        ProposalKind::Routine => Kind::Routine,
        ProposalKind::Note => Kind::Note,
        ProposalKind::Mail => Kind::Draft,
        ProposalKind::Skill => Kind::Skill,
        ProposalKind::Log => Kind::Log,
    };
    let op = match &proposal.payload {
        Payload::Create { .. } => Op::Created,
        Payload::Replace { .. } => Op::Updated,
        Payload::Delete { .. } => Op::Deleted,
        // Accepting a mail proposal moves an existing draft from editing to
        // queued; nothing is created.
        Payload::SendMail { .. } => Op::Updated,
    };
    Some((kind, op, saved_as.clone()))
}

/// Accept a `SendMail` proposal: send the draft it points at, then close the
/// proposal here -- not inside [`jatayu_core::Vault::accept_proposal`],
/// which refuses `Mail` outright, because queuing a send is the outbox's
/// write, not the vault's own domain save.
///
/// A draft that is gone, sent, or discarded answers `Err` from
/// [`crate::domains::mail::queue_send`] -- [`jatayu_core::Vault::queue_draft_send`]'s
/// own checks -- and one changed since it was suggested answers `Err` from
/// [`as_suggested`]. Either closes the proposal `Declined { Other }` with
/// that same message, rather than leave it pending over something that can
/// no longer happen.
async fn accept_mail_proposal(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    id: ProposalId,
    draft_id: DraftId,
    fingerprint: String,
) -> CommandResult<Proposal> {
    let now = svc.now();
    let sent = match as_suggested(vault, draft_id, fingerprint).await {
        Ok(()) => crate::domains::mail::queue_send(svc, draft_id, None, None).await,
        Err(changed) => Err(changed),
    };
    match sent {
        Ok(draft) => {
            close_proposal(
                vault,
                id,
                Outcome::Accepted { at: now, saved_as: draft.id.to_string(), edited: false },
                now,
            )
            .await
        }
        Err(err) => {
            let _ = close_proposal(
                vault,
                id,
                Outcome::Declined {
                    at: now,
                    reason: Some(DeclineReason::Other { text: err.message.clone() }),
                },
                now,
            )
            .await;
            Err(err)
        }
    }
}

/// Refuse a draft that no longer says, or goes to, what was suggested. An
/// empty `fingerprint` is a suggestion saved without one, and a draft that
/// is gone is the send's own to refuse.
async fn as_suggested(
    vault: &Arc<Vault>,
    draft_id: DraftId,
    fingerprint: String,
) -> CommandResult<()> {
    if fingerprint.is_empty() {
        return Ok(());
    }
    let vault = vault.clone();
    blocking(move || match vault.draft(draft_id) {
        Ok(draft) if send_fingerprint(&draft) != fingerprint => Err(CommandError::new(
            codes::INVALID,
            "This draft was changed after it was suggested. Look at it, then send it.",
        )),
        _ => Ok(()),
    })
    .await
}

/// Close a proposal with a decided [`Outcome`], from the service rather than
/// through [`jatayu_core::Vault::accept_proposal`] or
/// [`jatayu_core::Vault::decline_proposal`] -- both of which insist on
/// deciding the outcome themselves. Only [`accept_mail_proposal`] needs
/// this: the vault refuses to touch a `Mail` payload at all.
async fn close_proposal(
    vault: &Arc<Vault>,
    id: ProposalId,
    outcome: Outcome,
    now: Timestamp,
) -> CommandResult<Proposal> {
    let vault = vault.clone();
    blocking(move || closed(&vault, id, outcome, now)).await
}

fn closed(
    vault: &Vault,
    id: ProposalId,
    outcome: Outcome,
    now: Timestamp,
) -> CommandResult<Proposal> {
    let mut proposal = vault.proposal(id)?;
    proposal.close(outcome, now);
    proposal.seen = true;
    vault.save_proposal(&proposal)?;
    // Sent, so wanted. One that could no longer be sent says nothing about
    // them.
    if matches!(proposal.outcome, Outcome::Accepted { .. }) {
        vault.learn_from_sent_suggestion(&proposal);
    }
    Ok(proposal)
}

/// A draft the person sends themselves answers the suggestion to send it: it
/// was wanted, and edited where it no longer reads as it was suggested. Best
/// effort: the message goes either way, and the sweep closes what is left.
pub(crate) async fn sent_by_hand(svc: &Arc<Service>, draft: &Draft) {
    let Ok(vault) = svc.require() else { return };
    let now = svc.now();
    let draft = draft.clone();
    let answered = blocking(move || {
        let mut answered = false;
        for proposal in vault.proposals(&ProposalQuery::pending_of(ProposalKind::Mail))? {
            let Payload::SendMail { draft_id, fingerprint } = &proposal.payload else { continue };
            if *draft_id != draft.id {
                continue;
            }
            let edited = !fingerprint.is_empty() && *fingerprint != send_fingerprint(&draft);
            let outcome = Outcome::Accepted { at: now, saved_as: draft.id.to_string(), edited };
            closed(&vault, proposal.id, outcome, now)?;
            answered = true;
        }
        Ok(answered)
    })
    .await;
    match answered {
        Ok(true) => svc.events().changed(Change {
            kind: Kind::Proposal,
            op: Op::Updated,
            id: None,
            ids: Vec::new(),
            origin: None,
        }),
        Ok(false) => {}
        Err(e) => tracing::warn!(error = %e, "could not close the suggestion to send a sent draft"),
    }
}

async fn decline_proposal(svc: Arc<Service>, _ctx: Ctx, args: Decline) -> CommandResult<Proposal> {
    let now = svc.now();
    let declined =
        svc.on_vault(move |vault| vault.decline_proposal(args.id, args.reason, now)).await?;
    if let Payload::SendMail { draft_id, .. } = &declined.payload {
        crate::notices::sending::settle_send_ask(&svc, *draft_id, NoticeState::Withdrawn);
    }
    Ok(declined)
}

async fn mark_proposals_seen(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SeenProposals,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.mark_proposals_seen(&args.ids)).await
}

async fn unseen_proposals(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<u64> {
    svc.on_vault(move |vault| vault.unseen_proposals()).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "list_proposals", scope: Agent, effect: Read,
        args: Proposals, returns: "Proposal[]",
        signature: &[("query", "ProposalQuery", false)],
        run: list_proposals,
    },
    command! {
        name: "get_proposal", scope: Agent, effect: Read,
        args: ProposalRef, returns: "Proposal",
        signature: &[("id", "ProposalId", true)],
        run: get_proposal,
    },
    command! {
        name: "accept_proposal", scope: Agent, effect: Write,
        change: Proposal / Updated,
        id: |a: &Accept| Some(a.id.to_string()),
        records: Says("Accepted a suggestion"),
        args: Accept, returns: "Proposal",
        signature: &[
            ("id", "ProposalId", true),
            ("edited", "ProposedRecord | null", false),
            ("confirm", "boolean", false),
        ],
        run: accept_proposal,
    },
    command! {
        name: "decline_proposal", scope: Agent, effect: Write,
        change: Proposal / Updated,
        id: |a: &Decline| Some(a.id.to_string()),
        args: Decline, returns: "Proposal",
        signature: &[("id", "ProposalId", true), ("reason", "DeclineReason | null", false)],
        run: decline_proposal,
    },
    command! {
        name: "mark_proposals_seen", scope: Agent, effect: Write,
        change: Proposal / Updated,
        ids: |a: &SeenProposals| a.ids.iter().map(|id| id.to_string()).collect(),
        // "An empty list means every pending one" -- `Vault::mark_proposals_seen`
        // takes the same `&[ProposalId]` its `ids:` closure reads straight off the
        // args, so calling it with none named touches every pending proposal in the
        // store but records nothing here: there is no id in hand to `wrote` for "all
        // of them" without a second read this method has no reason to make otherwise.
        // `run_routine`'s `mark_runs_seen` shares the exact shape (see that command's
        // own doc) but happens not to be exercised empty by any test that also
        // asserts here.
        unchecked_change: true,
        args: SeenProposals, returns: "void",
        signature: &[("ids", "ProposalId[]", false)],
        run: mark_proposals_seen,
    },
    command! {
        name: "unseen_proposals", scope: Agent, effect: Read,
        args: Nothing, returns: "number", signature: &[],
        run: unseen_proposals,
    },
];
