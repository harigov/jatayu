//! Asking the phone for its contacts, and the vault to take them: the commands
//! the settings page uses, and the sync's step for them. The rules are in
//! [`super::contacts`].

use jatayu_phone::{ContactsAccess, PhoneExt};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jiff::Timestamp;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::contacts::{CHUNK, PhoneContactsStatus, digest};
use super::native::{NATIVE_LIMIT, ask, native_error};
use super::platform;
use super::sync::{self, Holder, Shell};

/// Why it was turned off when the vault has nowhere to put them.
const NO_SHELF: &str = "There’s no Contacts shelf in your Library, so this was turned off";

/// Whether this phone's contacts are sent, and whether they may be read. Asks
/// the person nothing.
#[tauri::command]
pub async fn phone_contacts(app: AppHandle) -> CommandResult<PhoneContactsStatus> {
    let access = access(&app).await?;
    adopt_pairing(&app).await;
    Ok(status(&app, access))
}

/// Show the system's question about contacts, when it was not answered yet.
/// A refusal is an answer: `access` says it.
#[tauri::command]
pub async fn phone_contacts_allow(app: AppHandle) -> CommandResult<PhoneContactsStatus> {
    let access = ask(&app, None, |app| async move { app.phone().contacts_allow().await })
        .await
        .map_err(native_error)?;
    adopt_pairing(&app).await;
    Ok(status(&app, access))
}

/// Turn sending the contacts on, and send them now; or off, and with `remove`
/// take back the cards nobody has touched first. Contacts that did not go are
/// in the answer's `lastError`, and the next sync tries again. Cards that
/// could not be removed leave it on, so the person can ask again.
///
/// Under the sync lock, so a sync beside this never sends the contacts that
/// are being taken back.
#[tauri::command]
pub async fn phone_contacts_keep(
    app: AppHandle,
    on: bool,
    remove: bool,
) -> CommandResult<PhoneContactsStatus> {
    let access = access(&app).await?;
    let shell = app.state::<Shell>();
    let holder = sync::holder(&app);
    let _not_beside_a_sync = shell.hold_sync().await;
    if on {
        let Some(server) = holder.id() else { return Err(sync::no_vault()) };
        if !readable(access) {
            return Err(CommandError::new(codes::FORBIDDEN, platform::CONTACTS_NOT_ALLOWED));
        }
        // Before the switch: a new pairing turns it off.
        sync::adopt(&app, &shell, &holder, &server).await;
        shell.change(|c| {
            c.contacts.on = true;
            // Sent again from here: removed cards come back.
            c.contacts.sent = None;
            c.contacts.last.error.clear();
        })?;
        step(&app, &shell, &holder, None).await;
    } else {
        if remove {
            let Some(server) = holder.id() else { return Err(sync::no_vault()) };
            sync::adopt(&app, &shell, &holder, &server).await;
            holder.call("remove_phone_contacts", json!({})).await?;
        }
        shell.change(|c| {
            c.contacts.on = false;
            c.contacts.last.error.clear();
            if remove {
                c.contacts.sent = None;
                c.contacts.count = 0;
            }
        })?;
    }
    super::background::reschedule(&app).await;
    Ok(status(&app, access))
}

/// Start over for a computer newly paired with, so that the switch and count of
/// the one before are not shown for it. Not beside a sync, which does this
/// itself.
async fn adopt_pairing(app: &AppHandle) {
    let holder = sync::holder(app);
    let Some(server) = holder.id() else { return };
    let shell = app.state::<Shell>();
    let Some(_not_beside_a_sync) = shell.try_hold_sync() else { return };
    sync::adopt(app, &shell, &holder, &server).await;
}

/// The sync's step for contacts, when they are on: send them if any changed,
/// and keep what became of it. Whether nothing failed. `deadline` stops
/// between one call and the next, and what was not finished is sent again.
pub(super) async fn step(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    deadline: Option<tokio::time::Instant>,
) -> bool {
    if !shell.snapshot().contacts.on {
        return true;
    }
    let result = match send(app, shell, holder, deadline).await {
        Ok(Sent::Whole) => Ok(()),
        // Neither worked nor failed: the page keeps saying what it said.
        Ok(Sent::OutOfTime) => return true,
        Err(error) => Err(error),
    };
    let went = result.is_ok();
    if let Err(error) = &result {
        tracing::info!(%error, "phone: contacts were not all sent");
    }
    shell.change_quietly(|c| c.contacts.last.record(result, Timestamp::now()));
    went
}

/// How far [`send`] got without failing.
enum Sent {
    /// The vault has them as the phone does.
    Whole,
    OutOfTime,
}

async fn send(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    deadline: Option<tokio::time::Instant>,
) -> Result<Sent, String> {
    let access = ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().contacts().await })
        .await
        .map_err(|e| e.to_string())?;
    if !readable(access) {
        return Err(platform::CONTACTS_NOT_ALLOWED.to_string());
    }
    // An iPhone may refuse this while locked: said on the page like any other
    // failure, and read again by the next sync.
    let read = ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().contacts_read().await })
        .await
        .map_err(|e| e.to_string())?;
    if read.is_empty() {
        return Ok(Sent::Whole);
    }
    let had = shell.snapshot().contacts;
    // The same as last time: an empty call says whether the vault still has
    // them, since another phone may have taken the cards away.
    if had.to_send(&read).is_none() && record(shell, holder, &[]).await? == had.cleared {
        return Ok(Sent::Whole);
    }
    let mut cleared = None;
    for chunk in read.chunks(CHUNK) {
        if deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline) {
            return Ok(Sent::OutOfTime);
        }
        let said = record(shell, holder, chunk).await?;
        cleared.get_or_insert(said);
    }
    let cleared = cleared.unwrap_or_default();
    shell.change_quietly(|c| c.contacts.took(digest(&read), read.len(), cleared));
    Ok(Sent::Whole)
}

/// One `record_phone_contacts` call. Answers how many times the vault has had
/// cards taken away; turns contacts off when it has nowhere to put them.
async fn record(shell: &Shell, holder: &Holder, contacts: &[Value]) -> Result<u32, String> {
    match holder.call("record_phone_contacts", json!({ "contacts": contacts })).await {
        Ok(report) => Ok(cleared_in(&report)),
        Err(e) if e.code == codes::NOT_FOUND => {
            shell.change_quietly(|c| c.contacts.on = false);
            Err(NO_SHELF.to_string())
        }
        Err(e) => Err(holder.said(&e)),
    }
}

/// `cleared` in a `PhoneContactsReport`.
fn cleared_in(report: &Value) -> u32 {
    report["cleared"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or_default()
}

async fn access(app: &AppHandle) -> CommandResult<ContactsAccess> {
    ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().contacts().await })
        .await
        .map_err(native_error)
}

/// Some or all of them: an iPhone may give only the people chosen.
fn readable(access: ContactsAccess) -> bool {
    matches!(access, ContactsAccess::Granted | ContactsAccess::Limited)
}

fn status(app: &AppHandle, access: ContactsAccess) -> PhoneContactsStatus {
    let access = match access {
        ContactsAccess::Granted => "granted",
        ContactsAccess::Limited => "limited",
        ContactsAccess::Ask => "ask",
        ContactsAccess::Denied => "denied",
    };
    PhoneContactsStatus::new(access, &app.state::<Shell>().snapshot().contacts)
}
