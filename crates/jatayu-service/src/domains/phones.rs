//! Phones and browsers that get notifications from the web app, and the
//! calls that ring them -- see [`crate::push`].
//!
//! Scoped `Agent`, as the notices are: these are how the router and the
//! assistant reach the person. Settings → Notifications lists the phones; the web
//! app on a phone adds itself when its person turns notifications on, and
//! takes itself off when they turn them off there. The phone app does the
//! same with its address at Apple or Google ([`add_app_phone`]), which the
//! computer can push to through the relay, or -- for an iPhone -- once the
//! person has saved their own Apple key ([`save_apple_push_key`]).

use std::sync::Arc;

use jatayu_core::ConversationId;
use jatayu_core::activity::SecurityEvent;
use serde::{Deserialize, Serialize};

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::Ring;
use crate::push::{
    AppPhone, AppPlatform, ApplePushKey, HeldReminder, Preview, PushPhone, RelayKeys,
};
use crate::reminders::PhoneReminder;
use crate::service::{Service, blocking};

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
    /// `"ios"` (the default) or `"android"`.
    #[serde(default)]
    pub platform: Option<String>,
    /// The address Apple gave the app in hex, or the FCM registration token.
    pub token: String,
    /// The app's bundle id, or its Android package name.
    pub topic: String,
    /// Whether it is Apple's development environment that knows the address.
    #[serde(default)]
    pub sandbox: bool,
    #[serde(default)]
    pub label: String,
    /// How much of a notification the phone shows.
    #[serde(default)]
    pub preview: Preview,
    /// The relay's pass, and the phone's key and secret to seal for it with:
    /// all three, or none. An Android phone requires them.
    #[serde(default)]
    pub pass: Option<String>,
    #[serde(default)]
    pub voip_pass: Option<String>,
    #[serde(default)]
    pub p256dh: Option<String>,
    #[serde(default)]
    pub auth: Option<String>,
    /// The APNs VoIP token, hex, iOS only.
    #[serde(default)]
    pub voip: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPushPreview {
    pub id: String,
    pub preview: Preview,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldPhoneReminders {
    /// The phone app's address at Apple.
    pub endpoint: String,
    /// Every reminder it has scheduled; none when it shows none by itself.
    pub held: Vec<HeldReminder>,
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

/// The phones listed now, to tell one that is new from one saying itself
/// again, which every phone does each time it is opened.
async fn listed(svc: &Arc<Service>) -> Option<Vec<PushPhone>> {
    svc.list_phones(None).await.ok().map(|(phones, _)| phones)
}

fn note_added(svc: &Service, ctx: &Ctx, before: Option<Vec<PushPhone>>, phone: &PushPhone) {
    if before.is_some_and(|before| before.iter().all(|p| p.id != phone.id)) {
        crate::activity::note_security(svc, ctx, SecurityEvent::PhoneAdded, &phone.label, true);
    }
}

async fn add_push_phone(
    svc: Arc<Service>,
    ctx: Ctx,
    args: AddPushPhone,
) -> CommandResult<PushPhone> {
    let before = listed(&svc).await;
    let phone = svc.add_phone(args.endpoint, args.p256dh, args.auth, args.label).await?;
    note_added(&svc, &ctx, before, &phone);
    Ok(phone)
}

/// The phone app registering itself. The device is the caller's, when the
/// caller is a paired device: unpaired, the phone is pushed to no more.
async fn add_app_phone(svc: Arc<Service>, ctx: Ctx, args: AddAppPhone) -> CommandResult<PushPhone> {
    let AddAppPhone {
        platform,
        token,
        topic,
        sandbox,
        label,
        preview,
        pass,
        voip_pass,
        p256dh,
        auth,
        voip,
    } = args;
    let platform = match platform {
        None => AppPlatform::Apple,
        Some(name) => match name.trim().to_ascii_lowercase().as_str() {
            "ios" => AppPlatform::Apple,
            "android" => AppPlatform::Google,
            other => {
                return Err(CommandError::new(
                    codes::INVALID,
                    format!("Unknown phone platform: {other}."),
                ));
            }
        },
    };
    let device = ctx.caller.device_id().map(str::to_string);
    let relay = match (pass, p256dh, auth) {
        (Some(pass), Some(p256dh), Some(auth)) => Some(RelayKeys { pass, voip_pass, p256dh, auth }),
        _ => None,
    };
    let app = AppPhone { platform, token, topic, sandbox, label, preview, relay, voip };
    let before = listed(&svc).await;
    let phone = svc.add_app_phone(device, app).await?;
    note_added(&svc, &ctx, before, &phone);
    Ok(phone)
}

async fn set_push_preview(svc: Arc<Service>, _ctx: Ctx, args: SetPushPreview) -> CommandResult<()> {
    svc.set_push_preview(args.id, args.preview).await
}

/// What is coming up, for the phone app to show by itself. Tasks, events and
/// doses only to a caller that may read them.
async fn phone_reminders(
    svc: Arc<Service>,
    ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<PhoneReminder>> {
    use crate::ctx::Scope;
    let may = crate::reminders::MayHear {
        tasks: ctx.holds(Scope::Tasks),
        calendars: ctx.holds(Scope::Calendars),
        health: ctx.holds(Scope::Health),
    };
    let vault = svc.require()?;
    let service = svc.clone();
    blocking(move || Ok(crate::reminders::for_phone(&service, &vault, may)?)).await
}

async fn hold_phone_reminders(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: HoldPhoneReminders,
) -> CommandResult<bool> {
    svc.hold_phone_reminders(args.endpoint, args.held).await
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
    ctx: Ctx,
    args: RemovePushPhone,
) -> CommandResult<bool> {
    // Read first: afterwards it has no name.
    let before = listed(&svc).await.unwrap_or_default();
    let removed = svc.remove_phone(args.id, args.endpoint).await?;
    if removed {
        let after = listed(&svc).await.unwrap_or_default();
        for gone in before.iter().filter(|p| after.iter().all(|a| a.id != p.id)) {
            crate::activity::note_security(
                &svc,
                &ctx,
                SecurityEvent::PhoneRemoved,
                &gone.label,
                true,
            );
        }
    }
    Ok(removed)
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
        // Pushes to the person's phones: the signing key is made the first time it
        // is asked for, and a test push only sends. Nothing anybody draws changes;
        // Settings asks `list_push_phones`.
        unannounced: true,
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
            ("platform", "string", false),
            ("token", "string", true),
            ("topic", "string", true),
            ("sandbox", "boolean", false),
            ("label", "string", false),
            ("preview", "PushPreview", false),
            ("pass", "string", false),
            ("voipPass", "string", false),
            ("p256dh", "string", false),
            ("auth", "string", false),
            ("voip", "string", false),
        ],
        run: add_app_phone,
    },
    command! {
        name: "set_push_preview", scope: Agent, effect: Write,
        change: Notice / Updated,
        args: SetPushPreview, returns: "void",
        signature: &[("id", "string", true), ("preview", "PushPreview", true)],
        run: set_push_preview,
    },
    command! {
        name: "phone_reminders", scope: Agent, effect: Read,
        args: Nothing, returns: "PhoneReminder[]", signature: &[],
        run: phone_reminders,
    },
    command! {
        name: "hold_phone_reminders", scope: Agent, effect: Write,
        // Which reminders a phone shows by itself, as it says each time it is
        // opened: only a push asks.
        unannounced: true,
        args: HoldPhoneReminders, returns: "boolean",
        signature: &[("endpoint", "string", true), ("held", "HeldReminder[]", true)],
        run: hold_phone_reminders,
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
        records: Says("Removed the Apple notification key"),
        args: Nothing, returns: "void", signature: &[],
        run: clear_apple_push_key,
    },
    command! {
        name: "remove_push_phone", scope: Agent, effect: Write,
        change: Notice / Updated,
        unrecorded: "it is a security row",
        args: RemovePushPhone, returns: "boolean",
        signature: &[("id", "string", false), ("endpoint", "string", false)],
        run: remove_push_phone,
    },
    command! {
        name: "test_push", scope: Agent, effect: Write,
        // A test push only sends: see `push_public_key`.
        unannounced: true,
        args: TestPush, returns: "number",
        signature: &[("id", "string", false)],
        run: test_push,
    },
    command! {
        name: "answer_call", scope: Agent, effect: Write,
        // A ringing call is this process's memory: answering or declining it ends
        // the ring, which every open app is told by its own `ring` event rather than
        // a change. See `crate::push::calls`.
        unannounced: true,
        args: CallArgs, returns: "AnsweredCall",
        signature: &[("call", "string", true)],
        run: answer_call,
    },
    command! {
        name: "hold_call", scope: Agent, effect: Write,
        // As `answer_call`: the ring is this process's memory.
        unannounced: true,
        args: CallArgs, returns: "void",
        signature: &[("call", "string", true)],
        run: hold_call,
    },
    command! {
        name: "decline_call", scope: Agent, effect: Write,
        // As `answer_call`: the ring is this process's memory.
        unannounced: true,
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
