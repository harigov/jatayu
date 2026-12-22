//! Asking GNOME's Shell where our windows are, and to put them somewhere.
//!
//! The answers come from our own extension (`extensions/gnome`), which serves
//! `app.jatayu.Windows` on the Shell's connection to the session bus. It
//! speaks to a program about that program's windows and no others. An
//! extension from before it did, or none, is an ordinary desktop: the call
//! fails, and nothing is said about places.
//!
//! Positions are the Shell's own, whatever scale each monitor is at, so the
//! monitors here are described at a scale of 1, as a Mac's are.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Manager};
use tokio::sync::OnceCell;

use super::super::is_kept;
use super::Look;
use crate::panel::place::Screen;
use crate::windows::places::{Bounds, Monitors};

const BUS: &str = "org.gnome.Shell";
const PATH: &str = "/app/jatayu/Windows";
const INTERFACE: &str = "app.jatayu.Windows";

/// The Shell answers at once, that it cannot included, unless it is busy, as it
/// is while a session starts. The main window is waiting to open; but opened
/// without an answer it goes where the Shell likes, and is remembered there.
const TIMEOUT: Duration = Duration::from_secs(2);

/// What `Look` answers with, as JSON.
#[derive(Debug, Deserialize)]
struct Answer {
    screens: Vec<Monitor>,
    primary: usize,
    windows: Vec<Shown>,
}

#[derive(Debug, Deserialize)]
struct Monitor {
    bounds: Bounds,
    /// Less the top bar and the dock.
    work: Bounds,
}

#[derive(Debug, Deserialize)]
struct Shown {
    title: String,
    frame: Bounds,
}

impl Answer {
    fn monitors(&self) -> Monitors {
        let rect = |b: Bounds| (b.x, b.y, b.width.max(0) as u32, b.height.max(0) as u32);
        Monitors {
            screens: self
                .screens
                .iter()
                .map(|m| Screen::new(rect(m.bounds), rect(m.work), 1.0))
                .collect(),
            primary: self.primary,
        }
    }

    /// The frames of the windows titled in `titles`, by the label beside each.
    fn frames(&self, titles: &[(String, String)]) -> HashMap<String, Bounds> {
        titles
            .iter()
            .filter_map(|(label, title)| {
                let window = self.windows.iter().find(|w| &w.title == title)?;
                Some((label.clone(), window.frame))
            })
            .collect()
    }
}

async fn proxy() -> zbus::Result<&'static zbus::Proxy<'static>> {
    static PROXY: OnceCell<zbus::Proxy<'static>> = OnceCell::const_new();
    PROXY
        .get_or_try_init(|| async {
            let connection = zbus::Connection::session().await?;
            zbus::Proxy::new(&connection, BUS, PATH, INTERFACE).await
        })
        .await
}

/// Call `method`; `None` when nobody answers.
async fn call<B, R>(method: &'static str, body: &B) -> Option<R>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: serde::de::DeserializeOwned + zbus::zvariant::Type,
{
    let asked = async { proxy().await?.call::<_, _, R>(method, body).await };
    match tokio::time::timeout(TIMEOUT, asked).await {
        Ok(Ok(answer)) => Some(answer),
        Ok(Err(e)) => {
            tracing::debug!(error = %e, method, "GNOME Shell does not say where windows are");
            None
        }
        Err(_) => {
            tracing::info!(method, "GNOME Shell is too busy to say where windows are");
            None
        }
    }
}

pub(super) async fn look(app: &AppHandle) -> Option<Look> {
    let answer: String = call("Look", &()).await?;
    let answer: Answer = serde_json::from_str(&answer)
        .inspect_err(|e| tracing::warn!(error = %e, "GNOME Shell's answer makes no sense"))
        .ok()?;
    // The title is the only name a window has on both sides, and no two of
    // ours share one: the interface never changes it.
    let titles: Vec<(String, String)> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| is_kept(label))
        .filter_map(|(label, window)| Some((label, window.title().ok()?)))
        .collect();
    Some(Look { monitors: answer.monitors(), frames: answer.frames(&titles) })
}

/// Put the window called `title` at `x`, `y`: now, or as it appears. False if
/// there is nobody to do it.
pub(super) async fn place(title: &str, (x, y): (i32, i32), maximized: bool) -> bool {
    call::<_, ()>("Place", &(title, x, y, maximized)).await.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extensions_answer_is_read() {
        let answer: Answer = serde_json::from_str(
            r#"{"screens":[
                 {"bounds":{"x":0,"y":0,"width":1920,"height":1080},
                  "work":{"x":0,"y":32,"width":1920,"height":1048}},
                 {"bounds":{"x":1920,"y":0,"width":2560,"height":1440},
                  "work":{"x":1920,"y":0,"width":2560,"height":1440}}],
                "primary":1,
                "windows":[
                 {"title":"Jatayu","frame":{"x":10,"y":40,"width":1180,"height":780}},
                 {"title":"Todo \u2014 Jatayu","frame":{"x":2000,"y":90,"width":960,"height":720}}]}"#,
        )
        .unwrap();
        let monitors = answer.monitors();
        assert_eq!((monitors.screens.len(), monitors.primary), (2, 1));
        assert_eq!(monitors.screens[0].work.y, 32.0);
        let titles = [
            ("main".to_string(), "Jatayu".to_string()),
            ("app-todo".to_string(), "Todo \u{2014} Jatayu".to_string()),
            ("app-notes".to_string(), "Notes \u{2014} Jatayu".to_string()),
        ];
        let frames = answer.frames(&titles);
        assert_eq!(frames.len(), 2, "one that is not up yet is not guessed at");
        assert_eq!(frames["app-todo"].x, 2000);
    }
}
