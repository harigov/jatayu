//! Going to a place on this computer by name, done: the windows, the screen,
//! the mouse and the keyboard, as [`jatayu_core::going`]'s guide asks for
//! them, and what is known of each application, which is kept here and
//! nowhere else. `docs/plans/going-places.md` has the whole design.
//!
//! The service asks ([`jatayu_service::desk::places::Ask`]) and has asked the
//! person first. What is held to here whatever is asked: nothing is done in a
//! window but the one that was meant, nothing of Jatayu's own is gone to or
//! pressed, nothing is typed into a field for a secret, and it stops when the
//! person takes the mouse back.

mod changed;
mod world;

// Supplies `word`, what the window system's teller of windows answers to.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(not(target_os = "linux"))]
mod other;
#[cfg(not(target_os = "linux"))]
use other as platform;

use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use jatayu_core::going::{self, AppMap, Guide, Looked, Went, World, names};
use jatayu_focus::senses::{self, Open, Senses};
use jatayu_models::reading;
use jatayu_service::desk::places::{Answer, Ask, View};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::screen::Screen;

/// What is known of each application, on this computer.
const FILE: &str = "places.json";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    apps: Vec<AppMap>,
}

/// Where this computer has been gone about in, and the way there. One for the
/// app's life, whoever's assistant asks: there is one person in front of it.
#[derive(Default)]
struct Trip {
    guide: Guide,
    kept: Option<Kept>,
    memory: world::Memory,
}

static TRIP: LazyLock<Arc<tokio::sync::Mutex<Trip>>> = LazyLock::new(Arc::default);

/// Whether this computer can be gone about by name, beyond its having a screen
/// to see and a mouse to use.
pub(crate) fn here() -> bool {
    senses::here()
}

/// The system this is, as people and the web name it.
pub(crate) fn system() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        _ => "Linux",
    }
}

/// Ask what tells of this desktop something, on a thread that may wait.
async fn sense<T: Send + 'static>(
    ask: impl FnOnce(&mut dyn Senses) -> jatayu_focus::Result<T> + Send + 'static,
) -> Result<T, String> {
    static SENSES: Mutex<Option<Box<dyn Senses>>> = Mutex::new(None);
    crate::desk::off_thread(move || {
        let mut senses = SENSES.lock().unwrap_or_else(|e| e.into_inner());
        let senses = senses.get_or_insert_with(|| senses::senses(platform::word));
        ask(&mut **senses).map_err(|e| e.to_string())
    })
    .await
}

/// How long is waited for that where it is only asked in passing.
const TOLD_WITHIN: Duration = Duration::from_millis(1500);

/// The window in front, unless it is one of Jatayu's own. An error where this
/// desktop does not tell.
pub(crate) async fn in_front() -> Result<Option<Open>, String> {
    if !here() {
        return Err("This desktop doesn\u{2019}t tell which window is in front.".into());
    }
    let windows = tokio::time::timeout(TOLD_WITHIN, sense(|s| s.windows())).await;
    let windows = windows.map_err(|_| "This desktop took too long to tell.".to_string())??;
    Ok(windows.into_iter().find(|w| w.front))
}

/// Do what was asked. On a task of its own, as [`Screen::act`] is and for the
/// same reason: what stops it is [`Screen::stop`], between one thing and the
/// next.
pub(crate) async fn answer(screen: Screen, ask: Ask) -> Result<Answer, String> {
    let doing = tauri::async_runtime::spawn(async move { answered(screen, ask).await });
    doing.await.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "going to a place did not finish");
        Err("That didn\u{2019}t finish.".to_string())
    })
}

