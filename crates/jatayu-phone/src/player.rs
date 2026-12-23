//! **The phone's own audio player**: a podcast or a recording played by the
//! system's player and not by the page, so it goes on with the phone locked
//! and starts again from the headphones or the lock screen after any pause.
//! See `docs/plans/native-player.md`.
//!
//! One contract, two implementations: `ios/Sources/AudioPlayer.swift`
//! (`AVPlayer`) and `android/.../AudioPlayer.kt` (`ExoPlayer`). The native
//! side only plays: it holds one item, does as it is told, answers the
//! system's own controls at once by itself, and says through the watcher what
//! it is doing. What was heard, what is reported and what plays next are the
//! shell's (`jatayu-app/src/phone/player`).
//!
//! It is given no address to play from. It asks for each piece of the file
//! ([`PlayerEvent::Read`]) and is answered with [`Phone::player_bytes`].

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{
    Runtime,
    ipc::{Channel, InvokeResponseBody},
};

use crate::{NO_ARGS, Phone, Result};

/// The most one [`PlayerEvent::Read`] may ask for.
pub const MAX_READ: u64 = 512 * 1024;

/// What to play, and how to begin.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerLoad {
    /// Names this load. Every event says which one it is about, so that one
    /// from the item before is known for what it is.
    pub key: String,
    /// The file, as [`PlayerEvent::Read`] asks for it.
    pub file: String,
    pub title: String,
    /// The show, the folder.
    pub source: String,
    /// How long it is, when that is known before the file is read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub start_ms: u64,
    /// Play as soon as it can; otherwise load, and wait for a play.
    pub play: bool,
    pub speed: f64,
    /// From 0 to 1.
    pub volume: f64,
    /// How far the system's skip buttons go.
    pub skip_back_ms: u64,
    pub skip_forward_ms: u64,
    /// Whether the system may offer Next.
    pub has_next: bool,
}

