//! The routes the browser extension calls beyond screen time: save a link,
//! save a page as a note, ask the assistant about a page, answer what the
//! assistant asked of the page's tab, and read a page the assistant could not
//! open for itself.
//!
//! ```text
//! POST /v1/extension/link   (scope Clip)  <= 64 KB  -> clip_link
//! POST /v1/extension/note   (scope Clip)  <= 8 MB   -> clip_page
//! POST /v1/extension/ask    (scope Ask)   <= 1 MB   -> send_message, read-only
//! POST /v1/extension/result (scope Ask)   <= 1 MB   -> {taken}, to a waiting turn
//! POST /v1/extension/wanted (scope Ask)   <= 1 KB   -> {wanted}, held up to 20 s
//! POST /v1/extension/page   (scope Ask)   <= 1 MB   -> {taken}, to a waiting turn
//! ```
//!
//! They are served by the same two doors as the screen-time routes -- the
//! shell's loopback listener and the sharing server's TLS router -- and this
//! module holds what the doors share: the body caps, how a body becomes a
//! command's arguments, the ask route's stream, and which of the things a
//! token may do (`hello`'s `can`). Who may call, and the status each
//! refusal gets, are `crate::screentime`'s: see its module doc.
//!
//! # Why the ask route builds its own arguments
//!
//! `send_message` takes much more than the side panel has to say -- pictures,
//! files, what is on screen. A token that may only ask about a page has no
//! business choosing any of that, so the body is read for a prompt, a page and
//! a conversation and nothing else, and `readOnly` is always `true`: whatever
//! the body says, this route never starts a turn that can change something or
//! reach past the vault. (The service holds the same line for a caller with
//! only [`Scope::Ask`]; this is the door agreeing with it, so the sharing
//! server's socket, whose caller holds everything, cannot be talked out of it
//! either.)
//!
//! A fourth thing is read, `act`: the panel lends the turn its tab (see
//! [`jatayu_service::tab`] and `docs/plans/browser-assistant.md`). It changes
//! nothing about what the turn may do to the vault. With it a panel says
//! `asksPrivate` when it asks the person before a call marked `private`.
//!
//! # What the ask route answers
//!
//! `application/x-ndjson`, as `/v1/stream/send_message` does, with the
//! conversation's id as the first line so the side panel can ask a follow-up
//! in the same thread:
//!
//! ```text
//! {"type":"conversation","id":"..."}
//! {"type":"started",...}   ...every AgentEvent, one a line...
//! {"type":"failed","message":"..."}   only if the turn failed after that
//! ```
//!
//! A turn that fails *before* anything was said -- a locked vault, a refused
//! scope -- is an ordinary refusal with a status, not a stream: the extension
//! has one rule for those (see the screen-time table), and a `200` that
//! carried only an error would be the one place it had to look inside a
//! stream to find out.
//!
//! A turn that was lent a tab says two more things:
//!
//! ```text
//! {"type":"tab","callId":"...","tool":"tab_click","arguments":{...}}
//! {"type":"waiting"}   20 seconds passed without a line
//! ```
//!
//! A call made after something of the person's was read also says
//! `"private":true`, and the panel asks them before it does it.
//!
//! The first is answered on the result route, `{callId, ok: true, result}`
//! or `{callId, ok: false, error}`. `waiting` keeps a browser from dropping a
//! response that has gone quiet while the person reads a card, and writing it
//! is how a closed panel is found out. A panel that goes away ends the turn.
//!
//! # Why the token allows nothing new
//!
//! "Ask the assistant" already let the browser start a turn and read what it
//! said. The acting happens in the person's own browser, by the extension
//! they installed there, which decides what is done and what they are asked
//! first; this end only passes the calls on, and the turn still changes
//! nothing Jatayu keeps. The result route can only answer a call that a turn
//! of the same connection is waiting on, named by an id nobody can guess and
//! taken once, and what it carries is shown to the model as a stranger's
//! words, as the page itself is.
//!
//! # Reading a page in the person's own browser
//!
//! The assistant cannot call a browser, so the browser asks: `wanted` answers
//! `{"wanted": {id, url}}` when there is a page to read, or `{"wanted": null}`
//! after a while, and is asked again. The page read comes back on `page` as
//! `{id, ok: true, page: {url, title, page, truncated}}`, or
//! `{id, ok: false, error}`. Both are commands
//! (`jatayu_service::domains::ownbrowser`), so a shell whose vault is on
//! another computer passes them on. Neither tells a token anything but an
//! address the assistant wants opened, which the person allowed for its site,
//! and an answer is taken only from the connection that was given the page.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::body::Body;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use jatayu_core::ConversationId;
use jatayu_service::agent::Sink;
use jatayu_service::error::codes;
use jatayu_service::tab::{Tab, TabCall};
use jatayu_service::{Caller, CommandError, CommandResult, Ctx, Scope};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, WeakUnboundedSender};
use tokio::sync::{oneshot, watch};

