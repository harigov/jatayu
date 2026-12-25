//! Asking the phone for its calendars, and the vault to take them: the
//! commands the calendar pages use, and the sync's step for the calendars
//! that were chosen. The rules are in [`super::calendars`].

use jatayu_phone::{CALENDARS, CalendarAccess, CalendarKind, DeviceCalendars, PhoneExt};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::phonecal::THIS_PHONE;
use jiff::{Timestamp, Zoned};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::calendars::{self, CalendarsStatus, Chosen, OnPhone};
use super::native::{NATIVE_LIMIT, ask, native_error};
use super::sync::{self, Holder, Shell};

/// Why no calendar can be read, for the sync's last error and a refusal.
const NOT_ALLOWED: &str = "Jatayu isn’t allowed to read this iPhone’s calendars. Allow it in the \
     iPhone’s Settings, under Apps, Jatayu";

/// This phone's calendars, and which were chosen. Asks the person nothing.
#[tauri::command]
pub async fn phone_calendars(app: AppHandle) -> CommandResult<CalendarsStatus> {
    if !CALENDARS {
        return Ok(CalendarsStatus::unavailable());
    }
    let there = ask(&app, Some(NATIVE_LIMIT), |app| async move { app.phone().calendars().await })
        .await
        .map_err(native_error)?;
    agree(&app).await;
    Ok(status(&app, there))
}

/// Show the system's question about calendars, when it was not answered yet.
/// A refusal is an answer: `access` says it.
#[tauri::command]
pub async fn phone_calendars_allow(app: AppHandle) -> CommandResult<CalendarsStatus> {
    let there = ask(&app, None, |app| async move { app.phone().calendars_allow().await })
        .await
        .map_err(native_error)?;
    agree(&app).await;
    Ok(status(&app, there))
}

/// Read the calendars `ids` and no others from now on, and send what is on
/// them. Refused when the vault cannot be told; a calendar chosen but not
/// sent is in the answer's `lastError`, and the next sync tries again.
///
/// Under the sync lock, as binding a Health source is: a sync beside this
/// would send the calendars as they were chosen before.
#[tauri::command]
pub async fn phone_calendars_choose(
    app: AppHandle,
    ids: Vec<String>,
) -> CommandResult<CalendarsStatus> {
    let holder = sync::holder(&app);
    let Some(server) = holder.id() else { return Err(sync::no_vault()) };
    let there = ask(&app, Some(NATIVE_LIMIT), |app| async move { app.phone().calendars().await })
        .await
        .map_err(native_error)?;
    if there.access != CalendarAccess::Granted {
        return Err(CommandError::new(codes::FORBIDDEN, NOT_ALLOWED));
    }
    let shell = app.state::<Shell>();
    let _not_beside_a_sync = shell.hold_sync().await;
    sync::adopt(&app, &shell, &holder, &server).await;
    let on_phone = on_phone(&there);
    let chosen = calendars::choose(&shell.snapshot().calendars.chosen, &on_phone, &ids);
    let named: Vec<Value> = chosen.iter().map(|c| named(c, &chosen, &on_phone)).collect();
    holder.call("choose_phone_calendars", json!({ "calendars": named })).await?;
    shell.change(|c| {
        c.calendars.chosen = chosen;
        c.calendars.last.error.clear();
    })?;
    step(&app, &shell, &holder, None).await;
    super::background::reschedule(&app).await;
    Ok(status(&app, there))
}

/// `one` as `choose_phone_calendars` takes it: by the vault's id for it.
fn named(one: &Chosen, chosen: &[Chosen], on_phone: &[OnPhone]) -> Value {
    let color = calendars::find(one, chosen, on_phone).map_or("", |c| c.color.as_str());
    json!({
        "remoteId": one.remote_id,
        "name": one.name,
        "color": color,
        "account": one.account,
    })
}

/// The sync's step for calendars, when any was chosen: send those whose
/// events changed, and keep what became of it. Whether nothing failed.
/// `deadline` stops between one calendar and the next.
pub(super) async fn step(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    deadline: Option<tokio::time::Instant>,
) -> bool {
    if shell.snapshot().calendars.chosen.is_empty() {
        return true;
    }
    let result = send(app, shell, holder, deadline).await;
    let went = result.is_ok();
    if let Err(error) = &result {
        tracing::info!(%error, "phone: calendars were not all sent");
    }
    shell.change_quietly(|c| c.calendars.last.record(result, Timestamp::now()));
    went
}