/// What the native player says. `key` is the load it is about.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlayerEvent {
    /// What it is doing: at every change, and every half second of playing.
    State {
        key: String,
        position_ms: u64,
        /// Absent until the file's length is known.
        #[serde(default)]
        duration_ms: Option<u64>,
        /// It is meant to be playing (sound, or waiting for data).
        playing: bool,
        /// It is meant to be playing and has nothing to play yet.
        buffering: bool,
    },
    /// The system's controls moved it: skip, or the scrubber. Never sent for
    /// a seek the shell asked for.
    Seeked { key: String, from_ms: u64, to_ms: u64 },
    /// Played to the end.
    Ended { key: String },
    /// It cannot play this.
    Failed { key: String, reason: PlayerFailure, message: String },
    /// The system's Next was pressed.
    Next { key: String },
    /// Bytes `start..start + len` of `file` (fewer at its end), at most
    /// [`MAX_READ`]. Answered with [`Phone::player_bytes`] and this `request`.
    Read { request: u64, file: String, start: u64, len: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerFailure {
    /// The bytes could not be had.
    Read,
    /// Not a kind of file this phone's player can play, or a damaged one.
    Unsupported,
}

/// A piece of a file, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerBytes {
    pub request: u64,
    /// The whole file's length.
    pub total: u64,
    /// Its type, as the catalogue has it: `audio/mpeg`.
    pub mime: String,
    /// Standard base64, padded.
    pub data: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn event(body: &InvokeResponseBody) -> Option<PlayerEvent> {
    match body {
        InvokeResponseBody::Json(text) => serde_json::from_str(text).ok(),
        InvokeResponseBody::Raw(_) => None,
    }
}

impl<R: Runtime> Phone<R> {
    /// From now on call `on_event` with what the player says.
    pub async fn watch_player(
        &self,
        on_event: impl Fn(PlayerEvent) + Send + Sync + 'static,
    ) -> Result<()> {
        let channel = Channel::<Value>::new(move |body| {
            if let Some(said) = event(&body) {
                on_event(said);
            }
            Ok(())
        });
        let _: Value = self.run("watchPlayer", json!({ "handler": channel })).await?;
        Ok(())
    }

    /// Load an item in place of the one there.
    pub async fn player_load(&self, load: &PlayerLoad) -> Result<()> {
        let _: Value = self.run("playerLoad", load).await?;
        Ok(())
    }

    /// The picture beside the title on the lock screen, base64, for the item
    /// `key`; ignored when that is not what is loaded.
    pub async fn player_artwork(&self, key: &str, data: &str) -> Result<()> {
        let _: Value = self.run("playerArtwork", json!({ "key": key, "data": data })).await?;
        Ok(())
    }

    pub async fn player_play(&self) -> Result<()> {
        let _: Value = self.run("playerPlay", NO_ARGS).await?;
        Ok(())
    }

    pub async fn player_pause(&self) -> Result<()> {
        let _: Value = self.run("playerPause", NO_ARGS).await?;
        Ok(())
    }

    pub async fn player_seek(&self, ms: u64) -> Result<()> {
        let _: Value = self.run("playerSeek", json!({ "ms": ms })).await?;
        Ok(())
    }

    pub async fn player_speed(&self, speed: f64) -> Result<()> {
        let _: Value = self.run("playerSpeed", json!({ "speed": speed })).await?;
        Ok(())
    }

    /// From 0 to 1.
    pub async fn player_volume(&self, volume: f64) -> Result<()> {
        let _: Value = self.run("playerVolume", json!({ "volume": volume })).await?;
        Ok(())
    }

    /// Whether the system may offer Next.
    pub async fn player_has_next(&self, has_next: bool) -> Result<()> {
        let _: Value = self.run("playerHasNext", json!({ "hasNext": has_next })).await?;
        Ok(())
    }

    /// While `held`, the microphone is somebody else's (a conversation, a
    /// dictation): the player pauses, and the system's Play is refused.
    pub async fn player_hold(&self, held: bool) -> Result<()> {
        let _: Value = self.run("playerHold", json!({ "held": held })).await?;
        Ok(())
    }

    /// How far the system's skip buttons go from now on.
    pub async fn player_skip_lengths(&self, back_ms: u64, forward_ms: u64) -> Result<()> {
        let args = json!({ "backMs": back_ms, "forwardMs": forward_ms });
        let _: Value = self.run("playerSkipLengths", args).await?;
        Ok(())
    }

    /// Let go of the item and take the controls off the lock screen.
    /// `keep_session` when something else in the app is using the audio
    /// session, which an iPhone would otherwise stop with it.
    pub async fn player_unload(&self, keep_session: bool) -> Result<()> {
        let _: Value = self.run("playerUnload", json!({ "keepSession": keep_session })).await?;
        Ok(())
    }

    /// The answer to a [`PlayerEvent::Read`].
    pub async fn player_bytes(&self, bytes: &PlayerBytes) -> Result<()> {
        let _: Value = self.run("playerBytes", bytes).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_channel_says_what_the_native_side_sends() {
        let read = |text: &str| event(&InvokeResponseBody::Json(text.into()));
        assert_eq!(
            read(
                r#"{"kind":"state","key":"a","positionMs":1500,"playing":true,"buffering":false}"#
            ),
            Some(PlayerEvent::State {
                key: "a".into(),
                position_ms: 1500,
                duration_ms: None,
                playing: true,
                buffering: false,
            })
        );
        assert_eq!(
            read(r#"{"kind":"seeked","key":"a","fromMs":1,"toMs":2}"#),
            Some(PlayerEvent::Seeked { key: "a".into(), from_ms: 1, to_ms: 2 })
        );
        assert_eq!(
            read(r#"{"kind":"ended","key":"a"}"#),
            Some(PlayerEvent::Ended { key: "a".into() })
        );
        assert_eq!(
            read(r#"{"kind":"next","key":"a"}"#),
            Some(PlayerEvent::Next { key: "a".into() })
        );
        assert_eq!(
            read(r#"{"kind":"failed","key":"a","reason":"unsupported","message":"no"}"#),
            Some(PlayerEvent::Failed {
                key: "a".into(),
                reason: PlayerFailure::Unsupported,
                message: "no".into(),
            })
        );
        assert_eq!(
            read(r#"{"kind":"read","request":7,"file":"f","start":10,"len":20}"#),
            Some(PlayerEvent::Read { request: 7, file: "f".into(), start: 10, len: 20 })
        );
        assert_eq!(read("nonsense"), None);
    }

    #[test]
    fn a_load_is_what_the_native_side_reads() {
        let load = PlayerLoad {
            key: "k".into(),
            file: "f".into(),
            title: "T".into(),
            source: "S".into(),
            duration_ms: None,
            start_ms: 5,
            play: true,
            speed: 1.5,
            volume: 1.0,
            skip_back_ms: 15_000,
            skip_forward_ms: 30_000,
            has_next: false,
        };
        assert_eq!(
            serde_json::to_value(&load).unwrap(),
            json!({
                "key": "k", "file": "f", "title": "T", "source": "S", "startMs": 5,
                "play": true, "speed": 1.5, "volume": 1.0, "skipBackMs": 15000,
                "skipForwardMs": 30000, "hasNext": false,
            })
        );
    }
}