/// Largest `link` body: an address and a few lines about it.
pub const MAX_LINK_BYTES: usize = 64 * 1024;
/// Largest `note` body: a page's HTML.
pub const MAX_NOTE_BYTES: usize = 8 * 1024 * 1024;
/// Largest `ask` body: a question and the text of a page.
pub const MAX_ASK_BYTES: usize = 1024 * 1024;

/// What the refusal says when a token may not save links and pages.
pub(crate) const CLIP_REFUSAL: &str = "this browser may not save links or pages. Connect it again in \
     Settings → Connections with “Save links and pages to Jatayu” turned on.";
/// What the refusal says when a token may not ask the assistant.
pub(crate) const ASK_REFUSAL: &str = "this browser may not ask Jatayu. Connect it again in Settings → \
     Connections with “Ask Jatayu about pages” turned on.";

/// Largest `wanted` body, which says nothing.
const MAX_WANTED_BYTES: usize = 1024;

/// Which of the extension's routes a request is for: those that are one
/// command each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Route {
    Link,
    Note,
    Wanted,
    Page,
}

impl Route {
    /// The command it is, in `jatayu_service::domains::clip` and
    /// `ownbrowser`.
    pub(crate) fn command(self) -> &'static str {
        match self {
            Route::Link => "clip_link",
            Route::Note => "clip_page",
            Route::Wanted => "wanted_page",
            Route::Page => "answer_page",
        }
    }

    fn cap(self) -> usize {
        match self {
            Route::Link => MAX_LINK_BYTES,
            Route::Note => MAX_NOTE_BYTES,
            Route::Wanted => MAX_WANTED_BYTES,
            Route::Page => MAX_RESULT_BYTES,
        }
    }

    /// The command's answer, as the route gives it.
    fn answer(self, value: Value) -> Value {
        match self {
            Route::Link | Route::Note => value,
            Route::Wanted => json!({ "wanted": value }),
            Route::Page => json!({ "taken": value }),
        }
    }
}

/// The scope a route needs, and what a refusal of it says.
pub(crate) fn scope_of(route: Option<Route>) -> (Scope, &'static str) {
    match route {
        Some(Route::Link | Route::Note) => (Scope::Clip, CLIP_REFUSAL),
        Some(Route::Wanted | Route::Page) | None => (Scope::Ask, ASK_REFUSAL),
    }
}

/// May `ctx` use `scope` on these routes? The rule `Registry::authenticate_for`
/// applies: held (by name or by `All`), except that a token minted for an MCP
/// client must name it.
pub(crate) fn may(ctx: &Ctx, scope: Scope) -> bool {
    let minted_for_mcp = matches!(
        &ctx.caller,
        Caller::Device(id) if jatayu_assistant::tools::is_mcp_device_id(id)
    );
    if minted_for_mcp { ctx.names(scope) } else { ctx.holds(scope) }
}

/// What `hello` says this token can do: always heartbeats (it got this far),
/// and clip / ask when it may. `act` and `read` come with `ask`: this build
/// can be lent a tab and has pages to read, which an older one cannot and has
/// not. The panel shows **Act** by the one, and the extension asks for pages
/// by the other.
pub(crate) fn can(ctx: &Ctx) -> Vec<String> {
    let mut can = vec!["heartbeats".to_string()];
    for (scope, name) in [(Scope::Clip, "clip"), (Scope::Ask, "ask")] {
        if may(ctx, scope) {
            can.push(name.to_string());
            if scope == Scope::Ask {
                can.extend(["act", "read"].map(String::from));
            }
        }
    }
    can
}

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new(codes::INVALID, message)
}