async fn answered(screen: Screen, ask: Ask) -> Result<Answer, String> {
    let mut trip = TRIP.lock().await;
    let Trip { guide, kept, memory } = &mut *trip;
    let apps = &mut kept.get_or_insert_with(|| crate::machine_config::load(FILE)).apps;
    let before = apps.clone();
    let result = match ask {
        Ask::Go { going } => {
            let mut world = world::Here::new(screen.hold().await, memory);
            guide.go(&mut world, apps, &going).await.map(|went| Answer::Went { went })
        }
        Ask::Standing => {
            let mut world = world::Here::new(screen.hold().await, memory);
            guide.standing(&mut world, apps).await.map(|standing| Answer::Standing { standing })
        }
        Ask::Send { window } => {
            let mut world = world::Here::new(screen.hold().await, memory);
            guide.send(&mut world, apps, &window).await.map(|gone| Answer::Sent { gone })
        }
        Ask::Look { app } => {
            let mut world = world::Here::new(screen.hold().await, memory);
            look(&mut world, apps, &app).await
        }
        Ask::Learn { id, looked, claims } => learn(apps, &id, looked, claims),
        Ask::AllowKeys { id, shown } => of(apps, &id).map(|map| {
            map.allow(&shown);
            Answer::Map { map: map.clone() }
        }),
        Ask::Maps => Ok(Answer::Maps { maps: apps.clone() }),
        Ask::Forget { id } => {
            apps.retain(|map| map.id != id);
            Ok(Answer::Done)
        }
        Ask::Windows => sense(|s| s.windows()).await.map(|open| {
            let mut apps: Vec<String> = Vec::new();
            for window in open {
                if !apps.contains(&window.name) {
                    apps.push(window.name);
                }
            }
            Answer::Open { apps, reads: reading::is_here() }
        }),
    };
    // Also when it went wrong: a shortcut that did nothing is not tried again.
    if *apps != before
        && let Err(e) = crate::machine_config::save(FILE, &Kept { apps: apps.clone() })
    {
        tracing::warn!(error = %e, "what is known of applications could not be kept");
    }
    result
}

fn of<'a>(apps: &'a mut [AppMap], id: &str) -> Result<&'a mut AppMap, String> {
    apps.iter_mut()
        .find(|map| map.id == id)
        .ok_or_else(|| "I haven\u{2019}t been let into that application.".to_string())
}

fn learn(
    apps: &mut [AppMap],
    id: &str,
    looked: Option<Looked>,
    claims: Vec<jatayu_core::going::Claim>,
) -> Result<Answer, String> {
    let map = of(apps, id)?;
    if let Some(looked) = looked {
        map.look(looked);
    }
    for claim in claims {
        map.claim(claim, system() == "macOS");
    }
    Ok(Answer::Map { map: map.clone() })
}

/// How long a window is given to draw itself once it has come forward.
const DRAWN: Duration = Duration::from_millis(500);

/// Bring `app` forward and look at its window, having been let in.
async fn look(
    world: &mut world::Here<'_>,
    apps: &mut Vec<AppMap>,
    app: &str,
) -> Result<Answer, String> {
    // The one they used last, whichever it is: said again, a name leads to the
    // next window of it, and this is no going there.
    let windows = world.windows().await?;
    let Some(window) = windows.into_iter().find(|w| names::is_app(&w.app, app)) else {
        return Ok(Answer::Went { went: Went::NotOpen { open: Vec::new() } });
    };
    if !apps.iter().any(|map| map.id == window.app_id) {
        apps.push(AppMap::new(&window.app_id, &window.app, Timestamp::now()));
    }
    // Let in is let in, whatever becomes of the rest. The download comes before
    // the window does: they go on working while it lasts, and what is looked at
    // has to be the window they said yes to.
    reading::download().await.map_err(|e| e.message)?;
    going::bring(world, &window).await?;
    tokio::time::sleep(DRAWN).await;
    let windows = world.windows().await?;
    let window = windows.into_iter().find(|w| w.front && w.id == window.id);
    let window = window.ok_or(world::ANOTHER)?;
    let lines = world.read(&window).await?;
    let (jpeg, width, height) = world.picture()?;
    Ok(Answer::View {
        view: View {
            id: window.app_id,
            app: window.app,
            title: window.title,
            jpeg,
            width,
            height,
            size: (window.place.width, window.place.height),
            lines,
        },
    })
}

// ---- for Settings -------------------------------------------------------------

/// An application Jatayu may go about in, as Settings lists it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    id: String,
    app: String,
    since: Option<Timestamp>,
    said: Vec<String>,
}

/// What is known of each application, here.
#[tauri::command]
pub async fn going_known() -> CommandResult<Vec<Known>> {
    let mut trip = TRIP.lock().await;
    let kept = trip.kept.get_or_insert_with(|| crate::machine_config::load(FILE));
    Ok(kept
        .apps
        .iter()
        .map(|map| Known {
            id: map.id.clone(),
            app: map.app.clone(),
            since: map.since,
            said: map.said(),
        })
        .collect())
}

/// Forget an application: what is known of it, and the leave to go about in it.
#[tauri::command]
pub async fn going_forget(id: String) -> CommandResult<()> {
    let mut trip = TRIP.lock().await;
    let kept = trip.kept.get_or_insert_with(|| crate::machine_config::load(FILE));
    kept.apps.retain(|map| map.id != id);
    crate::machine_config::save(FILE, kept).map_err(|e| CommandError::new(codes::IO, e))
}
