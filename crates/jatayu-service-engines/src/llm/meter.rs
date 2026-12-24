//! What a chat request on a metered connection costs: read from the answer's
//! `usage`, streamed or whole, and guessed at where there is none.

use jatayu_core::usage::{Counts, Meter, QuotaReached};
use rig_agent::core::http_client;
use serde_json::Value;

/// A refusal to start a request, in the one shape rig lets through: an
/// error from the HTTP client, which it turns into text and puts in the
/// turn's error. The text carries [`jatayu_core::usage::QUOTA_MARK`], which is
/// how [`friendly`] and the scheduler know it for what it is.
pub(super) fn quota_error(refused: QuotaReached) -> http_client::Error {
    http_client::Error::Instance(Box::new(refused))
}

/// What a chat request says about itself that the meter needs: whether it
/// asks for the most thinking, and a rough size for when the answer does
/// not say how much it cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Probe {
    /// The request's reasoning effort is `xhigh` or `max`: a night's dream,
    /// which the administrator can cap apart from everything else. Read from
    /// the request and not from the model's settings, because a turn raises
    /// its effort after the connection was opened.
    pub(super) heavy: bool,
    /// The request's body in bytes over four: a token's worth, near enough.
    est_in: u64,
}

impl Probe {
    pub(super) fn of(body: &[u8]) -> Self {
        #[derive(serde::Deserialize)]
        struct Head {
            #[serde(default)]
            reasoning_effort: Option<String>,
        }
        let heavy = serde_json::from_slice::<Head>(body)
            .ok()
            .and_then(|head| head.reasoning_effort)
            .is_some_and(|effort| matches!(effort.as_str(), "xhigh" | "max"));
        Self { heavy, est_in: body.len() as u64 / 4 }
    }
}

/// What a provider's `usage` object adds up to, for a request that was
/// `probe`.
///
/// Prompt tokens that were read from the provider's cache are counted apart
/// from fresh ones, because they cost a tenth as much; reasoning tokens are
/// already inside the completion count. `cost` is what OpenRouter reports in
/// dollars, kept for the administrator to look at and not capped.
fn counts_from_usage(usage: &Value, probe: &Probe) -> Counts {
    let number = |value: &Value| value.as_u64().unwrap_or(0);
    let prompt = number(&usage["prompt_tokens"]);
    let cached = number(&usage["prompt_tokens_details"]["cached_tokens"]).min(prompt);
    let mut counts = Counts {
        requests: 1,
        input_tokens: prompt - cached,
        cached_tokens: cached,
        output_tokens: number(&usage["completion_tokens"]),
        cost_micros: usage["cost"]
            .as_f64()
            .filter(|cost| cost.is_finite() && *cost > 0.0)
            .map_or(0, |cost| (cost * 1_000_000.0).round() as u64),
        ..Counts::default()
    };
    if probe.heavy {
        counts.heavy_units = counts.chat_units();
    }
    counts
}

/// A request whose answer did not say what it cost -- a compatible server
/// that sends no `usage`, a stream cut off before its last chunk -- counted
/// by its size and by how much came back, and marked as a guess.
fn counts_estimated(probe: &Probe, output: u64) -> Counts {
    let mut counts = Counts {
        requests: 1,
        input_tokens: probe.est_in,
        output_tokens: output,
        estimated: 1,
        ..Counts::default()
    };
    if probe.heavy {
        counts.heavy_units = counts.chat_units();
    }
    counts
}

/// What a whole (not streamed) chat answer adds up to.
pub(super) fn counts_from_body(body: &[u8], probe: &Probe) -> Counts {
    match serde_json::from_slice::<Value>(body) {
        Ok(json) if json["usage"].is_object() => counts_from_usage(&json["usage"], probe),
        _ => counts_estimated(probe, body.len() as u64 / 4),
    }
}

/// The longest line of a streamed answer the tap reads. A line past it is a
/// chunk this never needed -- a picture, say -- and is skipped rather than
/// held.
const TAP_LINE_LIMIT: usize = 64 * 1024;

/// Watches a streamed chat answer go by, to find the `usage` the provider
/// sends in the last chunk, and counts the request when the stream is
/// dropped -- finished, failed, or abandoned by a person who stopped the
/// turn, which is why it is counted here and not at the end.
pub(super) struct SseTap {
    meter: Meter,
    probe: Probe,
    /// The line being read, up to [`TAP_LINE_LIMIT`].
    line: Vec<u8>,
    /// The line being read is over the limit and is being skipped.
    skipping: bool,
    /// `data:` lines seen: a token each, near enough, for an estimate.
    data_lines: u64,
    /// The last `usage` object the stream carried.
    usage: Option<Value>,
}