/// Read a body as its command's arguments. Only ever called once the token
/// has checked out.
pub(crate) async fn read_args(route: Route, body: Body) -> CommandResult<Value> {
    let bytes = crate::routes::read_body(body, route.cap()).await?;
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(value) if value.is_object() => Ok(value),
        Ok(_) => Err(invalid("that is not an object")),
        Err(e) => Err(invalid(format!("that is not what the extension sends: {e}"))),
    }
}

/// A question, as the ask route reads it.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) conversation: ConversationId,
    /// What `send_message` gets.
    pub(crate) args: Value,
    /// The panel lends the turn its tab, and will answer what is asked of it.
    pub(crate) act: bool,
    /// It asks the person before a call marked `private`.
    pub(crate) asks_private: bool,
}

/// Read the ask body into the arguments `send_message` gets, and the
/// conversation they name -- minted when the body names none. See the module
/// doc for why only three things are taken.
pub(crate) async fn read_ask(body: Body) -> CommandResult<Asked> {
    let bytes = crate::routes::read_body(body, MAX_ASK_BYTES).await?;
    let given: Value = serde_json::from_slice(&bytes)
        .map_err(|e| invalid(format!("that isn’t a question Jatayu can answer: {e}")))?;
    let object = given.as_object().ok_or_else(|| invalid("that is not an object"))?;
    let prompt = object
        .get("prompt")
        .and_then(Value::as_str)
        .filter(|p| !p.trim().is_empty())
        .ok_or_else(|| invalid("a question needs a prompt"))?;
    let conversation = match object.get("conversationId") {
        None | Some(Value::Null) => ConversationId::new(),
        Some(Value::String(id)) => ConversationId::parse(id)
            .map_err(|_| invalid("conversationId is not a conversation's id"))?,
        Some(_) => return Err(invalid("conversationId is not a conversation's id")),
    };
    let mut args = json!({
        "conversationId": conversation,
        "prompt": prompt,
        "readOnly": true,
    });
    match object.get("page") {
        None | Some(Value::Null) => {}
        Some(page) if page.is_object() => args["page"] = page.clone(),
        Some(_) => return Err(invalid("page is not a page")),
    }
    // Only the word itself, as JSON writes it: anything else is no.
    let says = |key: &str| object.get(key) == Some(&Value::Bool(true));
    let (act, asks_private) = (says("act"), says("asksPrivate"));
    Ok(Asked { conversation, args, act, asks_private })
}

fn line(value: &Value) -> axum::body::Bytes {
    let mut line = serde_json::to_vec(value).unwrap_or_default();
    line.push(b'\n');
    axum::body::Bytes::from(line)
}

/// One thing a turn sends down the pipe.
enum Item {
    Event(Value),
    Failed(CommandError),
}

/// How long a lent turn's stream may be silent before it says `waiting`.
const QUIET: Duration = Duration::from_secs(20);

/// The reading end of a turn's lines. When it is dropped -- the panel closed,
/// Stop pressed, or the stream simply over -- whoever holds a receiver of
/// `_here` finds out, without holding a sender that would keep the stream
/// open.
struct Lines {
    rx: UnboundedReceiver<Item>,
    _here: watch::Sender<()>,
}

/// A tab a panel lends a turn: where the turn's calls wait for its answers,
/// who it is, and whether it asks before a `private` one.
pub(crate) struct Lend {
    pub(crate) calls: Arc<TabCalls>,
    pub(crate) who: Caller,
    pub(crate) asks_private: bool,
}

/// Run a turn through `run` and answer it: a refusal if it fails before it
/// said anything, otherwise the NDJSON stream described in the module doc.
///
/// `lend` is set when the panel lent the turn its tab: see [`Lend`].
pub(crate) async fn ask_response<F>(
    conversation: ConversationId,
    args: Value,
    lend: Option<Lend>,
    run: F,
) -> Response
where
    F: FnOnce(
            Value,
            Sink,
            Option<Arc<dyn Tab>>,
        ) -> futures::future::BoxFuture<'static, CommandResult<()>>
        + Send
        + 'static,
{
    ask_response_every(conversation, args, lend, QUIET, run).await
}

