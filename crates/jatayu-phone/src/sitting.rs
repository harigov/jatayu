//! A session done step by step, on the lock screen: a Live Activity on an
//! iPhone, an ongoing notification on Android.
//!
//! The shell hands over the cards from the current step on
//! ([`Phone::show_sitting`]), and the native side moves through them by itself
//! as Done and Skip are pressed, with the app asleep or gone. What was pressed
//! is queued there until the shell has applied it and says so
//! ([`Phone::sitting_presses`], [`Phone::sitting_presses_done`]).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{Runtime, ipc::Channel};

use crate::{NO_ARGS, Phone, Result};

/// A button pressed on the lock screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SittingPressKind {
    Done,
    Skip,
    /// More time on the clock.
    More,
}

/// A press waiting in the native queue.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SittingPress {
    /// An id of its own, so that applying it twice does it once.
    pub op: String,
    /// When it was pressed, in RFC 3339.
    pub at: String,
    pub sitting: String,
    #[serde(rename = "type")]
    pub kind: SittingPressKind,
    pub step: Option<u32>,
    pub reps: Option<u32>,
    pub seconds: Option<i32>,
}

#[derive(Deserialize)]
struct Queued {
    presses: Vec<SittingPress>,
}

#[derive(Serialize)]
struct ShowArgs<C> {
    cards: C,
}

#[derive(Serialize)]
struct DoneArgs<'a> {
    ops: &'a [String],
}

impl<R: Runtime> Phone<R> {
    /// Show the session on the lock screen, or change what is shown. `cards`
    /// is `jatayu_core::sitting::SittingCards`.
    pub async fn show_sitting(&self, cards: impl Serialize) -> Result<()> {
        let _: Value = self.run("showSitting", ShowArgs { cards }).await?;
        Ok(())
    }

    /// Take the session off the lock screen.
    pub async fn hide_sitting(&self) -> Result<()> {
        let _: Value = self.run("hideSitting", NO_ARGS).await?;
        Ok(())
    }

    /// What was pressed and has not been acknowledged, oldest first.
    pub async fn sitting_presses(&self) -> Result<Vec<SittingPress>> {
        let queued: Queued = self.run("sittingPresses", NO_ARGS).await?;
        Ok(queued.presses)
    }

    /// Drop these presses from the queue.
    pub async fn sitting_presses_done(&self, ops: &[String]) -> Result<()> {
        let _: Value = self.run("sittingPressesDone", DoneArgs { ops }).await?;
        Ok(())
    }

    /// From now on call `on_press` when a press has been queued while the app
    /// runs. Called once, as the app starts.
    pub async fn watch_sitting(&self, on_press: impl Fn() + Send + Sync + 'static) -> Result<()> {
        let channel = Channel::<Value>::new(move |_| {
            on_press();
            Ok(())
        });
        let _: Value = self.run("watchSitting", serde_json::json!({ "handler": channel })).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_queue_is_read_as_both_phones_write_it() {
        let queued: Queued = serde_json::from_str(
            r#"{"presses":[{"op":"o1","at":"2026-12-28T18:24:03Z","sitting":"s1",
                "type":"done","step":5,"reps":4},
                {"op":"o2","at":"2026-12-28T18:25:00Z","sitting":"s1","type":"more",
                "step":6,"seconds":30}]}"#,
        )
        .unwrap();
        assert_eq!(queued.presses[0].kind, SittingPressKind::Done);
        assert_eq!((queued.presses[0].step, queued.presses[0].reps), (Some(5), Some(4)));
        assert_eq!(queued.presses[1].kind, SittingPressKind::More);
        assert_eq!(queued.presses[1].seconds, Some(30));
    }
}