impl SseTap {
    pub(super) fn new(meter: Meter, probe: Probe) -> Self {
        Self { meter, probe, line: Vec::new(), skipping: false, data_lines: 0, usage: None }
    }

    /// Read a piece of the stream, which may end anywhere in a line.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if byte == b'\n' {
                self.end_line();
            } else if self.skipping {
                continue;
            } else if self.line.len() >= TAP_LINE_LIMIT {
                self.skipping = true;
                self.line.clear();
            } else {
                self.line.push(byte);
            }
        }
    }

    fn end_line(&mut self) {
        if !self.skipping {
            self.read_line();
        }
        self.line.clear();
        self.skipping = false;
    }

    fn read_line(&mut self) {
        let Ok(line) = std::str::from_utf8(&self.line) else { return };
        let Some(data) = line.strip_prefix("data:") else { return };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            return;
        }
        self.data_lines += 1;
        // Only a chunk that names `usage` is worth parsing; most do not.
        if !data.contains("\"usage\"") {
            return;
        }
        if let Ok(mut json) = serde_json::from_str::<Value>(data)
            && json["usage"].is_object()
        {
            self.usage = Some(json["usage"].take());
        }
    }

    /// What the stream adds up to, as far as it got.
    fn counts(&mut self) -> Counts {
        // A last line the stream ended without a newline for.
        if !self.line.is_empty() && !self.skipping {
            self.read_line();
            self.line.clear();
        }
        match &self.usage {
            Some(usage) => counts_from_usage(usage, &self.probe),
            None => counts_estimated(&self.probe, self.data_lines),
        }
    }
}