/// [`ask_response`], with the silence that earns a `waiting` line given, so a
/// test need not sit through the real one.
async fn ask_response_every<F>(
    conversation: ConversationId,
    args: Value,
    lend: Option<Lend>,
    quiet: Duration,
    run: F,
) -> Response
where
    F: FnOnce(
            Value,
            Sink,
            Option<Arc<dyn Tab>>,
        ) -> futures::future::BoxFuture<'static, CommandResult<()>>
        + Send
        + 'static,
{
    // Unbounded, as `routes/command.rs`'s stream is: if the client stops reading, the
    // vault's work is not what gets dropped.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Item>();
    let (here, there) = watch::channel(());
    let mut lines = Lines { rx, _here: here };
    let sender = tx.clone();
    let sink: Sink = Arc::new(move |event| {
        let _ = sender.send(Item::Event(serde_json::to_value(event).unwrap_or(Value::Null)));
    });
    // Only a lent turn's stream is given anything it did not have before.
    let quiet = lend.is_some().then_some(quiet);
    // The tab's sender is weak: the stream ends when the turn does, however
    // long anything goes on holding the tab.
    let tab = lend.map(|Lend { calls, who, asks_private }| {
        let lines = tx.downgrade();
        Arc::new(LentTab { calls, who, asks_private, lines, there }) as Arc<dyn Tab>
    });
    let turn = run(args, sink, tab);
    tokio::spawn(async move {
        if let Err(e) = turn.await {
            let _ = tx.send(Item::Failed(e));
        }
    });

    // Wait for the first word: until the turn has said something, failing
    // is still a refusal the extension can read by its status.
    let first = match lines.rx.recv().await {
        Some(Item::Failed(e)) => return crate::screentime::refused(e),
        Some(Item::Event(value)) => Some(value),
        None => None,
    };

    let head = futures::stream::iter(
        std::iter::once(json!({ "type": "conversation", "id": conversation }))
            .chain(first)
            .map(|value| Ok::<_, std::convert::Infallible>(line(&value))),
    );
    let rest = futures::stream::unfold(lines, move |mut lines| async move {
        let next = match quiet {
            None => Ok(lines.rx.recv().await),
            Some(quiet) => tokio::time::timeout(quiet, lines.rx.recv()).await,
        };
        let value = match next {
            Err(_) => json!({ "type": "waiting" }),
            Ok(item) => match item? {
                Item::Event(value) => value,
                Item::Failed(e) => json!({ "type": "failed", "message": e.message }),
            },
        };
        Some((Ok::<_, std::convert::Infallible>(line(&value)), lines))
    });

    let mut response = Response::new(Body::from_stream(futures::StreamExt::chain(head, rest)));
    *response.status_mut() = StatusCode::OK;
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, header::HeaderValue::from_static("application/x-ndjson"));
    response.into_response()
}

// ---- the tab a panel lends its turn -----------------------------------------

/// Largest `result` body: a page's outline.
pub const MAX_RESULT_BYTES: usize = 1024 * 1024;

/// How long a call waits for its answer. Long, because the person may be
/// reading the card the extension put up.
const TAB_WAIT: Duration = Duration::from_secs(10 * 60);

/// The most calls one connection may have waiting at once. A turn makes one
/// at a time, so this is only ever reached by something gone wrong.
const MAX_WAITING: usize = 64;

/// The most of an extension's error that is kept.
const MAX_ERROR_CHARS: usize = 600;

/// What the model is told when the panel is no longer there.
const DRAWER_CLOSED: &str = "The drawer was closed, so nothing more can be done in the tab.";
/// What the model is told when [`TAB_WAIT`] passes.
const NO_ANSWER: &str = "The browser did not answer.";
/// What the model is told past [`MAX_WAITING`].
const TOO_MANY: &str = "The browser still has too many things to answer.";

/// What the browser said of one call: its result, or why it was not done.
type Answer = Result<Value, String>;

/// One call a turn is waiting on.
struct Waiting {
    /// Whose turn asked; nobody else's answer is taken.
    who: Caller,
    answer: oneshot::Sender<Answer>,
}

/// What running turns are waiting for a browser tab to answer, by call id.
#[derive(Default)]
pub(crate) struct TabCalls {
    waiting: Mutex<HashMap<String, Waiting>>,
}

