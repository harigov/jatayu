//! A turn that needs no model: somebody said where to go on their computer,
//! and it is known. [`crate::desk::places::at_once`] says when.
//!
//! It is a turn like any other but for who wrote the call: the gate judges it,
//! the thread keeps the call and what came of it, and the record of what
//! happened has its row.

use super::*;
use crate::desk::places::at_once::{Quick, read};
use crate::desk::places::judge::Verdict;
use crate::desk::places::tools::{self as places, GO, Here, SEND};

impl ConfirmGate {
    /// Do what `said` asks for, if it can be told without a model, and answer
    /// with what to say of it. `None`, with nothing done, leaves the turn to
    /// the model.
    pub(super) async fn at_once(
        &self,
        here: &Here,
        said: &str,
        went: bool,
        types: bool,
        mut stop: watch::Receiver<bool>,
    ) -> Option<Streamed> {
        let quick = read(here, said, went, types).await?;
        let doing = self.do_at_once(here, quick);
        // Dropped half way, it tells the desk to stop.
        let text = tokio::select! {
            said = doing => said?,
            _ = stop.wait_for(|stopped| *stopped) => {
                return Some(Streamed { text: String::new(), last: 0, stopped: true });
            }
        };
        (self.channel)(AgentEvent::Delta { text: text.clone() });
        Some(Streamed { text, last: 0, stopped: false })
    }

    async fn do_at_once(&self, here: &Here, quick: Quick) -> Option<String> {
        match quick {
            Quick::Go(arguments) => {
                if self.judged_place(GO, &arguments).await != Verdict::Run {
                    return None;
                }
                let going = places::asked(&arguments).ok()?;
                match places::go(here, &going).await {
                    Ok(came) => {
                        // Leave is the model's to ask for, and so is an
                        // application that is not open to be opened.
                        let text = places::said(&came)?;
                        self.ran_at_once(GO, arguments, places::told(&going, &came));
                        Some(text)
                    }
                    Err(why) => {
                        // It may know another way, and is told so that it
                        // does not try this one again.
                        here.service.state.places.failed(here.conversation, going, why);
                        None
                    }
                }
            }
            Quick::Send => {
                if self.judged_place(SEND, &Value::Null).await != Verdict::Run {
                    return None;
                }
                let gone = places::send(here).await.ok()?;
                self.ran_at_once(SEND, serde_json::json!({}), places::sent(gone));
                Some(places::said_sent(gone).to_string())
            }
            Quick::Dictate => {
                let ready = serde_json::json!({ "ok": true });
                self.ran_at_once(START_DICTATION, serde_json::json!({}), ready);
                Some("Go ahead.".to_string())
            }
        }
    }

    /// Keep a finished call as the gate keeps a model's.
    fn ran_at_once(&self, name: &str, arguments: Value, result: Value) {
        let id = format!("at-once-{}", MessageId::new());
        let mut line = summarise(name, &ToolOutput::json(result.clone()));
        if places::read_off_the_screen(name, &result) {
            line = marked_as_saved_words(&line);
        }
        (self.channel)(AgentEvent::ToolStarted {
            call_id: id.clone(),
            name: name.into(),
            arguments: arguments.clone(),
        });
        (self.channel)(AgentEvent::ToolFinished {
            call_id: id.clone(),
            name: name.into(),
            ok: true,
            summary: line.clone(),
            mail_link: None,
            files: Vec::new(),
            links: Vec::new(),
        });
        let did = activity::did(&self.vault, name, &arguments, &result, self.service.now());
        self.ledger.lock().unwrap().push(Ran {
            call: ToolCall { id, name: name.into(), arguments },
            outcome: Some(Ok(line)),
            ids: Vec::new(),
            saved_kind: None,
            mail_link: None,
            files: Vec::new(),
            links: Vec::new(),
            did,
        });
    }
}
