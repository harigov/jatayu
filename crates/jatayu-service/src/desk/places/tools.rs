//! The assistant's tools for going to a place by name: [`GO`] there, [`LEARN`]
//! an application the first time, use its [`KEYS`], [`NAME`] a place, and
//! [`SEND`] what was written there.
//!
//! What is done is the desk's; what is said of it is here. A call has been
//! judged by the time it runs: see [`super::judge`].

use std::sync::Arc;

use jatayu_core::going::{Arrived, Going, PlaceName, PlaceNames, Went, names};
use jatayu_core::{ConversationId, Vault};
use rig_agent::tool::{PortableDynamicTool, ToolExecutionError, ToolOutput};
use serde_json::{Value, json};

use super::{Answer, Ask, ODD, Offered, learn};
use crate::agent::service_tools::{Gate, ServiceTool, text_of};
use crate::browser::action::flat;
use crate::desk::Desk;
use crate::desk::screen_tools::StopIfDropped;
use crate::service::{Service, blocking};
use jatayu_assistant::tools::Effect;

pub const GO: &str = "go_to";
pub const LEARN: &str = "learn_app";
pub const KEYS: &str = "use_shortcuts";
pub const NAME: &str = "name_place";
pub const SEND: &str = "send_it";

/// What is so about each tool here: see [`ServiceTool`].
pub(crate) const SPECS: &[ServiceTool] = &[
    ServiceTool::new(GO, Effect::Write, Gate::Place, line),
    ServiceTool::new(LEARN, Effect::Write, Gate::Place, line),
    ServiceTool::new(KEYS, Effect::Write, Gate::Place, line),
    ServiceTool::new(NAME, Effect::Write, Gate::Place, line),
    ServiceTool::new(SEND, Effect::Outward, Gate::Place, line),
];

pub fn is_tool(name: &str) -> bool {
    SPECS.iter().any(|tool| tool.name == name)
}

/// Whether this answer has names in it that were read off the screen, and not
/// said by the person: a stranger may have written those.
pub(crate) fn read_off_the_screen(tool: &str, result: &Value) -> bool {
    is_tool(tool) && result.get("read").and_then(Value::as_bool) == Some(true)
}

/// The one line kept of an answer.
pub(crate) fn line(_: &str, result: &Value) -> String {
    text_of(result, "did").to_string()
}

/// The longest name there is taken to be, in characters.
const LONG: usize = 200;

/// What the tools are built from.
#[derive(Clone)]
pub struct Here {
    pub desk: Arc<dyn Desk>,
    pub service: Arc<Service>,
    pub vault: Arc<Vault>,
    pub conversation: ConversationId,
}

pub fn tools(here: &Here) -> Vec<PortableDynamicTool> {
    vec![
        go_tool(here.clone()),
        learn_tool(here.clone()),
        keys_tool(here.clone()),
        name_tool(here.clone()),
        send_tool(here.clone()),
    ]
}

