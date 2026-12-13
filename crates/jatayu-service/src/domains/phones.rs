//! Phones and browsers that get notifications from the web app, and the
//! calls that ring them -- see [`crate::push`].
//!
//! Scoped `Agent`, as the notices are: these are how the router and the
//! assistant reach the person. Settings → Notices lists the phones; the web
//! app on a phone adds itself when its person turns notifications on, and
//! takes itself off when they turn them off there. The phone app does the
//! same with its address at Apple ([`add_app_phone`]), which the computer can
//! push to once the person has saved their own Apple key
//! ([`save_apple_push_key`]).

use std::sync::Arc;

use jatayu_core::ConversationId;
use serde::{Deserialize, Serialize};

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::events::Ring;
use crate::push::{ApplePushKey, PushPhone};
use crate::service::Service;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ListPushPhones {
    /// The push address of the browser asking, if it has one: the answer
    /// then says which of the phones is this one.
    pub mine: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushPhones {
    pub phones: Vec<PushPhone>,
    /// The id of the browser that asked, when it is among them.
    pub this: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddPushPhone {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddAppPhone {
    /// The address Apple gave the app on this phone, in hex.
    pub token: String,
    /// The app's bundle id.
    pub topic: String,
    /// Whether it is Apple's development environment that knows the address.
    #[serde(default)]
    pub sandbox: bool,
    #[serde(default)]
    pub label: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveApplePushKey {
    /// The text of the `.p8` file.
    pub key: String,
    pub key_id: String,
    pub team_id: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RemovePushPhone {
    pub id: Option<String>,
    pub endpoint: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TestPush {
    /// Only this phone; every phone when absent.
    pub id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallArgs {
    pub call: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    /// Where the call carries on: open voice mode here. `None` when it
    /// belongs to no conversation, and the open one will do.
    pub conversation: Option<ConversationId>,
}

async fn push_public_key(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<String> {
    svc.push_public_key().await
}

async fn list_push_phones(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ListPushPhones,
) -> CommandResult<PushPhones> {
    let (phones, this) = svc.list_phones(args.mine).await?;
    Ok(PushPhones { phones, this })
}

async fn add_push_phone(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AddPushPhone,
) -> CommandResult<PushPhone> {
    svc.add_phone(args.endpoint, args.p256dh, args.auth, args.label).await
}

/// The phone app registering itself. The device is the caller's, when the
/// caller is a paired device: unpaired, the phone is pushed to no more.
async fn add_app_phone(svc: Arc<Service>, ctx: Ctx, args: AddAppPhone) -> CommandResult<PushPhone> {
    let device = ctx.caller.device_id().map(str::to_string);
    svc.add_app_phone(device, args.token, args.topic, args.sandbox, args.label).await
}

async fn apple_push_key(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Option<ApplePushKey>> {
    svc.apple_push_key().await
}

/// Keep the person's own Apple key. Like the other keys of their own it is
/// kept sealed and never answered.
async fn save_apple_push_key(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveApplePushKey,
) -> CommandResult<ApplePushKey> {
    svc.save_apple_push_key(args.key, args.key_id, args.team_id).await
}

async fn clear_apple_push_key(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<()> {
    svc.clear_apple_push_key().await
}

async fn remove_push_phone(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: RemovePushPhone,
) -> CommandResult<bool> {
    svc.remove_phone(args.id, args.endpoint).await
}

async fn test_push(svc: Arc<Service>, _ctx: Ctx, args: TestPush) -> CommandResult<usize> {
    svc.test_push(args.id).await
}

async fn answer_call(svc: Arc<Service>, _ctx: Ctx, args: CallArgs) -> CommandResult<Answered> {
    Ok(Answered { conversation: svc.answer_call(&args.call)? })
}

async fn hold_call(svc: Arc<Service>, _ctx: Ctx, args: CallArgs) -> CommandResult<()> {
    svc.hold_call(&args.call);
    Ok(())
}

async fn decline_call(svc: Arc<Service>, _ctx: Ctx, args: CallArgs) -> CommandResult<()> {
    svc.decline_call(&args.call);
    Ok(())
}

/// A call's title can be about anything -- a mail, a dose -- so only a
/// caller holding every scope is told it, as the `ring` event is.
async fn ringing_calls(svc: Arc<Service>, ctx: Ctx, _args: Nothing) -> CommandResult<Vec<Ring>> {
    if !crate::ctx::Scope::All.granted_by(&ctx.scopes) {
        return Ok(Vec::new());
    }
    Ok(svc.ringing_calls())
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "push_public_key", scope: Agent, effect: Write,
        args: Nothing, returns: "string", signature: &[],
        run: push_public_key,
    },
    command! {
        name: "list_push_phones", scope: Agent, effect: Read,
        args: ListPushPhones, returns: "PushPhones",
        signature: &[("mine", "string", false)],
        run: list_push_phones,
    },
    command! {
        name: "add_push_phone", scope: Agent, effect: Write,
        change: Notice / Updated,
        args: AddPushPhone, returns: "PushPhone",
        signature: &[
            ("endpoint", "string", true),
            ("p256dh", "string", true),
            ("auth", "string", true),
            ("label", "string", false),
        ],
        run: add_push_phone,
    },
    command! {
        name: "add_app_phone", scope: Agent, effect: Write,
        change: Notice / Updated,
        args: AddAppPhone, returns: "PushPhone",
        signature: &[
            ("token", "string", true),
            ("topic", "string", true),
            ("sandbox", "boolean", false),
            ("label", "string", false),
        ],
        run: add_app_phone,
    },
    command! {
        name: "apple_push_key", scope: Agent, effect: Read,
        args: Nothing, returns: "ApplePushKey | null", signature: &[],
        run: apple_push_key,
    },
    command! {
        name: "save_apple_push_key", scope: Agent, effect: Write,
        change: Notice / Updated,
        sensitive: true,
        args: SaveApplePushKey, returns: "ApplePushKey",
        signature: &[
            ("key", "string", true),
            ("keyId", "string", true),
            ("teamId", "string", true),
        ],
        run: save_apple_push_key,
    },
    command! {
        name: "clear_apple_push_key", scope: Agent, effect: Destructive,
        change: Notice / Updated,
        sensitive: true,
        args: Nothing, returns: "void", signature: &[],
        run: clear_apple_push_key,
    },
    command! {
        name: "remove_push_phone", scope: Agent, effect: Write,
        change: Notice / Updated,
        args: RemovePushPhone, returns: "boolean",
        signature: &[("id", "string", false), ("endpoint", "string", false)],
        run: remove_push_phone,
    },
    command! {
        name: "test_push", scope: Agent, effect: Write,
        args: TestPush, returns: "number",
        signature: &[("id", "string", false)],
        run: test_push,
    },
    command! {
        name: "answer_call", scope: Agent, effect: Write,
        args: CallArgs, returns: "AnsweredCall",
        signature: &[("call", "string", true)],
        run: answer_call,
    },
    command! {
        name: "hold_call", scope: Agent, effect: Write,
        args: CallArgs, returns: "void",
        signature: &[("call", "string", true)],
        run: hold_call,
    },
    command! {
        name: "decline_call", scope: Agent, effect: Write,
        args: CallArgs, returns: "void",
        signature: &[("call", "string", true)],
        run: decline_call,
    },
    command! {
        name: "ringing_calls", scope: Agent, effect: Read,
        args: Nothing, returns: "Ring[]", signature: &[],
        run: ringing_calls,
    },
];