async fn send(
    app: &AppHandle,
    shell: &Shell,
    holder: &Holder,
    deadline: Option<tokio::time::Instant>,
) -> Result<(), String> {
    let there = ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().calendars().await })
        .await
        .map_err(|e| e.to_string())?;
    if there.access != CalendarAccess::Granted {
        return Err(NOT_ALLOWED.to_string());
    }
    let on_phone = on_phone(&there);
    let (from, to) = calendars::window(Zoned::now().date());
    let chosen = shell.snapshot().calendars.chosen;
    // One calendar's trouble is said, and does not keep the rest from going.
    let mut trouble = None;
    for one in &chosen {
        if deadline.is_some_and(|deadline| tokio::time::Instant::now() >= deadline) {
            break;
        }
        let Some(now) = calendars::find(one, &chosen, &on_phone) else {
            // Its account may only be signed out of. What the vault has stays.
            trouble.get_or_insert_with(|| {
                format!(
                    "“{}” isn’t on this iPhone any more, so its events stay as they were. To \
                     remove them, unsubscribe from it under Calendars",
                    one.name
                )
            });
            continue;
        };
        let id = now.id.clone();
        let read = ask(app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().calendar_events(&id, from, to).await
        });
        let events = match read.await {
            Ok(events) => events,
            Err(e) => {
                trouble.get_or_insert_with(|| e.to_string());
                continue;
            }
        };
        let digest = calendars::digest(&events);
        if digest != one.sent {
            let args = json!({ "remoteId": one.remote_id, "events": events });
            match holder.call("record_phone_events", args).await {
                Ok(_) => {}
                // Unsubscribed from, here or on another device.
                Err(e) if e.code == codes::NOT_FOUND => {
                    shell.change_quietly(|c| c.calendars.drop(&one.remote_id));
                    continue;
                }
                // This calendar alone: the rest may still go.
                Err(e)
                    if matches!(
                        e.code.as_str(),
                        codes::INVALID | codes::TOO_LARGE | codes::SERDE
                    ) =>
                {
                    trouble.get_or_insert_with(|| holder.said(&e));
                    continue;
                }
                // The vault itself: the next calendar would meet the same.
                Err(e) => return Err(holder.said(&e)),
            }
        } else if now.id == one.id {
            continue;
        }
        shell.change_quietly(|c| c.calendars.sent(&one.remote_id, &now.id, digest));
    }
    trouble.map_or(Ok(()), Err)
}

/// Make what is chosen here agree with what the vault holds. Quiet when the
/// vault cannot be asked, and not beside a sync, which may be about to file
/// what it sent.
async fn agree(app: &AppHandle) {
    let holder = sync::holder(app);
    let Some(server) = holder.id() else { return };
    let shell = app.state::<Shell>();
    let Some(_not_beside_a_sync) = shell.try_hold_sync() else { return };
    let held = match holder.call("list_calendars", json!({})).await {
        Ok(held) => held,
        Err(e) => {
            tracing::debug!(code = %e.code, "phone: the vault's calendars were not listed");
            return;
        }
    };
    sync::adopt(app, &shell, &holder, &server).await;
    let device = if holder.here() { THIS_PHONE } else { &server };
    let before = shell.snapshot().calendars.chosen;
    let after = calendars::agree(&before, &held, device);
    if after != before {
        shell.change_quietly(|c| c.calendars.chosen = after);
    }
}

fn on_phone(there: &DeviceCalendars) -> Vec<OnPhone> {
    there
        .calendars
        .iter()
        .map(|c| OnPhone {
            id: c.id.clone(),
            name: c.name.clone(),
            color: c.color.clone(),
            account: c.account.clone(),
            kind: match c.kind {
                CalendarKind::Own => "own",
                CalendarKind::Subscribed => "subscribed",
                CalendarKind::Birthdays => "birthdays",
            },
        })
        .collect()
}

fn status(app: &AppHandle, there: DeviceCalendars) -> CalendarsStatus {
    let access = match there.access {
        CalendarAccess::Granted => "granted",
        CalendarAccess::Ask => "ask",
        CalendarAccess::Denied => "denied",
    };
    let config = app.state::<Shell>().snapshot().calendars;
    CalendarsStatus::new(access, on_phone(&there), &config)
}