/// What the preamble says of them, after what it says of the screen, or
/// nothing.
pub fn guidance(can: &crate::desk::Abilities) -> String {
    if !can.go {
        return String::new();
    }
    format!(
        " When they want to be somewhere else on this computer -- \"find Nick on Slack\", \
         \"switch to the browser workspace in Paseo\", \"go to my terminal\", \"the message \
         box\", \"next tab\", \"back\" -- call {GO} at once with their own words, before \
         anything else that opens or clicks. It only takes them there: say where they are in \
         two or three words, and type, dictate or send nothing until they ask. When it answers \
         with names, ask which one. \"Send it\", about what they wrote where they went, is \
         {SEND}. \"Call this one browser\" is {NAME}. The first time in an application, {GO} \
         says to call {LEARN}."
    )
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

fn word(arguments: &Value, key: &str) -> Option<String> {
    let text = arguments.get(key).and_then(Value::as_str)?;
    let text = flat(text, LONG);
    (!text.is_empty()).then_some(text)
}

/// Ask the desk something that moves the mouse or the keyboard, and have it
/// stop if the call is given up on.
async fn moved(here: &Here, ask: Ask) -> Result<Answer, String> {
    let guard = StopIfDropped::new(&here.desk);
    let answer = here.desk.places(ask).await;
    if answer.is_ok() {
        guard.done();
    }
    // Whatever was last seen of the screen is not what is there.
    here.service.screens.forget_seen(here.conversation);
    answer
}

pub(crate) async fn place_names(vault: &Arc<Vault>) -> Result<PlaceNames, String> {
    let vault = vault.clone();
    blocking(move || Ok(vault.place_names()?)).await.map_err(|e| e.message)
}

async fn keep_name(vault: &Arc<Vault>, name: PlaceName) -> Result<(), String> {
    let vault = vault.clone();
    blocking(move || Ok(vault.update_place_names(|names| names.call(name))?))
        .await
        .map(|_| ())
        .map_err(|e| e.message)
}

// ---- going ----------------------------------------------------------------------

/// What a [`GO`] call asks for.
pub(crate) fn asked(arguments: &Value) -> Result<Going, String> {
    let app = word(arguments, "app");
    let list = word(arguments, "of");
    if arguments.get("back").and_then(Value::as_bool) == Some(true) {
        return Ok(Going::Back);
    }
    if let Some(way) = word(arguments, "step") {
        let back = match way.as_str() {
            "next" => false,
            "previous" => true,
            _ => return Err("step is next or previous".into()),
        };
        return Ok(Going::Step { app, list, back });
    }
    if let Some(name) = word(arguments, "name") {
        let nth = arguments.get("nth").and_then(Value::as_u64);
        let nth = nth.and_then(|n| u8::try_from(n).ok()).filter(|n| *n > 0);
        return Ok(Going::Pick { app, name, list, nth });
    }
    match (app, word(arguments, "part")) {
        (app, Some(part)) => Ok(Going::Land { app, part }),
        (Some(app), None) => Ok(Going::Window { app }),
        (None, None) => Err("say where: an app, a name, a part, a step or back".into()),
    }
}

/// A place as it can be gone to: what they call it read as what that stands
/// for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum To {
    /// A page, which opens in their browser.
    Page(String),
    Place(Going),
}

pub(crate) fn stands_for(names: &PlaceNames, going: &Going) -> To {
    let (says, app) = match going {
        Going::Pick { app, name, .. } => (name, app.as_deref()),
        // "Switch to browser": an application, or what they call one of the
        // places in one.
        Going::Window { app } => (app, None),
        _ => return To::Place(going.clone()),
    };
    match names.find(says, app) {
        Some(page) if page.is_page() => To::Page(page.stands_for.clone()),
        Some(place) => To::Place(Going::Pick {
            app: place.app.clone(),
            name: place.stands_for.clone(),
            list: None,
            nth: match going {
                Going::Pick { nth, .. } => *nth,
                _ => None,
            },
        }),
        None => To::Place(going.clone()),
    }
}

/// What came of going.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Came {
    /// A page of theirs was opened, which they call this.
    Page(String),
    Went(Went),
}

/// What they said, for a place asked for by name.
fn said_name(going: &Going) -> Option<&str> {
    match going {
        Going::Pick { name, .. } => Some(name),
        Going::Window { app } => Some(app),
        _ => None,
    }
}

