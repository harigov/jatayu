//! The one HTTP client rig is handed, and what it writes into a chat request
//! on the way out: the prompt-cache breakpoints, Anthropic's dialect,
//! OpenRouter's privacy and a turn's pictures. See [`CacheMarks`].

use super::dialect::Dialect;
use super::meter::{Probe, SseTap, counts_from_body, quota_error};
use super::pool::{PLAIN, Shared, sent_once_more, shared_for};
use bytes::Bytes;
use futures::StreamExt;
use jatayu_core::usage::{Counts, Meter};
use rig_agent::core::http_client::sse::BoxedStream;
use rig_agent::core::http_client::{
    self, HttpClientExt, LazyBody, MultipartForm, Request, Response, StreamingResponse,
};
use rig_agent::core::wasm_compat::WasmCompatSend;

/// rig's HTTP client, writing prompt-cache breakpoints into a conversation's
/// chat requests when its provider wants them.
///
/// Most providers cache on their own, from the start of a request up to the
/// first thing that differs from one they have seen: OpenAI, DeepSeek, Z.ai's
/// GLM, xAI, Moonshot, and Gemini 2.5 and later. All they need is a request
/// that starts the same way each time, which is `system_prompt`'s and
/// `turn_note`'s business, not this one's. Anthropic's Claude, and Qwen on
/// Alibaba, cache nothing unless the request marks where a cacheable part
/// ends -- a `cache_control` on a content block -- and reading a request
/// that does not costs the full price every turn.
///
/// So the marks go where somebody reads them, which is decided once, from
/// the endpoint and the model, when the connection is opened:
///
/// - a Claude model, wherever it is served -- only a gateway that speaks
///   Anthropic's dialect serves one under that name;
/// - anything sent to OpenRouter, which passes them to the providers that
///   want them, translates them for OpenAI's newest models and lets the
///   rest cache as they would have -- except Gemini, which reads only the
///   last mark, the turn's own message, and so would be made to write a
///   cache every turn that the next turn cannot use;
/// - anything sent to Alibaba's own endpoints, which is Qwen.
///
/// Not to OpenAI, DeepSeek or Z.ai directly, whose own APIs have no such
/// field, cache without one, and may refuse a field they do not know -- and
/// not to a model on this machine, which has no cache to fill. Where nothing
/// is marked, a request goes as it came, unread.
///
/// See [`mark_cache_breakpoints`](super::mark_cache_breakpoints) for where they go.
#[derive(Clone, Debug)]
pub struct CacheMarks {
    /// The client its requests go out on, looked up for each one.
    shared: &'static Shared,
    /// What its address wants done to a chat request.
    dialect: Dialect,
    /// Where this connection's chat requests are counted, when it is the
    /// server's shared model a person is using rather than their own.
    ///
    /// Counted here, in the one place every chat request leaves from, and
    /// not in the request's own parameters: those are set once and a second
    /// setting replaces the first, so a tag put there would silently undo
    /// the model's temperature and effort. `None` -- a personal install, or a
    /// person's own key -- leaves requests and answers exactly as they were,
    /// unread.
    meter: Option<Meter>,
}

impl Default for CacheMarks {
    fn default() -> Self {
        Self { shared: &PLAIN, dialect: Dialect::default(), meter: None }
    }
}

impl CacheMarks {
    /// The marks for a conversation with `model` at `endpoint`.
    pub fn for_conversation(endpoint: &str, model: &str) -> Self {
        Self {
            shared: shared_for(endpoint),
            dialect: Dialect::conversation(endpoint, model),
            meter: None,
        }
    }

    /// A connection that marks nothing, to `endpoint`: what a one-shot
    /// request goes out on.
    pub(super) fn unmarked(endpoint: &str) -> Self {
        Self { shared: shared_for(endpoint), dialect: Dialect::one_shot(endpoint), meter: None }
    }

    /// These marks, counting their chat requests against `meter` if there
    /// is one.
    pub(super) fn metered(mut self, meter: Option<Meter>) -> Self {
        self.meter = meter;
        self
    }

    /// The meter, if this request is one that is counted: a chat request on
    /// a metered connection.
    fn meter_for(&self, path: &str) -> Option<Meter> {
        self.meter.clone().filter(|_| path.ends_with("/chat/completions"))
    }

    /// `req`, with its breakpoints written in if this connection marks and
    /// it is a chat request. Anything else -- or a body that is not JSON --
    /// goes as it came.
    pub(super) fn marked<T: Into<Bytes>>(&self, req: Request<T>) -> Request<Bytes> {
        let (mut parts, body) = req.into_parts();
        let body: Bytes = body.into();
        let Some(json) = self.dialect.rewrite(&parts.uri, &body) else {
            return Request::from_parts(parts, body);
        };
        // The length changed; reqwest works it out again from the body.
        parts.headers.remove(http::header::CONTENT_LENGTH);
        let body = serde_json::to_vec(&json).map(Bytes::from).unwrap_or(body);
        Request::from_parts(parts, body)
    }
}

