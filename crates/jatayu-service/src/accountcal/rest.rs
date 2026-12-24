//! The one client for a calendar service that speaks JSON with a bearer
//! token: Google's Calendar API and Microsoft Graph.
//!
//! The two are asked the same way. A write is serialised, sent, waited out
//! while the server says to slow down, and either turned into a sentence or
//! parsed; what differs between them -- the address, the product a person
//! knows it by, the headers, what counts as being told to slow down -- is
//! written down once for each, as a [`RestApi`]
//! ([`GOOGLE`](super::google::GOOGLE), [`GRAPH`](super::graph::GRAPH)).
//!
//! The reads are not sent from here. Each keeps its own status arms, in
//! `google.rs` and `graph.rs` -- a 403 and a 410 mean different things to
//! them -- and shares only the wait, [`waiting_out_limits`].
//!
//! This is a retry driver, which `crate::retry` otherwise does without: its
//! module doc is about not forcing restart loops, outbox deferrals and HTTP
//! retries through one. These loops are one mechanism, and the driver stays
//! private to `accountcal`.

use std::borrow::Cow;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use jatayu_core::Vault;
use jatayu_core::account::Account;
use reqwest::Method;
use serde_json::Value;
use tokio::time::sleep;

use super::tokens::{self, Credential, Resource};
use super::{MAX_API_BYTES, calendar_after_retry_after, retry_after_delay};
use crate::error::{CommandError, CommandResult, codes};
use crate::http;
use crate::service::Service;

/// What differs between the two APIs.
pub(super) struct RestApi {
    /// Where the API is: the vendor's own address, or a test's server.
    pub base: Cow<'static, str>,
    /// Who could not be reached, or answered a status.
    pub name: &'static str,
    /// Whose answer could not be read.
    pub possessive: &'static str,
    /// Who an event could not be written out for.
    pub writer: &'static str,
    /// The product a person knows, for a refusal of what they asked.
    pub product: &'static str,
    /// Who refused the credential.
    pub signer: &'static str,
    /// Where the calendar is, as a sentence says it.
    pub place: &'static str,
    /// The token this API takes.
    pub resource: Resource,
    /// What to say of an account that signs in with a password, which has no
    /// token to send.
    pub needs_oauth: &'static str,
    /// Sent with every request of [`Self::send`].
    pub headers: &'static [(&'static str, &'static str)],
    /// Whether an answer to a write means "slow down".
    pub rate_limited: fn(status: u16, answer: &[u8]) -> bool,
    /// What a write says once it has been told to slow down too many times.
    pub gave_up: fn(status: u16) -> String,
}

impl RestApi {
    /// The same API at a test's own server.
    #[cfg(test)]
    pub(super) fn at(self, base: &str) -> Self {
        Self { base: Cow::Owned(base.to_string()), ..self }
    }

    pub(super) async fn bearer(
        &self,
        svc: &Arc<Service>,
        vault: &Arc<Vault>,
        account: &Account,
    ) -> CommandResult<String> {
        match tokens::credential(svc, vault, account, self.resource).await? {
            Credential::Bearer(token) => Ok(token),
            Credential::Basic(_) => Err(CommandError::new(codes::INVALID, self.needs_oauth)),
        }
    }