/// Go there, and keep what has to be known for what they say next.
pub(crate) async fn go(here: &Here, going: &Going) -> Result<Came, String> {
    if let Some(why) = here.service.state.places.take_failed(here.conversation, going) {
        return Err(why);
    }
    let says = said_name(going).unwrap_or_default().to_string();
    let going = match stands_for(&place_names(&here.vault).await?, going) {
        To::Page(address) => {
            here.desk.open_url(address).await?;
            return Ok(Came::Page(says));
        }
        To::Place(going) => going,
    };
    let Answer::Went { went } = moved(here, Ask::Go { going: going.clone() }).await? else {
        return Err(ODD.into());
    };
    let places = &here.service.state.places;
    match &went {
        Went::There { at } => {
            let offered = places.offered(here.conversation).filter(|o| o.open);
            if let (Some(offered), Some(name)) = (offered, &at.name)
                && let Some(app) = offered.app.clone()
                && offered.names.iter().any(|n| names::is(n, name))
                && !names::is(&offered.says, name)
            {
                // The answer to "which one?" is what they mean by it.
                let name = PlaceName {
                    says: offered.says,
                    app: Some(app),
                    stands_for: name.clone(),
                    since: here.service.now(),
                };
                if let Err(e) = keep_name(&here.vault, name).await {
                    tracing::info!(error = %e, "what they call a place could not be kept");
                }
            }
            places.arrived(here.conversation, at.clone());
        }
        Went::Which { app, names, same } => places.offer(
            here.conversation,
            Offered {
                says,
                app: (!app.is_empty()).then(|| app.clone()),
                names: names.clone(),
                same: *same,
                open: true,
            },
        ),
        _ => {}
    }
    Ok(Came::Went(went))
}

/// What the model is answered. `going` is what was asked for.
pub(crate) fn told(going: &Going, came: &Came) -> Value {
    let went = match came {
        Came::Page(says) => {
            return json!({
                "ok": true,
                "opened": says,
                "did": format!("opened {}", flat(says, 80)),
                "note": "Opened in their browser. Say so in a word or two.",
            });
        }
        Came::Went(went) => went,
    };
    match went {
        Went::There { at } => {
            let there = flat(&at.said(), 120);
            let note = match (at.sure, at.typing) {
                (true, true) => {
                    "Say where they are in two or three words and nothing else. The keyboard is \
                     where they write there. Wait for them to say what is next."
                }
                (true, false) => {
                    "Say where they are in two or three words and nothing else. The keyboard is \
                     in no field there, so nothing can be typed yet."
                }
                (false, _) => {
                    "The window does not say that this is the one. Say you think this is it, and \
                     wait."
                }
            };
            json!({
                "ok": true,
                "there": there,
                // The name of the next one is whatever it is called there, and
                // so is that of the one a field was gone to in.
                "read": match going {
                    Going::Step { .. } | Going::Back => true,
                    Going::Land { .. } => at.name.is_some(),
                    _ => false,
                },
                "did": format!("went to {there}"),
                "note": note,
            })
        }
        Went::Which { app, names, same } => {
            let names: Vec<String> = names.iter().map(|n| flat(n, 80)).collect();
            let note = match (same, names.len()) {
                (true, _) => {
                    "Nothing was clicked: these are all called that. Read them out with their \
                     numbers, ask which, and call go_to again with the same name and its number \
                     as nth."
                }
                (false, 1) => {
                    "Nothing was clicked: this is only nearly what was said. Ask whether it is \
                     the one, and after a yes call go_to again with this name."
                }
                (false, _) => {
                    "Nothing was clicked. Ask which of these they mean, by name or by number, \
                     and call go_to again with that name exactly as it is here."
                }
            };
            json!({
                "ok": false,
                "in": flat(app, 60),
                "names": names,
                "read": true,
                "did": "asked which one",
                "note": note,
            })
        }
        Went::NotOpen { open } => json!({
            "ok": false,
            "open_now": open.iter().map(|a| flat(a, 60)).collect::<Vec<_>>(),
            "did": "it is not open",
            "note": "No window of that is open. If it is an application, open it with open and \
                     call this again; if it is a name in one of these, give the app too. \
                     Otherwise say that it isn't open.",
        }),
        Went::FirstTime { app } => json!({
            "ok": false,
            "did": format!("has not used {} yet", flat(app, 60)),
            "note": format!(
                "You have not been let into {} yet. Call {LEARN} for it now, which asks them, \
                 and then this again.",
                flat(app, 60)
            ),
        }),
        Went::NotAllowed { app, key, from } => json!({
            "ok": false,
            "did": format!("may not use {key} in {} yet", flat(app, 60)),
            "note": format!(
                "Only a shortcut does this: {key}, from {}. Call {KEYS} for {} now, which asks \
                 them, and then this again.",
                flat(from, 60),
                flat(app, 60)
            ),
        }),
    }
}