impl TabCalls {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Waiting>> {
        // Nothing is left half done under this lock, so a poisoned one is
        // as good as any.
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Register a call for `who`: its id, which cannot be guessed, and where
    /// its answer arrives. Dropping the [`Placed`] takes it off the list.
    fn place(self: &Arc<Self>, who: &Caller) -> Option<(Placed, oneshot::Receiver<Answer>)> {
        let mut waiting = self.lock();
        if waiting.values().filter(|w| w.who == *who).count() >= MAX_WAITING {
            return None;
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let (answer, answered) = oneshot::channel();
        waiting.insert(id.clone(), Waiting { who: who.clone(), answer });
        Some((Placed { calls: self.clone(), id }, answered))
    }

    /// Hand `answer` to call `id`, if `who` is who it is waiting on. Taken
    /// once; `false` when nobody is waiting for it.
    fn take(&self, who: &Caller, id: &str, answer: Answer) -> bool {
        let mut waiting = self.lock();
        if waiting.get(id).is_none_or(|w| w.who != *who) {
            return false;
        }
        waiting.remove(id).is_some_and(|w| w.answer.send(answer).is_ok())
    }
}

/// A call on the list, taken off it on every way out: answered, given up, or
/// the turn cancelled.
struct Placed {
    calls: Arc<TabCalls>,
    id: String,
}

impl Drop for Placed {
    fn drop(&mut self) {
        self.calls.lock().remove(&self.id);
    }
}

/// The tab of one ask: calls go down its stream, answers come in on the
/// result route.
struct LentTab {
    calls: Arc<TabCalls>,
    who: Caller,
    asks_private: bool,
    lines: WeakUnboundedSender<Item>,
    /// Closed when [`Lines`] is dropped.
    there: watch::Receiver<()>,
}

impl Tab for LentTab {
    fn run(&self, call: TabCall) -> futures::future::BoxFuture<'static, Answer> {
        let placed = self.calls.place(&self.who);
        let lines = self.lines.clone();
        let gone = self.gone();
        Box::pin(async move {
            let (placed, answered) = placed.ok_or_else(|| TOO_MANY.to_string())?;
            let mut asked = json!({
                "type": "tab",
                "callId": placed.id,
                "tool": call.tool,
                "arguments": call.arguments,
            });
            // Said only when it is so.
            if call.private {
                asked["private"] = Value::Bool(true);
            }
            let sent = lines.upgrade().is_some_and(|tx| tx.send(Item::Event(asked)).is_ok());
            if !sent {
                return Err(DRAWER_CLOSED.to_string());
            }
            tokio::select! {
                biased;
                answer = answered => answer.unwrap_or_else(|_| Err(DRAWER_CLOSED.to_string())),
                () = gone => Err(DRAWER_CLOSED.to_string()),
                () = tokio::time::sleep(TAB_WAIT) => Err(NO_ANSWER.to_string()),
            }
        })
    }

    fn gone(&self) -> futures::future::BoxFuture<'static, ()> {
        let mut there = self.there.clone();
        Box::pin(async move { while there.changed().await.is_ok() {} })
    }

    fn asks_private(&self) -> bool {
        self.asks_private
    }
}

/// Read a result body: which call, and what came of it. Checked whole before
/// the call is looked for, so a body that is wrong leaves it waiting.
async fn read_result(body: Body) -> CommandResult<(String, Answer)> {
    let bytes = crate::routes::read_body(body, MAX_RESULT_BYTES).await?;
    let mut given: Value = serde_json::from_slice(&bytes)
        .map_err(|e| invalid(format!("that is not an answer from a tab: {e}")))?;
    let object = given.as_object_mut().ok_or_else(|| invalid("that is not an object"))?;
    let id = object
        .get("callId")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("an answer needs a callId"))?
        .to_string();
    let answer = match object.get("ok").and_then(Value::as_bool) {
        Some(true) => Ok(object
            .remove("result")
            .filter(Value::is_object)
            .ok_or_else(|| invalid("an answer that is ok needs a result"))?),
        Some(false) => Err(object
            .get("error")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("an answer that is not ok needs an error"))?
            .chars()
            .take(MAX_ERROR_CHARS)
            .collect()),
        None => return Err(invalid("an answer says ok, true or false")),
    };
    Ok((id, answer))
}

/// The result route once the token checked out.
async fn take_result(calls: &TabCalls, who: &Caller, body: Body) -> CommandResult<Value> {
    let (id, answer) = read_result(body).await?;
    Ok(json!({ "taken": calls.take(who, &id, answer) }))
}