impl HttpClientExt for CacheMarks {
    fn send<T, U>(
        &self,
        req: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + WasmCompatSend + 'static
    where
        T: Into<Bytes>,
        T: WasmCompatSend,
        U: From<Bytes>,
        U: WasmCompatSend + 'static,
    {
        let shared = self.shared;
        let meter = self.meter_for(req.uri().path());
        let req = self.marked(req);
        async move {
            let Some(meter) = meter else {
                return sent_once_more(shared, req, |client, req| async move {
                    client.send::<Bytes, U>(req).await
                })
                .await;
            };
            let probe = Probe::of(req.body());
            if let Err(refused) = meter.admit(probe.heavy) {
                return Err(quota_error(refused));
            }
            match sent_once_more(shared, req, |client, req| async move {
                client.send::<Bytes, Bytes>(req).await
            })
            .await
            {
                Ok(response) => {
                    let (parts, body) = response.into_parts();
                    let body: LazyBody<U> = Box::pin(async move {
                        let bytes = body.await?;
                        meter.record(&counts_from_body(&bytes, &probe));
                        Ok(U::from(bytes))
                    });
                    Ok(Response::from_parts(parts, body))
                }
                Err(error) => {
                    meter.record(&Counts { requests: 1, ..Counts::default() });
                    Err(error)
                }
            }
        }
    }

    fn send_multipart<U>(
        &self,
        req: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + WasmCompatSend + 'static
    where
        U: From<Bytes>,
        U: WasmCompatSend + 'static,
    {
        sent_once_more(self.shared, req, |client, req| async move {
            client.send_multipart::<U>(req).await
        })
    }

    fn send_streaming<T>(
        &self,
        req: Request<T>,
    ) -> impl Future<Output = http_client::Result<StreamingResponse>> + WasmCompatSend
    where
        T: Into<Bytes> + WasmCompatSend,
    {
        let shared = self.shared;
        let meter = self.meter_for(req.uri().path());
        let req = self.marked(req);
        async move {
            let Some(meter) = meter else {
                return sent_once_more(shared, req, |client, req| async move {
                    client.send_streaming(req).await
                })
                .await;
            };
            let probe = Probe::of(req.body());
            if let Err(refused) = meter.admit(probe.heavy) {
                return Err(quota_error(refused));
            }
            match sent_once_more(shared, req, |client, req| async move {
                client.send_streaming(req).await
            })
            .await
            {
                Ok(response) => {
                    let mut tap = SseTap::new(meter, probe);
                    Ok(response.map(|body| {
                        let counted = body.inspect(move |item| {
                            if let Ok(bytes) = item {
                                tap.feed(bytes);
                            }
                        });
                        let counted: BoxedStream = Box::pin(counted);
                        counted
                    }))
                }
                Err(error) => {
                    meter.record(&Counts { requests: 1, ..Counts::default() });
                    Err(error)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::meter::tests::{Tally, meter};
    use crate::llm::pool::tests::model_server;
    use crate::llm::pool::{built, direct};
    use std::time::Duration;

    #[test]
    fn only_a_chat_request_on_a_metered_connection_is_counted() {
        let tally = std::sync::Arc::new(Tally::default());
        let plain = CacheMarks::default();
        assert!(plain.meter_for("/v1/chat/completions").is_none());
        let metered = CacheMarks::default().metered(Some(meter(&tally)));
        assert!(metered.meter_for("/v1/chat/completions").is_some());
        assert!(metered.meter_for("/v1/models").is_none());
    }

    /// A request whose connection breaks after it was written -- the provider
    /// may have it, and be working on it -- is not sent a second time: the
    /// failure is handed back rather than paid for twice. (A connection that
    /// went stale across a sleep is never used: the client is built afresh
    /// after one, see `a_client_is_built_again_after_a_sleep_or_a_long_wait`.)
    /// A connection that cannot be opened at all is tried once more, on a
    /// client built afresh.
    #[tokio::test]
    async fn a_request_cut_off_after_it_was_sent_is_not_sent_again() {
        use std::sync::atomic::Ordering;
        static OURS: Shared = Shared::new(direct);
        let (endpoint, accepted) = model_server(true).await;
        let marks = CacheMarks { shared: &OURS, dialect: Dialect::default(), meter: None };
        let within = |what| tokio::time::timeout(Duration::from_secs(20), what);
        let ask = || {
            Request::builder()
                .method("POST")
                .uri(format!("{endpoint}/chat/completions"))
                .body(Bytes::from_static(b"{}"))
                .unwrap()
        };

        let sent = within(marks.send::<Bytes, Bytes>(ask())).await.unwrap().expect("answered");
        assert_eq!(sent.into_body().await.unwrap(), "ok");
        tokio::time::sleep(Duration::from_millis(100)).await;
        // The server reads this one whole, then hangs up without answering.
        assert!(within(marks.send::<Bytes, Bytes>(ask())).await.unwrap().is_err());
        assert_eq!(accepted.load(Ordering::SeqCst), 1, "not sent again on a new connection");

        // Nobody there at all: tried twice, and the failure handed back.
        let (_, before) = OURS.get().unwrap();
        let gone = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap()
        };
        let req = Request::builder().uri(format!("http://{gone}/v1/models")).body(Bytes::new());
        assert!(within(marks.send::<Bytes, Bytes>(req.unwrap())).await.unwrap().is_err());
        assert_eq!(OURS.get().unwrap().1, before + 1, "the second try on a client built afresh");
    }

    /// A client that cannot be built is not replaced by a plain one, which
    /// would follow redirects anywhere and resolve to any address: nothing
    /// is sent, and the failure says why.
    #[tokio::test]
    async fn a_client_that_cannot_be_built_sends_nothing() {
        use std::sync::atomic::Ordering;
        static OURS: Shared = Shared::new(|| built(reqwest::Client::builder().user_agent("\n")));
        let (endpoint, accepted) = model_server(false).await;
        let marks = CacheMarks { shared: &OURS, dialect: Dialect::default(), meter: None };
        let req = Request::builder().uri(format!("{endpoint}/models")).body(Bytes::new());

        let failed = match marks.send::<Bytes, Bytes>(req.unwrap()).await {
            Ok(_) => panic!("sent on a client that could not be built"),
            Err(failed) => failed,
        };

        assert!(failed.to_string().contains("could not start the fetcher"), "{failed}");
        assert_eq!(accepted.load(Ordering::SeqCst), 0, "nothing reached the server");
    }
}