/// What is said of it by itself, when no model is asked, or `None` when one
/// has to be.
pub(crate) fn said(came: &Came) -> Option<String> {
    Some(match came {
        Came::Page(says) => format!("{}.", flat(says, 80)),
        Came::Went(Went::There { at }) if at.sure => format!("{}.", flat(&at.said(), 120)),
        Came::Went(Went::There { at }) => {
            format!("I think this is {}.", flat(&at.said(), 120))
        }
        Came::Went(Went::Which { names, .. }) => {
            let names: Vec<String> = names.iter().map(|n| flat(n, 80)).collect();
            match names.as_slice() {
                [] => return None,
                [only] => format!("{only}?"),
                [one, other] => format!("{one}, or {other}?"),
                several => {
                    let listed: Vec<String> = several
                        .iter()
                        .enumerate()
                        .map(|(i, n)| format!("{}, {n}", i + 1))
                        .collect();
                    format!("Which one? {}.", listed.join("; "))
                }
            }
        }
        Came::Went(_) => return None,
    })
}

fn go_tool(here: Here) -> PortableDynamicTool {
    PortableDynamicTool::new(
        GO,
        "Take them to a place on this computer, in whatever application it is in: a window, a \
         chat, channel, workspace or tab by its name, the field people write in, the next or \
         the previous one, or back to where they were. Use it for every \"go to\", \"switch \
         to\", \"find X on Y\" about something open on the computer. It brings the window \
         forward, finds the name as a person would and leaves the keyboard where they write. It \
         types nothing there and sends nothing. Give their own words, not a guess at the full \
         name. If it says it could not get there, say so; use_computer may then be tried.",
        object(
            json!({
                "app": {
                    "type": "string",
                    "description": "The application, when they named one: \"Slack\". Alone, its \
                                    window.",
                },
                "name": {
                    "type": "string",
                    "description": "What to find in it, as they said it: \"Nick\", \"browser\".",
                },
                "nth": {
                    "type": "integer",
                    "description": "Which, when several are called just that, from 1.",
                },
                "part": {
                    "type": "string",
                    "description": "A part of the window instead: \"message box\", \"terminal\", \
                                    \"search box\".",
                },
                "step": { "type": "string", "enum": ["next", "previous"] },
                "of": {
                    "type": "string",
                    "description": "The kind of thing, when they said it: \"tab\", \
                                    \"workspace\", \"channel\".",
                },
                "back": { "type": "boolean", "description": "To the place before this one." },
            }),
            &[],
        ),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                let going = asked(&arguments).map_err(ToolExecutionError::invalid_args)?;
                let came = go(&here, &going).await.map_err(ToolExecutionError::other)?;
                Ok(ToolOutput::json(told(&going, &came)))
            })
        },
    )
}

// ---- learning an application --------------------------------------------------------

/// The applications with a window open, and whether what reads the words on the
/// screen is there already.
pub(crate) async fn open_apps(desk: &Arc<dyn Desk>) -> Result<(Vec<String>, bool), String> {
    match desk.places(Ask::Windows).await? {
        Answer::Open { apps, reads } => Ok((apps, reads)),
        _ => Err(ODD.into()),
    }
}