/// `POST /v1/extension/result` on loopback.
pub(crate) async fn loopback_result(
    State(listener): State<Arc<Listener>>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    let (scope, refusal) = scope_of(None);
    let outcome = async {
        let ctx = authenticate_for(&listener.registry, &headers, scope, refusal)?;
        take_result(&listener.tab_calls, &ctx.caller, body).await
    };
    answer(outcome.await)
}

/// `POST /v1/extension/result` on the sharing server.
pub(crate) async fn shared_result(
    State((server, transport)): Shared,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    let (scope, refusal) = scope_of(None);
    let outcome = async {
        let (ctx, _) = shared_caller(&server, transport, &headers, scope, refusal).await?;
        take_result(&server.tab_calls, &ctx.caller, body).await
    };
    answer(outcome.await)
}

// ---- the loopback listener's door -------------------------------------------

use crate::routes::{Server, Transport};
use crate::screentime::{Listener, answer, authenticate_for, refused, shared_caller};
use axum::extract::State;

/// `POST /v1/extension/link` on loopback: through the shell's vault.
pub(crate) async fn loopback_link(
    State(listener): State<Arc<Listener>>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    loopback_command(&listener, Route::Link, &headers, body).await
}

/// `POST /v1/extension/note` on loopback.
pub(crate) async fn loopback_note(
    State(listener): State<Arc<Listener>>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    loopback_command(&listener, Route::Note, &headers, body).await
}

/// `POST /v1/extension/wanted` on loopback.
pub(crate) async fn loopback_wanted(
    State(listener): State<Arc<Listener>>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    loopback_command(&listener, Route::Wanted, &headers, body).await
}

/// `POST /v1/extension/page` on loopback.
pub(crate) async fn loopback_page(
    State(listener): State<Arc<Listener>>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    loopback_command(&listener, Route::Page, &headers, body).await
}

async fn loopback_command(
    listener: &Listener,
    route: Route,
    headers: &axum::http::HeaderMap,
    body: Body,
) -> Response {
    let outcome = async {
        let (scope, refusal) = scope_of(Some(route));
        let ctx = authenticate_for(&listener.registry, headers, scope, refusal)?;
        let args = read_args(route, body).await?;
        listener.forward.call(ctx, route.command(), args).await.map(|value| route.answer(value))
    };
    answer(outcome.await)
}

/// `POST /v1/extension/ask` on loopback.
pub(crate) async fn loopback_ask(
    State(listener): State<Arc<Listener>>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    let (scope, refusal) = scope_of(None);
    let prepared = async {
        let ctx = authenticate_for(&listener.registry, &headers, scope, refusal)?;
        Ok::<_, CommandError>((ctx, read_ask(body).await?))
    };
    match prepared.await {
        Err(e) => refused(e),
        Ok((ctx, Asked { conversation, args, act, asks_private })) => {
            let forward = listener.forward.clone();
            let who = ctx.caller.clone();
            let lend = act.then(|| Lend { calls: listener.tab_calls.clone(), who, asks_private });
            ask_response(conversation, args, lend, move |args, sink, tab| {
                forward.ask(ctx, args, sink, tab)
            })
            .await
        }
    }
}

// ---- the sharing server's door ----------------------------------------------

type Shared = State<(Arc<Server>, Transport)>;

/// `POST /v1/extension/link` on the sharing server.
pub(crate) async fn shared_link(
    State((server, transport)): Shared,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    shared_command(&server, transport, Route::Link, &headers, body).await
}

/// `POST /v1/extension/note` on the sharing server.
pub(crate) async fn shared_note(
    State((server, transport)): Shared,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    shared_command(&server, transport, Route::Note, &headers, body).await
}

/// `POST /v1/extension/wanted` on the sharing server.
pub(crate) async fn shared_wanted(
    State((server, transport)): Shared,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    shared_command(&server, transport, Route::Wanted, &headers, body).await
}

/// `POST /v1/extension/page` on the sharing server.
pub(crate) async fn shared_page(
    State((server, transport)): Shared,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    shared_command(&server, transport, Route::Page, &headers, body).await
}

async fn shared_command(
    server: &Arc<Server>,
    transport: Transport,
    route: Route,
    headers: &axum::http::HeaderMap,
    body: Body,
) -> Response {
    let outcome = async {
        let (scope, refusal) = scope_of(Some(route));
        let (ctx, rt) = shared_caller(server, transport, headers, scope, refusal).await?;
        let args = read_args(route, body).await?;
        rt.service.call(ctx, route.command(), args).await.map(|value| route.answer(value))
    };
    answer(outcome.await)
}