impl Drop for SseTap {
    fn drop(&mut self) {
        let counts = self.counts();
        self.meter.record(&counts);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::llm::friendly;
    use std::sync::Mutex;

    // ---- what the meter reads ---------------------------------------------

    /// Counts what it is told, and refuses when asked to.
    #[derive(Default)]
    pub(in crate::llm) struct Tally {
        seen: Mutex<Counts>,
        refuse: bool,
    }

    impl jatayu_core::usage::UsageSink for Tally {
        fn admit(
            &self,
            _: &jatayu_core::id::UserId,
            kind: jatayu_core::usage::Kind,
            _: bool,
        ) -> Result<(), QuotaReached> {
            if self.refuse {
                return Err(QuotaReached {
                    kind,
                    metric: jatayu_core::usage::Metric::Units,
                    used: 1,
                    cap: 1,
                    resets_at: "2026-12-01T00:00:00Z".into(),
                });
            }
            Ok(())
        }
        fn record(&self, _: &jatayu_core::id::UserId, _: jatayu_core::usage::Kind, c: &Counts) {
            self.seen.lock().unwrap().add(c);
        }
        fn summary(&self, _: &jatayu_core::id::UserId) -> jatayu_core::usage::UsageSummary {
            Default::default()
        }
    }

    pub(in crate::llm) fn meter(tally: &std::sync::Arc<Tally>) -> Meter {
        Meter::new(tally.clone(), jatayu_core::id::UserId::new(), jatayu_core::usage::Kind::Medium)
    }

    fn probe(heavy: bool) -> Probe {
        Probe { heavy, est_in: 100 }
    }

    #[test]
    fn a_request_is_heavy_only_at_the_two_highest_efforts() {
        let at = |effort: &str| {
            Probe::of(format!(r#"{{"model":"m","reasoning_effort":"{effort}"}}"#).as_bytes())
        };
        assert!(at("xhigh").heavy);
        assert!(at("max").heavy);
        assert!(!at("high").heavy);
        assert!(!Probe::of(br#"{"model":"m"}"#).heavy);
        assert!(!Probe::of(b"not json").heavy);
        assert_eq!(Probe::of(&[b' '; 400]).est_in, 100);
    }

    #[test]
    fn usage_is_read_with_the_cached_part_apart() {
        let body = serde_json::json!({
            "usage": { "prompt_tokens": 1000, "completion_tokens": 50,
                       "prompt_tokens_details": { "cached_tokens": 600 }, "cost": 0.0123 }
        });
        let counts = counts_from_body(body.to_string().as_bytes(), &probe(false));
        assert_eq!(counts.requests, 1);
        assert_eq!(counts.input_tokens, 400);
        assert_eq!(counts.cached_tokens, 600);
        assert_eq!(counts.output_tokens, 50);
        assert_eq!(counts.cost_micros, 12_300);
        assert_eq!(counts.heavy_units, 0);
        assert_eq!(counts.estimated, 0);
        let heavy = counts_from_body(body.to_string().as_bytes(), &probe(true));
        assert_eq!(heavy.heavy_units, heavy.chat_units());
        assert_eq!(heavy.heavy_units, 400 + 50 + 60);
    }

    #[test]
    fn an_answer_with_no_usage_is_counted_as_a_guess() {
        let counts = counts_from_body(br#"{"choices":[]}"#, &probe(false));
        assert_eq!((counts.requests, counts.estimated, counts.input_tokens), (1, 1, 100));
        let broken = counts_from_body(&[b'x'; 40], &probe(false));
        assert_eq!((broken.estimated, broken.output_tokens), (1, 10));
        // More cached than prompt cannot make the input negative.
        let odd = serde_json::json!({ "usage": { "prompt_tokens": 5,
            "prompt_tokens_details": { "cached_tokens": 9 } } });
        assert_eq!(counts_from_body(odd.to_string().as_bytes(), &probe(false)).input_tokens, 0);
    }

    fn sse(chunks: &[&str]) -> String {
        chunks.iter().map(|c| format!("data: {c}\n\n")).collect()
    }

    #[test]
    fn a_stream_is_counted_from_its_last_chunk_wherever_the_bytes_were_cut() {
        let tally = std::sync::Arc::new(Tally::default());
        let stream = sse(&[
            r#"{"choices":[{"delta":{"content":"Hi"}}],"usage":null}"#,
            r#"{"choices":[],"usage":{"prompt_tokens":30,"completion_tokens":7}}"#,
            "[DONE]",
        ]);
        {
            let mut tap = SseTap::new(meter(&tally), probe(false));
            for piece in stream.as_bytes().chunks(7) {
                tap.feed(piece);
            }
        }
        let seen = *tally.seen.lock().unwrap();
        assert_eq!((seen.requests, seen.input_tokens, seen.output_tokens), (1, 30, 7));
        assert_eq!(seen.estimated, 0);
    }

    #[test]
    fn a_stream_cut_short_is_counted_when_it_is_dropped_and_marked_as_a_guess() {
        let tally = std::sync::Arc::new(Tally::default());
        {
            let mut tap = SseTap::new(meter(&tally), probe(true));
            tap.feed(sse(&[r#"{"choices":[{"delta":{"content":"a"}}]}"#, r#"{"x":1}"#]).as_bytes());
        }
        let seen = *tally.seen.lock().unwrap();
        assert_eq!((seen.requests, seen.estimated), (1, 1));
        assert_eq!((seen.input_tokens, seen.output_tokens), (100, 2));
        assert_eq!(seen.heavy_units, 102, "a heavy request is heavy even when guessed");
    }

    #[test]
    fn a_line_too_long_to_hold_is_skipped_and_the_next_is_read() {
        let tally = std::sync::Arc::new(Tally::default());
        {
            let mut tap = SseTap::new(meter(&tally), probe(false));
            tap.feed(format!("data: {}\n", "x".repeat(TAP_LINE_LIMIT + 10)).as_bytes());
            tap.feed(sse(&[r#"{"usage":{"prompt_tokens":3,"completion_tokens":1}}"#]).as_bytes());
        }
        let seen = *tally.seen.lock().unwrap();
        assert_eq!((seen.input_tokens, seen.output_tokens, seen.estimated), (3, 1, 0));
    }

    #[test]
    fn a_refusal_carries_the_mark_through_rig_and_reads_plainly() {
        let tally = std::sync::Arc::new(Tally { refuse: true, ..Tally::default() });
        let refused = meter(&tally).admit(false).unwrap_err();
        let text = format!("CompletionError: {}", quota_error(refused));
        assert!(jatayu_core::usage::is_quota_text(&text), "{text}");
        let said = friendly(&text);
        assert!(said.starts_with("Your share of the server's"), "{said}");
        assert!(!said.contains("quota_reached"), "{said}");
    }
}