/// The open application `said` names, as the desk has it, and the rest of
/// [`open_apps`].
pub(crate) async fn open_app(desk: &Arc<dyn Desk>, said: &str) -> Result<(String, bool), String> {
    let (apps, reads) = open_apps(desk).await?;
    apps.into_iter()
        .find(|app| names::is_app(app, said))
        .map(|app| (app, reads))
        .ok_or_else(|| format!("No window of {said} is open."))
}

fn learn_tool(here: Here) -> PortableDynamicTool {
    PortableDynamicTool::new(
        LEARN,
        format!(
            "Learn how to get around an application, the first time they ask to go somewhere in \
             it: what its shortcuts are, from the web, and where things are in its window. They \
             are asked first. Call it when {GO} says to, or when {GO} says it no longer finds \
             something it clicks, and then {GO} again."
        ),
        object(json!({ "app": { "type": "string" } }), &["app"]),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                let app = word(&arguments, "app")
                    .ok_or_else(|| ToolExecutionError::invalid_args("say which app"))?;
                learn_app(&here, &app)
                    .await
                    .map(ToolOutput::json)
                    .map_err(ToolExecutionError::other)
            })
        },
    )
}

async fn learn_app(here: &Here, said: &str) -> Result<Value, String> {
    // As the desk calls it: that is what they were asked about, and what the
    // web is asked.
    let (app, _) = open_app(&here.desk, said).await?;
    let system = here.desk.abilities().system.unwrap_or_else(|| "Linux".into());
    let (view, claims) = futures::join!(
        moved(here, Ask::Look { app: app.clone() }),
        learn::shortcuts(&here.vault, &app, &system),
    );
    let view = match view? {
        Answer::View { view } => view,
        Answer::Went { .. } => return Err(format!("No window of {app} is open.")),
        _ => return Err(ODD.into()),
    };
    let looked = learn::look(&here.vault, &view).await.map_err(|e| e.message)?;
    let found = !claims.is_empty();
    let learn = Ask::Learn { id: view.id.clone(), looked: Some(looked), claims };
    let Answer::Map { map } = here.desk.places(learn).await? else { return Err(ODD.into()) };
    let note = if !map.offered().is_empty() {
        format!(
            "Now call {GO} for where they asked to go. Once they are there, call {KEYS}, which \
             shows them the shortcuts that were found and asks whether to use them."
        )
    } else if found {
        format!("Now call {GO} for where they asked to go.")
    } else {
        format!(
            "Now call {GO} for where they asked to go. No page says what its shortcuts are, so \
             it goes by clicking, except to a next or a previous one, which needs a shortcut. If \
             they want those, look for the application's own list, under Help or in a menu, with \
             use_computer, and give what it says to {KEYS}."
        )
    };
    Ok(json!({
        "ok": true,
        "app": flat(&map.app, 60),
        "did": format!("learned how to get around {}", flat(&map.app, 60)),
        "note": note,
    }))
}

/// The shortcuts they said, or its own list did, in a [`KEYS`] call.
pub(crate) fn claimed(arguments: &Value, mac: bool) -> Vec<jatayu_core::going::Claim> {
    let all = arguments.get("shortcuts").and_then(Value::as_array);
    all.into_iter().flatten().take(8).filter_map(|one| learn::claimed(one, mac)).collect()
}

fn keys_tool(here: Here) -> PortableDynamicTool {
    PortableDynamicTool::new(
        KEYS,
        "Ask them whether an application's shortcuts may be used to go places in it, showing \
         each and where it was read, and use them from then on. Each is checked the first time \
         and dropped if it does something else. Also for a shortcut they tell you, \"in Slack \
         it's Ctrl+J\", or one you read in the application's own list: give those as shortcuts.",
        object(
            json!({
                "app": { "type": "string" },
                "shortcuts": {
                    "type": "array",
                    "description": "Only ones they told you or the application itself lists.",
                    "items": object(
                        json!({
                            "keys": { "type": "string", "description": "\"Ctrl+J\"" },
                            "does": {
                                "type": "string",
                                "enum": ["find", "land", "next", "previous"],
                                "description": "Look a name up; put the keyboard in a part of \
                                                the window; go to the next or the previous one.",
                            },
                            "of": {
                                "type": "string",
                                "description": "What kind of thing: \"channel\", \"tab\", or the \
                                                part: \"message box\".",
                            },
                            "from": { "type": "string", "enum": ["them", "its own list"] },
                        }),
                        &["keys", "does", "of", "from"],
                    ),
                },
            }),
            &["app"],
        ),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                let app = word(&arguments, "app")
                    .ok_or_else(|| ToolExecutionError::invalid_args("say which app"))?;
                use_keys(&here, &app).await.map(ToolOutput::json).map_err(ToolExecutionError::other)
            })
        },
    )
}