/// `POST /v1/extension/ask` on the sharing server.
pub(crate) async fn shared_ask(
    State((server, transport)): Shared,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Response {
    let (scope, refusal) = scope_of(None);
    let prepared = async {
        let (ctx, rt) = shared_caller(&server, transport, &headers, scope, refusal).await?;
        Ok::<_, CommandError>((ctx, rt, read_ask(body).await?))
    };
    match prepared.await {
        Err(e) => refused(e),
        Ok((ctx, rt, Asked { conversation, args, act, asks_private })) => {
            let service = rt.service.clone();
            let who = ctx.caller.clone();
            let lend = act.then(|| Lend { calls: server.tab_calls.clone(), who, asks_private });
            ask_response(conversation, args, lend, move |args, sink, tab| {
                Box::pin(async move { service.send_message_from(ctx, args, sink, tab).await })
            })
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_service::agent::AgentEvent;

    fn who(id: &str) -> Caller {
        Caller::Device(id.to_string())
    }

    #[test]
    fn a_call_is_answered_once_by_whoever_asked_and_no_more_than_so_many_wait() {
        let calls = Arc::new(TabCalls::default());
        let mut placed: Vec<_> =
            (0..MAX_WAITING).map(|_| calls.place(&who("a")).unwrap()).collect();
        assert!(calls.place(&who("a")).is_none());
        // Another connection's calls are its own count.
        assert!(calls.place(&who("b")).is_some());

        let id = placed[0].0.id.clone();
        assert!(!calls.take(&who("b"), &id, Err("no".into())));
        assert!(!calls.take(&Caller::Socket, &id, Err("no".into())));
        assert!(calls.take(&who("a"), &id, Err("no".into())));
        assert!(!calls.take(&who("a"), &id, Err("again".into())));
        assert_eq!(placed[0].1.try_recv().unwrap(), Err("no".to_string()));

        // Given up: off the list.
        placed.clear();
        assert!(calls.lock().is_empty());
    }

    /// A turn that says one thing, then is silent until told to end.
    async fn lent(
        calls: Arc<TabCalls>,
        caller: Caller,
        quiet: Duration,
    ) -> (Response, Arc<dyn Tab>, oneshot::Sender<()>) {
        let (hand, handed) = oneshot::channel();
        let (end, ended) = oneshot::channel::<()>();
        let response = ask_response_every(
            ConversationId::new(),
            json!({}),
            Some(Lend { calls, who: caller, asks_private: true }),
            quiet,
            move |_, sink, tab| {
                Box::pin(async move {
                    sink(AgentEvent::Started { message_id: "m1".into() });
                    let _ = hand.send(tab);
                    let _ = ended.await;
                    Ok(())
                })
            },
        )
        .await;
        (response, handed.await.unwrap().unwrap(), end)
    }

    fn look(private: bool) -> TabCall {
        TabCall { tool: jatayu_service::tab::LOOK, arguments: json!({}), private }
    }

    #[tokio::test]
    async fn a_call_says_it_is_private_only_when_it_is() {
        let (response, tab, _end) = lent(Arc::default(), who("a"), QUIET).await;
        assert!(tab.asks_private());
        let mut body = response.into_body().into_data_stream();
        next(&mut body).await;
        next(&mut body).await;
        for private in [false, true] {
            let waiting = tokio::spawn(tab.run(look(private)));
            let line = next(&mut body).await.unwrap();
            assert_eq!(line.get("private"), private.then_some(&Value::Bool(true)));
            waiting.abort();
        }
    }

    #[tokio::test]
    async fn a_panel_says_for_itself_that_it_asks_before_a_private_call() {
        for (says, asks) in [
            (json!({ "prompt": "Hi", "act": true }), false),
            (json!({ "prompt": "Hi", "act": true, "asksPrivate": "true" }), false),
            (json!({ "prompt": "Hi", "act": true, "asksPrivate": true }), true),
        ] {
            let asked = read_ask(Body::from(says.to_string())).await.unwrap();
            assert_eq!(asked.asks_private, asks, "{says}");
        }
    }

    async fn next(body: &mut axum::body::BodyDataStream) -> Option<Value> {
        let chunk = futures::StreamExt::next(body).await?.unwrap();
        Some(serde_json::from_slice(&chunk).unwrap())
    }

    #[tokio::test]
    async fn a_silent_lent_turn_says_it_is_waiting_and_ends_though_the_tab_is_still_held() {
        let (response, tab, end) = lent(Arc::default(), who("a"), Duration::from_millis(20)).await;
        let mut body = response.into_body().into_data_stream();
        assert_eq!(next(&mut body).await.unwrap()["type"], "conversation");
        assert_eq!(next(&mut body).await.unwrap()["type"], "started");
        assert_eq!(next(&mut body).await.unwrap(), json!({ "type": "waiting" }));
        assert_eq!(next(&mut body).await.unwrap(), json!({ "type": "waiting" }));
        end.send(()).unwrap();
        while let Some(line) = next(&mut body).await {
            assert_eq!(line, json!({ "type": "waiting" }));
        }
        let call = look(false);
        assert_eq!(tab.run(call).await, Err(DRAWER_CLOSED.to_string()));
    }

    #[tokio::test]
    async fn a_call_given_up_or_left_by_the_panel_is_taken_off_the_list() {
        let calls: Arc<TabCalls> = Arc::default();
        let (response, tab, _end) = lent(calls.clone(), who("a"), QUIET).await;
        let call =
            TabCall { tool: jatayu_service::tab::BACK, arguments: json!({}), private: false };

        let mut given_up = tab.run(call.clone());
        assert!(futures::poll!(&mut given_up).is_pending());
        assert_eq!(calls.lock().len(), 1);
        drop(given_up);
        assert!(calls.lock().is_empty());

        let mut left = tab.run(call);
        assert!(futures::poll!(&mut left).is_pending());
        drop(response);
        assert_eq!(left.await, Err(DRAWER_CLOSED.to_string()));
        assert!(calls.lock().is_empty());
        tab.gone().await;
    }

    /// The sharing server's result route, over its TLS socket. The ask half
    /// is driven here by a turn of the test's own: the real one needs a model.
    #[tokio::test]
    async fn the_sharing_server_takes_an_answer_to_a_call_of_the_same_token() {
        crate::install_crypto_provider();
        let dir = tempfile::tempdir().unwrap();
        let config_dir = tempfile::tempdir().unwrap();
        let service = Arc::new(jatayu_service::Service::new());
        let config = crate::Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            enabled: true,
            allow_remote_unlock: true,
            no_tls: false,
        };
        let parts = crate::prepare(config_dir.path(), &config).unwrap();
        let cert_pem = parts.identity.as_ref().unwrap().cert_pem.clone();
        // A vault to be served, so that there is somebody to be a token of.
        service.set(
            jatayu_vault::create(
                dir.path(),
                jatayu_core::VaultConfig {
                    name: "Test".into(),
                    backend: "sqlite".into(),
                    settings: Default::default(),
                    password: None,
                    kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
                    auto_lock_seconds: 900,
                    forget_key_seconds: 0,
                },
            )
            .unwrap(),
        );
        let running = crate::start(service, parts, &config, "Test".into()).await.unwrap();
        let http = crate::client::pinned_client(&cert_pem).unwrap();
        let url = format!(
            "https://localhost:{}{}",
            running.address.port(),
            crate::wire::path::EXTENSION_RESULT
        );
        let token = |name| running.server.registry.issue(name, vec![Scope::Ask], false).unwrap().0;
        let (mine, other) = (token("Mine"), token("Other"));
        let ctx = running.server.registry.authenticate_for(&mine, Scope::Ask, "no").unwrap();

        let (response, tab, _end) = lent(running.server.tab_calls.clone(), ctx.caller, QUIET).await;
        let mut body = response.into_body().into_data_stream();
        next(&mut body).await;
        next(&mut body).await;
        let asked = tokio::spawn(tab.run(look(false)));
        let line = next(&mut body).await.unwrap();
        assert_eq!(line["tool"], "tab_look");

        let given =
            json!({ "callId": line["callId"], "ok": true, "result": { "done": "Looked." } });
        for (token, taken) in [(&other, false), (&mine, true), (&mine, false)] {
            let answer: Value = http
                .post(&url)
                .bearer_auth(token)
                .json(&given)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            assert_eq!(answer, json!({ "taken": taken }));
        }
        assert_eq!(asked.await.unwrap(), Ok(json!({ "done": "Looked." })));
        running.stop_and_wait().await;
    }
}