    /// One request, any method, with a bearer token and an optional JSON body
    /// -- answering the API's JSON, or `None` when there is none (a delete's
    /// 204). A rate limit is waited out as [`waiting_out_limits`] does,
    /// honouring `Retry-After`; anything else that is not a 2xx goes through
    /// [`Self::refusal`]. The token never appears in an error: nothing here
    /// formats the request, only the server's answer to it.
    pub(super) async fn send(
        &self,
        method: Method,
        url: &str,
        token: &str,
        body: Option<&Value>,
    ) -> CommandResult<Option<Value>> {
        let payload = body.map(serde_json::to_vec).transpose().map_err(|e| {
            CommandError::new(
                codes::INTERNAL,
                format!("could not write that event out for {}: {e}", self.writer),
            )
        })?;
        let (method, payload) = (&method, &payload);
        waiting_out_limits(|| async move {
            let mut request = http::client()?.request(method.clone(), url).bearer_auth(token);
            for &(name, value) in self.headers {
                request = request.header(name, value);
            }
            if let Some(payload) = payload {
                request = request
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(payload.clone());
            }
            let response = request.send().await.map_err(|e| {
                // `reqwest`'s own text names the address it was asking.
                CommandError::new(
                    http::transport_code(&e),
                    format!("could not reach {}: {}", self.name, http::strip_url(&e.to_string())),
                )
            })?;
            let status = response.status().as_u16();
            let after = retry_after_delay(response.headers());
            // Capped: an error body is read in full to be quoted from, and a
            // server that never stops sending one would otherwise be read
            // into memory without limit.
            let answer = http::read_capped(response, MAX_API_BYTES, || {
                format!("{} answer was larger than this app will read", self.possessive)
            })
            .await?;
            if (self.rate_limited)(status, &answer) {
                let gave_up = CommandError::new(codes::RATE_LIMITED, (self.gave_up)(status));
                return Ok(Step::Wait { after, gave_up });
            }
            if !(200..300).contains(&status) {
                return Err(self.refusal(method, status, &answer));
            }
            if answer.iter().all(u8::is_ascii_whitespace) {
                return Ok(Step::Done(None));
            }
            serde_json::from_slice(&answer).map(|value| Step::Done(Some(value))).map_err(|e| {
                CommandError::new(
                    codes::NETWORK,
                    format!("could not read {} answer: {e}", self.possessive),
                )
            })
        })
        .await
    }

    /// A non-2xx answer to `method`, as the code and sentence the writing
    /// modules' "Which failure is which" gives it.
    pub(super) fn refusal(&self, method: &Method, status: u16, answer: &[u8]) -> CommandError {
        let because = says(answer).map(|reason| format!(": {reason}")).unwrap_or_default();
        let (product, place) = (self.product, self.place);
        match status {
            401 => CommandError::new(
                codes::FORBIDDEN,
                format!("{} refused this account's credential", self.signer),
            ),
            400 => CommandError::new(
                codes::INVALID,
                format!("{product} would not take that event{because}"),
            ),
            403 => CommandError::new(
                codes::INVALID,
                format!("{product} would not let you {}{because}", doing(method)),
            ),
            404 | 410 if method.as_str() == "POST" => CommandError::new(
                codes::NOT_FOUND,
                format!("that calendar is no longer {place}; refresh your calendars"),
            ),
            404 | 410 => gone(),
            409 | 412 => CommandError::new(
                codes::CONFLICT,
                format!(
                    "that event changed {place} while it was being saved; refresh it and try again"
                ),
            ),
            _ => CommandError::new(codes::NETWORK, format!("{} answered {status}", self.name)),
        }
    }
}

/// What one try at a request came to.
pub(super) enum Step<T> {
    Done(T),
    /// The server said to slow down: how long it named, if it did, and what
    /// to report if it has said so too often to wait out.
    Wait {
        after: Option<Duration>,
        gave_up: CommandError,
    },
}

/// Ask with `attempt` until it is done, waiting out each rate limit on
/// [`calendar_after_retry_after`]'s schedule, or for as long as the server
/// asked, until that schedule gives up.
pub(super) async fn waiting_out_limits<T, F>(mut attempt: impl FnMut() -> F) -> CommandResult<T>
where
    F: Future<Output = CommandResult<Step<T>>>,
{
    let policy = calendar_after_retry_after();
    let mut tried = 0u32;
    loop {
        tried += 1;
        match attempt().await? {
            Step::Done(value) => return Ok(value),
            Step::Wait { after, gave_up } => {
                if policy.gives_up_after(tried) {
                    return Err(gave_up);
                }
                sleep(after.unwrap_or_else(|| policy.delay_for(tried))).await;
            }
        }
    }
}

fn doing(method: &Method) -> &'static str {
    match method.as_str() {
        "POST" => "add that event",
        "DELETE" => "delete that event",
        "GET" => "open that event",
        _ => "change that event",
    }
}

/// The server's own sentence for a refusal -- `error.message`, which both
/// APIs use -- when it gave one. It names the calendar's or the mailbox's
/// rule, never the request's credential.
fn says(answer: &[u8]) -> Option<String> {
    let parsed: Value = serde_json::from_slice(answer).ok()?;
    let message = parsed.pointer("/error/message")?.as_str()?.trim();
    (!message.is_empty()).then(|| message.to_string())
}

pub(super) fn gone() -> CommandError {
    CommandError::new(codes::NOT_FOUND, "that event is no longer on the calendar; refresh it")
}