async fn use_keys(here: &Here, app: &str) -> Result<Value, String> {
    // What they said yes to, and nothing found since.
    let Some(shown) = here.service.state.places.take_shown(here.conversation, app) else {
        return Err(format!(
            "There is no shortcut of {app} to ask about. Going there by clicking works as it is."
        ));
    };
    let allow = Ask::AllowKeys { id: shown.id, shown: shown.keys };
    let Answer::Map { map } = here.desk.places(allow).await? else {
        return Err(ODD.into());
    };
    Ok(json!({
        "ok": true,
        "app": flat(&map.app, 60),
        "did": format!("may use shortcuts in {}", flat(&map.app, 60)),
        "note": "Say so in a few words, unless there is somewhere they still want to go.",
    }))
}

// ---- names of theirs ------------------------------------------------------------------

fn name_tool(here: Here) -> PortableDynamicTool {
    PortableDynamicTool::new(
        NAME,
        "Remember what they call a place, for next time: \"call this one browser\", \"when I \
         say GitHub PRs open this page\", \"by Nick I mean Nick Brown\". Without stands_for it \
         is what is open in front of them now.",
        object(
            json!({
                "says": { "type": "string", "description": "What they will say." },
                "app": { "type": "string", "description": "The application it is in." },
                "stands_for": {
                    "type": "string",
                    "description": "Its full name there, or the address of a page.",
                },
                "forget": { "type": "boolean", "description": "Forget this name instead." },
            }),
            &["says"],
        ),
        move |arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                name_place(&here, &arguments)
                    .await
                    .map(ToolOutput::json)
                    .map_err(ToolExecutionError::other)
            })
        },
    )
}

/// What a [`NAME`] call gives a name to: the application, unless it is a page,
/// and what it is called there.
pub(crate) async fn named(
    desk: &Arc<dyn Desk>,
    arguments: &Value,
) -> Result<(Option<String>, String), String> {
    let app = word(arguments, "app");
    if let Some(stands_for) = word(arguments, "stands_for") {
        if let Ok(page) = crate::webpage::parse(&stands_for) {
            return Ok((None, page.to_string()));
        }
        let app = app.ok_or("Say which application that is in.")?;
        return Ok((Some(app), stands_for));
    }
    let Answer::Standing { standing } = desk.places(Ask::Standing).await? else {
        return Err(ODD.into());
    };
    let front = standing.app.ok_or("No other window is in front to give a name to.")?;
    if app.is_some_and(|app| !names::is_app(&front, &app)) {
        return Err(format!("{front} is in front, and not that."));
    }
    let open = standing.open.ok_or_else(|| {
        format!(
            "{front} doesn\u{2019}t say what the open one is called. Ask them what it is called \
             there, and give that as stands_for."
        )
    })?;
    Ok((Some(front), open))
}

