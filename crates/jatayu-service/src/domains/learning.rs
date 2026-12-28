//! The commands behind What Jatayu has learned: what each prompt that learns
//! has learned (`jatayu_core::learning`), and what the person does with it.
//!
//! Each answers the prompt as the page then shows it. What the person does
//! takes effect at once, and when it moves a line of mail's in force, the
//! replies written ahead under the old ones are let go.

use std::sync::Arc;

use jatayu_core::learning::{Learnable, Learned, LearnedView};
use jatayu_core::{LessonId, Vault};
use jiff::Timestamp;
use serde::Deserialize;

use super::Nothing;
use super::writing::said_as_it_is;
use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptRef {
    pub prompt: Learnable,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchLearning {
    pub prompt: Learnable,
    pub on: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOwnLine {
    pub prompt: Learnable,
    /// The line of theirs to change. Absent for a new one.
    #[serde(default)]
    pub id: Option<LessonId>,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineRef {
    pub prompt: Learnable,
    pub id: LessonId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeLesson {
    pub prompt: Learnable,
    pub id: LessonId,
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoLesson {
    pub prompt: Learnable,
    pub version: u32,
    /// Which change of the version, by its place in the list, the first
    /// being 0. Absent for the whole of it.
    #[serde(default)]
    pub change: Option<usize>,
}

/// One prompt as the page shows it. Blocking.
fn view(vault: &Vault, prompt: Learnable, now: Timestamp) -> jatayu_core::Result<LearnedView> {
    let cannot = crate::learning::cannot_learn(vault, prompt);
    vault.learned_view(prompt, cannot, now)
}

async fn fresh(svc: &Service, prompt: Learnable) -> CommandResult<LearnedView> {
    let now = svc.now();
    svc.on_vault(move |vault| view(vault, prompt, now)).await
}

/// Run what changes what `prompt` learned, and let go of the replies written
/// ahead when what mail's replies are written by is no longer what it was.
async fn keeping_replies_true<T: Send + 'static>(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    prompt: Learnable,
    run: impl FnOnce(&Vault) -> jatayu_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    let (out, moved) = {
        let vault = vault.clone();
        blocking(move || {
            let before = vault.learned(prompt)?.section();
            let out = run(&vault).map_err(said_as_it_is)?;
            Ok((out, vault.learned(prompt)?.section() != before))
        })
        .await?
    };
    if moved && prompt == Learnable::MailReplies {
        crate::mail::ai::ready::forget_all(svc, vault).await;
    }
    Ok(out)
}

/// Change what `prompt` learned, as the person does: the commands here and the
/// assistant's tools both come this way. Announcing it is the caller's.
pub(crate) async fn change<T: Send + 'static>(
    svc: &Arc<Service>,
    vault: &Arc<Vault>,
    prompt: Learnable,
    edit: impl FnOnce(&mut Learned, Timestamp) -> jatayu_core::Result<T> + Send + 'static,
) -> CommandResult<T> {
    let now = svc.now();
    keeping_replies_true(svc, vault, prompt, move |vault| {
        vault.change_learned(prompt, |l| edit(l, now))
    })
    .await
}

/// [`change`], answering the prompt as it then is.
async fn changed<T: Send + 'static>(
    svc: Arc<Service>,
    prompt: Learnable,
    edit: impl FnOnce(&mut Learned, Timestamp) -> jatayu_core::Result<T> + Send + 'static,
) -> CommandResult<LearnedView> {
    let vault = svc.require()?;
    change(&svc, &vault, prompt, edit).await?;
    fresh(&svc, prompt).await
}

async fn learned(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<Vec<LearnedView>> {
    let now = svc.now();
    svc.on_vault(move |vault| Learnable::ALL.into_iter().map(|p| view(vault, p, now)).collect())
        .await
}

async fn switch_learning(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SwitchLearning,
) -> CommandResult<LearnedView> {
    let on = args.on;
    changed(svc, args.prompt, move |l, _| {
        l.off = !on;
        Ok(())
    })
    .await
}

async fn save_own_line(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveOwnLine,
) -> CommandResult<LearnedView> {
    let SaveOwnLine { prompt, id, text } = args;
    changed(svc, prompt, move |l, now| match id {
        Some(id) => l.change_own(id, &text, now),
        None => l.add_own(&text, now).map(|_| ()),
    })
    .await
}

async fn remove_own_line(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: LineRef,
) -> CommandResult<LearnedView> {
    let id = args.id;
    changed(svc, args.prompt, move |l, _| l.remove_own(id)).await
}

async fn change_lesson(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ChangeLesson,
) -> CommandResult<LearnedView> {
    let ChangeLesson { prompt, id, text } = args;
    changed(svc, prompt, move |l, now| l.change_line(id, &text, now)).await
}

async fn strike_lesson(svc: Arc<Service>, _ctx: Ctx, args: LineRef) -> CommandResult<LearnedView> {
    let id = args.id;
    changed(svc, args.prompt, move |l, now| l.strike(id, now)).await
}

async fn unstrike_lesson(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: LineRef,
) -> CommandResult<LearnedView> {
    let id = args.id;
    changed(svc, args.prompt, move |l, now| l.unstrike(id, now)).await
}

async fn undo_lesson(svc: Arc<Service>, _ctx: Ctx, args: UndoLesson) -> CommandResult<LearnedView> {
    let UndoLesson { prompt, version, change } = args;
    changed(svc, prompt, move |l, now| l.undo(version, change, now)).await
}

async fn forget_learned(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: PromptRef,
) -> CommandResult<LearnedView> {
    let vault = svc.require()?;
    let prompt = args.prompt;
    let now = svc.now();
    keeping_replies_true(&svc, &vault, prompt, move |vault| vault.forget_learned(prompt, now))
        .await?;
    fresh(&svc, prompt).await
}

async fn learn_now(svc: Arc<Service>, _ctx: Ctx, args: PromptRef) -> CommandResult<LearnedView> {
    crate::learning::learn_now(&svc, args.prompt).await?;
    fresh(&svc, args.prompt).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "learned", scope: Agent, effect: Read,
        args: Nothing, returns: "LearnedView[]", signature: &[],
        run: learned,
    },
    command! {
        name: "switch_learning", scope: Agent, effect: Write,
        change: Learned / Updated,
        records: Says("Turned learning on or off"),
        args: SwitchLearning, returns: "LearnedView",
        signature: &[("prompt", "Learnable", true), ("on", "boolean", true)],
        run: switch_learning,
    },
    command! {
        name: "save_own_line", scope: Agent, effect: Write,
        change: Learned / Updated,
        args: SaveOwnLine, returns: "LearnedView",
        signature: &[
            ("prompt", "Learnable", true),
            ("id", "LessonId | null", false),
            ("text", "string", true),
        ],
        run: save_own_line,
    },
    command! {
        name: "remove_own_line", scope: Agent, effect: Write,
        change: Learned / Updated,
        records: Says("Removed a line you wrote for Jatayu to follow"),
        args: LineRef, returns: "LearnedView",
        signature: &[("prompt", "Learnable", true), ("id", "LessonId", true)],
        run: remove_own_line,
    },
    command! {
        name: "change_lesson", scope: Agent, effect: Write,
        change: Learned / Updated,
        args: ChangeLesson, returns: "LearnedView",
        signature: &[
            ("prompt", "Learnable", true),
            ("id", "LessonId", true),
            ("text", "string", true),
        ],
        run: change_lesson,
    },
    command! {
        name: "strike_lesson", scope: Agent, effect: Write,
        change: Learned / Updated,
        args: LineRef, returns: "LearnedView",
        signature: &[("prompt", "Learnable", true), ("id", "LessonId", true)],
        run: strike_lesson,
    },
    command! {
        name: "unstrike_lesson", scope: Agent, effect: Write,
        change: Learned / Updated,
        args: LineRef, returns: "LearnedView",
        signature: &[("prompt", "Learnable", true), ("id", "LessonId", true)],
        run: unstrike_lesson,
    },
    command! {
        name: "undo_lesson", scope: Agent, effect: Write,
        change: Learned / Updated,
        records: Says("Undid something Jatayu learned"),
        args: UndoLesson, returns: "LearnedView",
        signature: &[
            ("prompt", "Learnable", true),
            ("version", "number", true),
            ("change", "number | null", false),
        ],
        run: undo_lesson,
    },
    command! {
        name: "forget_learned", scope: Agent, effect: Write,
        change: Learned / Updated,
        records: Says("Cleared what Jatayu had learned"),
        args: PromptRef, returns: "LearnedView",
        signature: &[("prompt", "Learnable", true)],
        run: forget_learned,
    },
    command! {
        name: "learn_now", scope: Agent, effect: Write,
        change: Learned / Updated,
        args: PromptRef, returns: "LearnedView",
        signature: &[("prompt", "Learnable", true)],
        run: learn_now,
    },
];