async fn name_place(here: &Here, arguments: &Value) -> Result<Value, String> {
    let says = word(arguments, "says").ok_or("say what they will call it")?;
    if arguments.get("forget").and_then(Value::as_bool) == Some(true) {
        let (vault, app, said) = (here.vault.clone(), word(arguments, "app"), says.clone());
        let forgot = blocking(move || {
            let (_, forgot) = vault.update_place_names(|names| {
                let app = names.find(&said, app.as_deref()).map(|n| n.app.clone());
                Ok(app.is_some_and(|app| names.forget(&said, app.as_deref())))
            })?;
            Ok(forgot)
        });
        if !forgot.await.map_err(|e| e.message)? {
            return Err(format!("Nothing is called {says}."));
        }
        return Ok(json!({ "ok": true, "did": format!("forgot {says}") }));
    }
    let (app, stands_for) = named(&here.desk, arguments).await?;
    let name = PlaceName { says: says.clone(), app, stands_for, since: here.service.now() };
    keep_name(&here.vault, name).await?;
    Ok(json!({
        "ok": true,
        "did": format!("will call it {says}"),
        "note": format!("Say that it is {says} from now on."),
    }))
}

// ---- sending -----------------------------------------------------------------------------

fn send_tool(here: Here) -> PortableDynamicTool {
    PortableDynamicTool::new(
        SEND,
        format!(
            "Press Enter where they have just written, when they say \"send it\" about that: a \
             message in a chat they went to with {GO}. Never on your own account, and never for \
             an email or anything else you keep a draft of."
        ),
        object(json!({}), &[]),
        move |_arguments: Value| {
            let here = here.clone();
            Box::pin(async move {
                send(&here)
                    .await
                    .map(|gone| ToolOutput::json(sent(gone)))
                    .map_err(ToolExecutionError::other)
            })
        },
    )
}

/// Press Enter in the window that was judged.
pub(crate) async fn send(here: &Here) -> Result<Option<bool>, String> {
    let window = here.service.state.places.take_sending(here.conversation);
    let window = window.ok_or("No window of theirs is in front to send in.")?;
    match moved(here, Ask::Send { window }).await? {
        Answer::Sent { gone } => Ok(gone),
        _ => Err(ODD.into()),
    }
}

pub(crate) fn sent(gone: Option<bool>) -> Value {
    let (did, note) = match gone {
        Some(true) => ("sent it", "Say \"Sent.\" and nothing else."),
        None => ("pressed Enter", "Say that Enter is pressed. Whether it went is not known."),
        Some(false) => (
            "pressed Enter, and it is still there",
            "Say that you pressed Enter and it is still there. Do not press it again.",
        ),
    };
    json!({ "ok": gone != Some(false), "did": did, "note": note })
}

/// What is said of it when no model is asked.
pub(crate) fn said_sent(gone: Option<bool>) -> &'static str {
    match gone {
        Some(true) => "Sent.",
        None => "I pressed Enter.",
        Some(false) => "I pressed Enter, and it\u{2019}s still there.",
    }
}

// ---- before a dictation ---------------------------------------------------------------------

/// Where they were last taken and what is in front instead, when something
/// else has come to the front since, and not by their own hand.
pub(crate) async fn moved_away(
    service: &Service,
    desk: &Arc<dyn Desk>,
    conversation: ConversationId,
) -> Option<(Arrived, String)> {
    let last = service.state.places.last(conversation)?;
    let Ok(Answer::Standing { standing }) = desk.places(Ask::Standing).await else { return None };
    let front = standing.app?;
    let moved = !standing.still && !standing.touched && standing.at.as_ref() == Some(&last);
    moved.then_some((last, front))
}

/// Whether what they say next may be typed where they are: an error, once,
/// when they have been [`moved_away`].
pub(crate) async fn still_there(
    service: &Service,
    desk: &Arc<dyn Desk>,
    conversation: ConversationId,
) -> Result<(), String> {
    let Some((last, front)) = moved_away(service, desk, conversation).await else { return Ok(()) };
    // Said once: after that, going on is their choice.
    service.state.places.left(conversation);
    Err(format!(
        "They were taken to {}, and that is not where the keyboard is now: {front} is in front. \
         Tell them, and ask whether to dictate there.",
        last.said()
    ))
}
