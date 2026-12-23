//! What the phone's player does besides make sound: the rules, with nothing
//! of Tauri or the phone in them, so they are tested on a desktop.
//!
//! See `docs/plans/native-player.md`. The page's orders ([`PageOrder`]) and
//! the native player's events ([`Heard`]) go in; what to do about them comes
//! out ([`Act`]), in order. The deck keeps the clock nobody else can: the
//! page may be asleep, and is told the whole state ([`Snapshot`]) each time.
//!
//! The rules are `ui/src/lib/player.svelte.ts`'s own, for the player there
//! that the page runs itself, and are kept the same:
//!
//! 1. What was *heard* is the contiguous stretch played since the last
//!    report. A seek closes it, so a jump is never counted as listened to.
//! 2. Reports go in order, one after another.
//! 3. What comes next starts from what was heard to the end and nothing else.

use jatayu_core::id::FileId;
use jatayu_core::news::{ConsumeMode, ContentRef, Span};
use serde::{Deserialize, Serialize};

/// How much playing passes between two reports, in real time.
pub const REPORT_EVERY_MS: i64 = 15_000;
/// How far the position may move between two events and still be one stretch.
pub const GAP_MS: u64 = 5_000;
/// The shortest stretch worth writing down.
pub const MIN_HEARD_MS: u64 = 1_000;
/// The sleep timer's fade.
pub const FADE_MS: i64 = 10_000;

/// Something to play, as the page describes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    /// Names this playing of it, made up by the page: two plays of one
    /// episode have two.
    pub key: String,
    pub what: ContentRef,
    pub file_id: FileId,
    pub title: String,
    /// The show, the folder.
    #[serde(default)]
    pub source: String,
    /// The page's address for the picture (`jatayu://localhost/{blob}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artwork: Option<String>,
    #[serde(default)]
    pub start_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub speed: f64,
    /// Played from Up Next.
    #[serde(default)]
    pub from_queue: bool,
    /// Ads to step over by themselves when played into. Empty when the
    /// setting is off.
    #[serde(default)]
    pub skips: Vec<Span>,
}

/// What the page asks for. The page sends these in order and they are taken
/// in order.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PageOrder {
    /// Load `track` in place of what is there (whose progress is reported
    /// first), and play it or leave it paused at its start.
    Load {
        track: Track,
        play: bool,
        volume: f64,
        skip_back_ms: u64,
        skip_forward_ms: u64,
    },
    Play,
    Pause,
    /// Go to `ms`.
    Seek {
        ms: u64,
    },
    /// Step over `span`, counting it as heard.
    JumpOver {
        span: Span,
    },
    Speed {
        speed: f64,
    },
    /// From 0 to 1; 0 when muted.
    Volume {
        volume: f64,
    },
    /// What plays after this one, in order. Replaces what was said before.
    /// Empty when nothing should (autoplay off).
    Next {
        tracks: Vec<Track>,
    },
    /// The ads of the track `key`, found or changed since it was loaded.
    Skips {
        key: String,
        spans: Vec<Span>,
    },
    /// The sleep timer: a wall-clock instant (Unix ms), or the end of what is
    /// playing, or neither.
    Sleep {
        at_ms: Option<i64>,
        at_end: bool,
    },
    /// How far the system's skip buttons go: the setting changed.
    SkipLengths {
        back_ms: u64,
        forward_ms: u64,
    },
    /// Report what is loaded as finished where it is (a button), and stay.
    Finish,
    /// Report what has not been yet, and go on as before: the page is about
    /// to need it written down.
    Flush,
    /// Report, and let go of it.
    Unload,
}

/// What the native player said, less the reads: `jatayu_phone::PlayerEvent`,
/// kept here so these rules build where the plugin is not a dependency.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    State {
        key: String,
        position_ms: u64,
        duration_ms: Option<u64>,
        playing: bool,
        buffering: bool,
    },
    Seeked {
        key: String,
        from_ms: u64,
        to_ms: u64,
    },
    Ended {
        key: String,
    },
    Failed {
        key: String,
        failure: Failure,
    },
    Next {
        key: String,
    },
}

/// Why it could not play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    /// `read`, `unsupported` or `other`.
    pub reason: FailureReason,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FailureReason {
    Read,
    Unsupported,
    /// The phone did not do as it was told.
    Other,
}

/// `record_progress`'s `progress`: `jatayu_service`'s `ProgressReport`, which
/// is only read there, as it is written.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub what: ContentRef,
    pub mode: ConsumeMode,
    pub position_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard: Option<Span>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished: Option<bool>,
}

/// The whole of what the page draws.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// What is loaded; none when nothing is.
    pub track: Option<Track>,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub playing: bool,
    pub buffering: bool,
    /// Played to its end and nothing started after it; when (Unix ms), so a
    /// page that slept through it does not start something an hour later.
    pub ended_at: Option<i64>,
    /// Whether the end was the one a sleep timer waited for.
    pub slept: bool,
    pub failure: Option<Failure>,
    /// The sleep timer as it stands: gone once it has stopped the sound.
    pub sleep_at_ms: Option<i64>,
    pub sleep_at_end: bool,
    /// The ad last stepped over by itself, of this track.
    pub skipped: Option<Span>,
}

/// What to do, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Load it natively.
    Load {
        track: Track,
        play: bool,
        volume: f64,
        skip_back_ms: u64,
        skip_forward_ms: u64,
        has_next: bool,
    },
    Play,
    Pause,
    Seek(u64),
    Speed(f64),
    Volume(f64),
    HasNext(bool),
    SkipLengths {
        back_ms: u64,
        forward_ms: u64,
    },
    Hold(bool),
    Unload,
    /// Send this to the service, after every one before it.
    Report(Report),
    /// Tell the page the state ([`Deck::snapshot`]).
    Tell,
}

/// How near, before the place asked for, a told position counts as having
/// got there.
const LAND_BEFORE_MS: u64 = 1_500;
/// How long of playing is told before wherever the player is is believed,
/// when it never comes near the place asked for.
const LAND_WAIT_MS: i64 = 3_000;
/// How long after a pause of the deck's own the player may still say it is
/// playing, from before it heard of it.
const STALE_MS: i64 = 1_000;
/// How far the clock may have gone past an ad's start and still have played
/// into it (`ENTER_MS` in `ui/src/lib/topics.ts`).
const ENTER_MS: u64 = 3_000;

/// A place the player has been sent to and has not yet said it is at. Until
/// it does, what it tells is from before.
#[derive(Debug, Clone, Copy)]
struct Landing {
    target: u64,
    /// Where it was sent from; none for a load.
    from: Option<u64>,
    /// When it was first told to be playing since.
    since: Option<i64>,
}

impl Landing {
    fn reached(&self, ms: u64) -> bool {
        ms + LAND_BEFORE_MS >= self.target
            && ms <= self.target + GAP_MS
            // A short skip back leaves the old place inside that window.
            && self.from.is_none_or(|from| ms.abs_diff(self.target) <= ms.abs_diff(from))
    }
}

#[derive(Debug, Default)]
pub struct Deck {
    state: Snapshot,
    /// What plays after this one.
    next: Vec<Track>,
    volume: f64,
    skip_back_ms: u64,
    skip_forward_ms: u64,
    /// The stretch being played, from and to; none while none is.
    heard: Option<(u64, u64)>,
    /// Something has played, or moved, since the last report.
    unsent: bool,
    last_sent_at: i64,
    landing: Option<Landing>,
    /// When the deck last paused it.
    paused_at: Option<i64>,
    /// The last place seen, for the ads.
    last_at: Option<u64>,
    /// The ads already stepped over.
    done: Vec<Span>,
    held: bool,
    /// What is loaded has been played, or was asked to.
    started: bool,
    /// A play asked for while held.
    wants_play: bool,
    /// The deck moved on to what is loaded without being asked.
    by_itself: bool,
    /// The sleep timer has turned the player down.
    faded: bool,
}

impl Deck {
    /// The page asked for something, at `now` (Unix ms).
    pub fn order(&mut self, order: PageOrder, now: i64) -> Vec<Act> {
        let before = self.state.clone();
        // These are answered even when nothing the page sees has changed.
        let always =
            matches!(order, PageOrder::Load { .. } | PageOrder::Finish | PageOrder::Unload);
        let mut acts = Vec::new();
        match order {
            PageOrder::Load { track, play, volume, skip_back_ms, skip_forward_ms } => {
                self.volume = volume;
                self.skip_back_ms = skip_back_ms;
                self.skip_forward_ms = skip_forward_ms;
                self.load(track, play, now, &mut acts);
            }
            PageOrder::Play if self.held => self.wants_play = true,
            PageOrder::Play => self.play(now, &mut acts),
            PageOrder::Pause => {
                self.wants_play = false;
                if self.state.track.is_some() {
                    self.pause(now, &mut acts);
                }
            }
            PageOrder::Seek { ms } => {
                if self.state.track.is_some() {
                    self.report(None, false, now, &mut acts);
                    self.move_to(ms.min(self.longest()), &mut acts);
                }
            }
            PageOrder::JumpOver { span } => {
                if self.state.track.is_some() {
                    self.jump_over(span, now, &mut acts);
                }
            }
            PageOrder::Speed { speed } => {
                if let Some(track) = &mut self.state.track {
                    track.speed = speed;
                }
                acts.push(Act::Speed(speed));
            }
            PageOrder::Volume { volume } => {
                self.volume = volume;
                acts.push(Act::Volume(volume));
            }
            PageOrder::Next { tracks } => {
                let had = !self.next.is_empty();
                self.next = tracks;
                if had == self.next.is_empty() {
                    acts.push(Act::HasNext(!had));
                }
            }
            PageOrder::SkipLengths { back_ms, forward_ms } => {
                self.skip_back_ms = back_ms;
                self.skip_forward_ms = forward_ms;
                if self.state.track.is_some() {
                    acts.push(Act::SkipLengths { back_ms, forward_ms });
                }
            }
            PageOrder::Skips { key, spans } => {
                let loaded = self.state.track.iter_mut();
                if let Some(track) = loaded.chain(&mut self.next).find(|t| t.key == key) {
                    track.skips = spans;
                }
            }
            PageOrder::Sleep { at_ms, at_end } => {
                if at_ms != self.state.sleep_at_ms {
                    self.restore_volume(&mut acts);
                }
                self.state.sleep_at_ms = at_ms;
                self.state.sleep_at_end = at_end;
            }
            PageOrder::Finish => self.finish(now, &mut acts),
            PageOrder::Flush => self.report(None, true, now, &mut acts),
            PageOrder::Unload => {
                self.report(None, false, now, &mut acts);
                self.state = Snapshot {
                    sleep_at_ms: self.state.sleep_at_ms,
                    sleep_at_end: self.state.sleep_at_end,
                    ..Snapshot::default()
                };
                self.next.clear();
                self.heard = None;
                self.landing = None;
                self.wants_play = false;
                self.started = false;
                acts.push(Act::Unload);
            }
        }
        self.told(&before, always, acts)
    }

    /// The native player said something.
    pub fn heard(&mut self, heard: Heard, now: i64) -> Vec<Act> {
        let key = match &heard {
            Heard::State { key, .. }
            | Heard::Seeked { key, .. }
            | Heard::Ended { key }
            | Heard::Failed { key, .. }
            | Heard::Next { key } => key,
        };
        if self.state.track.as_ref().is_none_or(|t| t.key != *key) {
            return Vec::new();
        }
        let before = self.state.clone();
        let mut acts = Vec::new();
        match heard {
            Heard::State { position_ms, duration_ms, playing, buffering, .. } => {
                self.told_state(position_ms, duration_ms, playing, buffering, now, &mut acts);
            }
            Heard::Seeked { from_ms, to_ms, .. } => {
                // Where it says it was is only the place when the last one
                // asked for has been reached.
                let at = self.landing.is_none().then_some(from_ms);
                self.report(at, false, now, &mut acts);
                self.heard = None;
                self.landing = None;
                self.state.position_ms = to_ms;
                self.state.ended_at = None;
                self.unsent = true;
                self.last_at = Some(to_ms);
            }
            Heard::Ended { .. } => self.ended(now, &mut acts),
            Heard::Failed { failure, .. } => self.failed(failure, now, &mut acts),
            Heard::Next { .. } => {
                self.report(None, false, now, &mut acts);
                self.advance(now, &mut acts);
            }
        }
        self.told(&before, false, acts)
    }

    /// The microphone was taken (`true`) or given back by a conversation or
    /// a dictation. A play asked for meanwhile waits for it to be given back.
    pub fn hold(&mut self, held: bool, now: i64) -> Vec<Act> {
        if held == self.held {
            return Vec::new();
        }
        let before = self.state.clone();
        self.held = held;
        let mut acts = vec![Act::Hold(held)];
        if held {
            if self.state.playing {
                self.pause(now, &mut acts);
            }
        } else if std::mem::take(&mut self.wants_play) {
            self.play(now, &mut acts);
        }
        self.told(&before, false, acts)
    }

    /// Whether the audio session is the player's (`audio::platform`): from
    /// the first play until it is unloaded, pauses included. A pause is when
    /// it matters most, since the session is what a press on a headset
    /// reaches the player through.
    pub fn holds_session(&self) -> bool {
        self.started && self.state.track.is_some()
    }

    pub fn snapshot(&self) -> Snapshot {
        self.state.clone()
    }

    /// `acts`, with the page told at the end when what it sees has changed.
    fn told(&self, before: &Snapshot, always: bool, mut acts: Vec<Act>) -> Vec<Act> {
        if always || self.state != *before {
            acts.push(Act::Tell);
        }
        acts
    }

    fn load(&mut self, track: Track, play: bool, now: i64, acts: &mut Vec<Act>) {
        self.report(None, false, now, acts);
        let play_now = play && !self.held;
        self.wants_play = play && self.held;
        self.started |= play_now;
        if play_now {
            self.lapse(now, acts);
        }
        self.heard = None;
        self.unsent = false;
        self.last_sent_at = now;
        self.landing = (track.start_ms > 0).then_some(Landing {
            target: track.start_ms,
            from: None,
            since: None,
        });
        self.paused_at = None;
        self.last_at = None;
        self.done.clear();
        self.by_itself = false;
        // A load says the full volume.
        self.faded = false;
        self.next.retain(|t| t.what != track.what);
        self.state = Snapshot {
            position_ms: track.start_ms,
            duration_ms: track.duration_ms,
            playing: play_now,
            buffering: play_now,
            sleep_at_ms: self.state.sleep_at_ms,
            sleep_at_end: self.state.sleep_at_end,
            track: Some(track.clone()),
            ..Snapshot::default()
        };
        acts.push(Act::Load {
            track,
            play: play_now,
            volume: self.volume,
            skip_back_ms: self.skip_back_ms,
            skip_forward_ms: self.skip_forward_ms,
            has_next: !self.next.is_empty(),
        });
    }

    /// Start what follows, when something does.
    fn advance(&mut self, now: i64, acts: &mut Vec<Act>) -> bool {
        if self.next.is_empty() {
            return false;
        }
        let track = self.next.remove(0);
        self.load(track, true, now, acts);
        self.by_itself = true;
        true
    }

    fn play(&mut self, now: i64, acts: &mut Vec<Act>) {
        let Some(track) = &self.state.track else { return };
        // The native item is no good after a failure: load it again where it was.
        if self.state.failure.is_some() {
            let mut track = track.clone();
            track.start_ms = self.state.position_ms;
            self.load(track, true, now, acts);
            return;
        }
        self.lapse(now, acts);
        // Played to the end and pressed again: from the top.
        if self.state.ended_at.is_some() {
            self.move_to(0, acts);
        }
        if !self.state.playing {
            self.last_sent_at = now;
        }
        self.state.playing = true;
        self.started = true;
        self.state.slept = false;
        self.paused_at = None;
        acts.push(Act::Play);
    }

    fn pause(&mut self, now: i64, acts: &mut Vec<Act>) {
        self.paused_at = Some(now);
        self.state.playing = false;
        self.state.buffering = false;
        self.report(None, false, now, acts);
        acts.push(Act::Pause);
    }

    fn longest(&self) -> u64 {
        self.state.duration_ms.filter(|d| *d > 0).unwrap_or(u64::MAX)
    }

    /// Send the player to `to`. What was heard before is to be reported first.
    fn move_to(&mut self, to: u64, acts: &mut Vec<Act>) {
        self.heard = None;
        let from = Some(self.state.position_ms);
        self.landing = Some(Landing { target: to, from, since: None });
        self.state.position_ms = to;
        self.state.ended_at = None;
        self.unsent = true;
        self.last_at = Some(to);
        acts.push(Act::Seek(to));
    }

    /// Step over `span`, counting it as heard.
    fn jump_over(&mut self, span: Span, now: i64, acts: &mut Vec<Act>) {
        let to = span.end_ms.min(self.longest());
        let from = span.start_ms.min(to);
        self.report(None, false, now, acts);
        if to > from {
            self.send(to, Some(Span { start_ms: from, end_ms: to }), None, now, acts);
        }
        self.move_to(to, acts);
    }

    /// Whether `ms` is where the player is now, and not where it was before
    /// being sent elsewhere.
    fn land(&mut self, ms: u64, sounding: bool, now: i64) -> bool {
        let Some(landing) = &mut self.landing else { return true };
        let waited = sounding && now - *landing.since.get_or_insert(now) >= LAND_WAIT_MS;
        let there = waited || landing.reached(ms);
        if there {
            self.landing = None;
        }
        there
    }

    fn told_state(
        &mut self,
        position_ms: u64,
        duration_ms: Option<u64>,
        playing: bool,
        buffering: bool,
        now: i64,
        acts: &mut Vec<Act>,
    ) {
        let was = self.state.playing;
        let stale = playing && self.paused_at.is_some_and(|at| now - at < STALE_MS);
        if !playing {
            self.paused_at = None;
        }
        let playing = playing && !stale;
        let buffering = playing && buffering;
        if let Some(duration) = duration_ms.filter(|d| *d > 0) {
            self.state.duration_ms = Some(duration);
        }
        let there = self.land(position_ms, playing && !buffering, now);
        self.state.playing = playing;
        self.state.buffering = buffering;
        if playing {
            self.started = true;
            self.state.ended_at = None;
            self.state.failure = None;
            if !was {
                self.state.slept = false;
                self.last_sent_at = now;
            }
        }
        if there {
            self.state.position_ms = position_ms;
            if playing && !buffering {
                self.listen(position_ms, now, acts);
                self.ad(position_ms, now, acts);
            } else if !playing {
                self.extend(position_ms);
                self.last_at = Some(position_ms);
            }
        }
        if was && !playing {
            self.report(None, false, now, acts);
        }
        self.sleep(was, now, acts);
    }

    /// Sound has got to `ms`.
    fn listen(&mut self, ms: u64, now: i64, acts: &mut Vec<Act>) {
        match self.heard {
            None => self.heard = Some((ms, ms)),
            Some((from, to)) if ms >= to && ms - to <= GAP_MS => self.heard = Some((from, ms)),
            // A jump nobody announced: what came before ends where it was.
            Some((_, to)) => {
                self.unsent = true;
                self.report(Some(to), false, now, acts);
                self.heard = Some((ms, ms));
            }
        }
        self.unsent = true;
        if now - self.last_sent_at >= REPORT_EVERY_MS {
            self.report(None, true, now, acts);
        }
    }

    /// Step over an ad that has just been played into.
    fn ad(&mut self, ms: u64, now: i64, acts: &mut Vec<Act>) {
        let Some(before) = self.last_at.replace(ms) else { return };
        let Some(track) = &self.state.track else { return };
        let Some(&span) = track.skips.iter().find(|s| s.start_ms <= ms && ms < s.end_ms) else {
            return;
        };
        // One somebody went to on purpose plays.
        if self.done.contains(&span) || before >= span.start_ms || ms - before > ENTER_MS {
            return;
        }
        self.done.push(span);
        self.jump_over(span, now, acts);
        self.state.skipped = Some(span);
    }

    /// The sleep timer, looked at while the player talks. `was` is whether it
    /// was playing before this.
    fn sleep(&mut self, was: bool, now: i64, acts: &mut Vec<Act>) {
        let Some(at) = self.state.sleep_at_ms else { return };
        let left = at - now;
        if left <= 0 {
            self.state.sleep_at_ms = None;
            // One that ran out while paused does not stop the next play.
            if was && self.state.playing {
                self.pause(now, acts);
                self.state.slept = true;
            }
            self.restore_volume(acts);
        } else if left <= FADE_MS && self.state.playing {
            self.faded = true;
            acts.push(Act::Volume(self.volume * left as f64 / FADE_MS as f64));
        }
    }

    /// Drop a sleep timer whose time has passed.
    fn lapse(&mut self, now: i64, acts: &mut Vec<Act>) {
        if self.state.sleep_at_ms.is_some_and(|at| at <= now) {
            self.state.sleep_at_ms = None;
            self.restore_volume(acts);
        }
    }

    fn restore_volume(&mut self, acts: &mut Vec<Act>) {
        if std::mem::take(&mut self.faded) {
            acts.push(Act::Volume(self.volume));
        }
    }

    fn ended(&mut self, now: i64, acts: &mut Vec<Act>) {
        if self.state.ended_at.is_some() {
            return;
        }
        if let Some(duration) = self.state.duration_ms {
            self.state.position_ms = duration;
        }
        self.finish(now, acts);
        self.landing = None;
        self.state.playing = false;
        self.state.buffering = false;
        if self.state.sleep_at_end {
            self.state.sleep_at_end = false;
            self.state.sleep_at_ms = None;
            self.restore_volume(acts);
            self.state.slept = true;
            self.state.ended_at = Some(now);
        } else if !self.advance(now, acts) {
            self.state.ended_at = Some(now);
        }
    }

    fn failed(&mut self, failure: Failure, now: i64, acts: &mut Vec<Act>) {
        // Nobody chose this one, so the next is better than a stop.
        if self.by_itself && failure.reason == FailureReason::Unsupported && self.advance(now, acts)
        {
            return;
        }
        self.report(None, false, now, acts);
        self.state.playing = false;
        self.state.buffering = false;
        self.state.failure = Some(failure);
    }

    fn extend(&mut self, ms: u64) {
        if let Some((_, to)) = &mut self.heard
            && ms >= *to
            && ms - *to <= GAP_MS
        {
            *to = ms;
        }
    }

    /// End the stretch at `ms` and answer it, when it was long enough to count.
    fn take_stretch(&mut self, ms: u64) -> Option<Span> {
        self.extend(ms);
        self.heard
            .take()
            .filter(|(from, to)| to - from >= MIN_HEARD_MS)
            .map(|(start_ms, end_ms)| Span { start_ms, end_ms })
    }

    /// Report where it is and what was played since the last report, when
    /// anything has been. `at` is where the stretch ends when that is not
    /// where the position says; `carry_on` starts the next one here.
    fn report(&mut self, at: Option<u64>, carry_on: bool, now: i64, acts: &mut Vec<Act>) {
        if self.state.track.is_none() || !self.unsent {
            return;
        }
        let position = at.unwrap_or(self.state.position_ms);
        let heard = self.take_stretch(position);
        if carry_on && self.state.playing {
            self.heard = Some((self.state.position_ms, self.state.position_ms));
        }
        self.unsent = false;
        self.send(position, heard, None, now, acts);
    }

    /// The end, said so: from the end of what played, or a button.
    fn finish(&mut self, now: i64, acts: &mut Vec<Act>) {
        let position = self.state.position_ms;
        let heard = self.take_stretch(position);
        self.unsent = false;
        self.send(position, heard, Some(true), now, acts);
    }

    fn send(
        &mut self,
        position_ms: u64,
        heard: Option<Span>,
        finished: Option<bool>,
        now: i64,
        acts: &mut Vec<Act>,
    ) {
        let Some(track) = &self.state.track else { return };
        self.last_sent_at = now;
        acts.push(Act::Report(Report {
            what: track.what,
            mode: ConsumeMode::Listen,
            position_ms,
            duration_ms: self.state.duration_ms,
            heard,
            finished,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTH: u64 = 600_000;

    fn track(key: &str) -> Track {
        Track {
            key: key.into(),
            what: ContentRef::File(FileId::new()),
            file_id: FileId::new(),
            title: "An episode".into(),
            source: "A show".into(),
            artwork: None,
            start_ms: 0,
            duration_ms: Some(LENGTH),
            speed: 1.0,
            from_queue: false,
            skips: Vec::new(),
        }
    }

    fn load(deck: &mut Deck, track: Track, play: bool, now: i64) -> Vec<Act> {
        let order = PageOrder::Load {
            track,
            play,
            volume: 1.0,
            skip_back_ms: 15_000,
            skip_forward_ms: 30_000,
        };
        deck.order(order, now)
    }

    /// A deck playing a track called `a` from the top, loaded at 0.
    fn playing() -> Deck {
        let mut deck = Deck::default();
        load(&mut deck, track("a"), true, 0);
        deck
    }

    fn state(deck: &mut Deck, key: &str, position_ms: u64, playing: bool, now: i64) -> Vec<Act> {
        let heard = Heard::State {
            key: key.into(),
            position_ms,
            duration_ms: Some(LENGTH),
            playing,
            buffering: false,
        };
        deck.heard(heard, now)
    }

    /// Play from `from` to `to`, told every half second, starting at `now`.
    fn run(deck: &mut Deck, key: &str, from: u64, to: u64, now: i64) -> Vec<Act> {
        (from..=to)
            .step_by(500)
            .flat_map(|at| state(deck, key, at, true, now + (at - from) as i64))
            .collect()
    }

    /// A report: the place, what was heard, whether finished.
    type Said = (u64, Option<(u64, u64)>, bool);

    /// The reports among `acts`.
    fn reports(acts: &[Act]) -> Vec<Said> {
        acts.iter()
            .filter_map(|act| match act {
                Act::Report(r) => Some((
                    r.position_ms,
                    r.heard.map(|s| (s.start_ms, s.end_ms)),
                    r.finished == Some(true),
                )),
                _ => None,
            })
            .collect()
    }

    fn loads(acts: &[Act]) -> Vec<(String, bool, bool)> {
        acts.iter()
            .filter_map(|act| match act {
                Act::Load { track, play, has_next, .. } => {
                    Some((track.key.clone(), *play, *has_next))
                }
                _ => None,
            })
            .collect()
    }

    fn seeks(acts: &[Act]) -> Vec<u64> {
        acts.iter()
            .filter_map(|act| match act {
                Act::Seek(ms) => Some(*ms),
                _ => None,
            })
            .collect()
    }

    fn next(deck: &mut Deck, keys: &[&str]) -> Vec<Act> {
        let tracks = keys.iter().map(|key| track(key)).collect();
        deck.order(PageOrder::Next { tracks }, 0)
    }

    fn ended(deck: &mut Deck, key: &str, now: i64) -> Vec<Act> {
        deck.heard(Heard::Ended { key: key.into() }, now)
    }

    fn failed(deck: &mut Deck, key: &str, reason: FailureReason) -> Vec<Act> {
        let failure = Failure { reason, message: "no".into() };
        deck.heard(Heard::Failed { key: key.into(), failure }, 10)
    }

    fn sleep(deck: &mut Deck, at_ms: Option<i64>, at_end: bool) {
        deck.order(PageOrder::Sleep { at_ms, at_end }, 0);
    }

    #[test]
    fn what_is_said_of_another_load_is_ignored() {
        let mut deck = playing();
        assert_eq!(state(&mut deck, "old", 9_000, false, 100), Vec::new());
        assert_eq!(ended(&mut deck, "old", 100), Vec::new());
        assert!(deck.snapshot().playing);
    }

    #[test]
    fn the_session_is_kept_through_a_pause_and_given_back_with_the_track() {
        let mut deck = Deck::default();
        load(&mut deck, track("a"), false, 0);
        assert!(!deck.holds_session(), "only loaded, nothing has sounded");
        deck.order(PageOrder::Play, 10);
        assert!(deck.holds_session());
        deck.order(PageOrder::Pause, 20);
        state(&mut deck, "a", 0, false, 30);
        assert!(deck.holds_session() && !deck.snapshot().playing);
        deck.order(PageOrder::Unload, 40);
        assert!(!deck.holds_session());
    }

    #[test]
    fn new_skip_lengths_hold_for_this_track_and_the_next() {
        let mut deck = playing();
        next(&mut deck, &["b"]);
        let lengths = PageOrder::SkipLengths { back_ms: 10_000, forward_ms: 60_000 };
        assert_eq!(
            deck.order(lengths, 10),
            [Act::SkipLengths { back_ms: 10_000, forward_ms: 60_000 }]
        );
        let acts = ended(&mut deck, "a", 20);
        assert!(acts.iter().any(|act| matches!(
            act,
            Act::Load { skip_back_ms: 10_000, skip_forward_ms: 60_000, .. }
        )));
    }

    #[test]
    fn a_flush_reports_and_plays_on() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 4_000, 0);
        let acts = deck.order(PageOrder::Flush, 4_100);
        assert_eq!(reports(&acts), [(4_000, Some((0, 4_000)), false)]);
        assert_eq!(deck.order(PageOrder::Flush, 4_200), Vec::new(), "nothing new since");
        run(&mut deck, "a", 4_500, 8_000, 4_500);
        let acts = deck.order(PageOrder::Pause, 8_100);
        assert_eq!(reports(&acts), [(8_000, Some((4_000, 8_000)), false)]);
    }

    #[test]
    fn a_load_reports_what_was_there_first() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let acts = load(&mut deck, track("b"), true, 3_100);
        assert!(matches!(acts.first(), Some(Act::Report(_))));
        assert_eq!(reports(&acts), [(3_000, Some((0, 3_000)), false)]);
        assert_eq!(loads(&acts), [("b".into(), true, false)]);
        assert_eq!(acts.last(), Some(&Act::Tell));
    }

    #[test]
    fn every_fifteen_seconds_is_reported_and_the_stretch_goes_on() {
        let mut deck = playing();
        let acts = run(&mut deck, "a", 0, 31_000, 0);
        assert_eq!(
            reports(&acts),
            [(15_000, Some((0, 15_000)), false), (30_000, Some((15_000, 30_000)), false)]
        );
    }

    #[test]
    fn a_pause_is_reported_once() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 2_000, 0);
        let acts = state(&mut deck, "a", 2_500, false, 2_500);
        assert_eq!(reports(&acts), [(2_500, Some((0, 2_500)), false)]);
        assert_eq!(reports(&state(&mut deck, "a", 2_500, false, 3_000)), []);
        assert_eq!(reports(&deck.order(PageOrder::Unload, 4_000)), []);
    }

    #[test]
    fn a_jump_nobody_announced_is_not_counted_as_heard() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 2_000, 0);
        let acts = state(&mut deck, "a", 60_000, true, 2_500);
        assert_eq!(reports(&acts), [(2_000, Some((0, 2_000)), false)]);
        let acts = state(&mut deck, "a", 62_000, false, 4_500);
        assert_eq!(reports(&acts), [(62_000, Some((60_000, 62_000)), false)]);
    }

    #[test]
    fn a_place_told_before_the_start_is_taken_is_not_kept() {
        let mut deck = Deck::default();
        load(&mut deck, Track { start_ms: 100_000, ..track("a") }, true, 0);
        let acts = state(&mut deck, "a", 0, true, 500);
        assert_eq!(reports(&acts), []);
        assert_eq!(deck.snapshot().position_ms, 100_000);
        assert_eq!(reports(&deck.order(PageOrder::Pause, 800)), []);
        state(&mut deck, "a", 100_000, false, 900);
        assert_eq!(deck.snapshot().position_ms, 100_000);
    }

    #[test]
    fn a_start_never_reached_is_given_up_after_a_while() {
        let mut deck = Deck::default();
        load(&mut deck, Track { start_ms: 100_000, ..track("a") }, true, 0);
        run(&mut deck, "a", 0, 2_500, 0);
        assert_eq!(deck.snapshot().position_ms, 100_000);
        run(&mut deck, "a", 3_000, 4_000, 3_000);
        assert_eq!(deck.snapshot().position_ms, 4_000);
    }

    #[test]
    fn a_seek_reports_first_and_is_not_undone_by_old_news() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 4_000, 0);
        let acts = deck.order(PageOrder::Seek { ms: 100_000 }, 4_100);
        assert_eq!(reports(&acts), [(4_000, Some((0, 4_000)), false)]);
        assert_eq!(seeks(&acts), [100_000]);
        assert_eq!(acts.last(), Some(&Act::Tell));

        assert_eq!(state(&mut deck, "a", 4_500, true, 4_200), Vec::new());
        assert_eq!(deck.snapshot().position_ms, 100_000);

        run(&mut deck, "a", 100_000, 102_000, 4_400);
        let acts = state(&mut deck, "a", 102_000, false, 7_000);
        assert_eq!(reports(&acts), [(102_000, Some((100_000, 102_000)), false)]);
    }

    #[test]
    fn a_short_skip_back_does_not_take_the_old_place_for_the_new() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 10_000, 0);
        deck.order(PageOrder::Seek { ms: 7_000 }, 10_100);
        state(&mut deck, "a", 10_500, true, 10_200);
        assert_eq!(deck.snapshot().position_ms, 7_000);
        state(&mut deck, "a", 7_200, true, 10_400);
        assert_eq!(deck.snapshot().position_ms, 7_200);
    }

    #[test]
    fn a_seek_goes_no_further_than_the_end() {
        let mut deck = playing();
        assert_eq!(seeks(&deck.order(PageOrder::Seek { ms: LENGTH * 2 }, 10)), [LENGTH]);
    }

    #[test]
    fn what_is_jumped_over_counts_as_heard() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 4_000, 0);
        let span = Span { start_ms: 10_000, end_ms: 40_000 };
        let acts = deck.order(PageOrder::JumpOver { span }, 4_100);
        assert_eq!(
            reports(&acts),
            [(4_000, Some((0, 4_000)), false), (40_000, Some((10_000, 40_000)), false)]
        );
        assert_eq!(seeks(&acts), [40_000]);
        assert_eq!(deck.snapshot().skipped, None);
    }

    #[test]
    fn an_ad_played_into_is_stepped_over_once() {
        let ad = Span { start_ms: 20_000, end_ms: 50_000 };
        let mut deck = Deck::default();
        load(&mut deck, Track { skips: vec![ad], ..track("a") }, true, 0);
        let acts = run(&mut deck, "a", 0, 20_000, 0);
        assert_eq!(seeks(&acts), [50_000]);
        assert_eq!(reports(&acts).last(), Some(&(50_000, Some((20_000, 50_000)), false)));
        assert_eq!(deck.snapshot().skipped, Some(ad));

        deck.order(PageOrder::Seek { ms: 19_000 }, 21_000);
        assert_eq!(seeks(&run(&mut deck, "a", 19_000, 22_000, 21_500)), Vec::<u64>::new());
    }

    #[test]
    fn an_ad_gone_to_on_purpose_plays() {
        let ad = Span { start_ms: 20_000, end_ms: 50_000 };
        let mut deck = playing();
        deck.order(PageOrder::Skips { key: "a".into(), spans: vec![ad] }, 10);
        run(&mut deck, "a", 0, 1_000, 0);
        deck.order(PageOrder::Seek { ms: 20_000 }, 1_100);
        assert_eq!(seeks(&run(&mut deck, "a", 20_000, 23_000, 1_200)), Vec::<u64>::new());
    }

    #[test]
    fn a_skip_from_the_lock_screen_ends_the_stretch() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let seeked = Heard::Seeked { key: "a".into(), from_ms: 3_200, to_ms: 60_000 };
        let acts = deck.heard(seeked, 3_200);
        assert_eq!(reports(&acts), [(3_200, Some((0, 3_200)), false)]);
        assert_eq!(deck.snapshot().position_ms, 60_000);
        let acts = load(&mut deck, track("b"), true, 3_300);
        assert_eq!(reports(&acts), [(60_000, None, false)]);
    }

    #[test]
    fn the_end_is_said_and_what_is_next_starts() {
        let mut deck = playing();
        next(&mut deck, &["b", "c"]);
        run(&mut deck, "a", 0, 2_000, 0);
        let acts = ended(&mut deck, "a", 2_100);
        assert_eq!(reports(&acts), [(LENGTH, Some((0, 2_000)), true)]);
        assert_eq!(loads(&acts), [("b".into(), true, true)]);
        assert_eq!(deck.snapshot().ended_at, None);
        assert_eq!(acts.iter().filter(|a| **a == Act::Tell).count(), 1);
    }

    #[test]
    fn the_end_with_nothing_next_stays_and_says_when() {
        let mut deck = playing();
        ended(&mut deck, "a", 5_000);
        let snapshot = deck.snapshot();
        assert_eq!((snapshot.ended_at, snapshot.playing), (Some(5_000), false));
        // Loading something else then has nothing left to say of it.
        assert_eq!(reports(&load(&mut deck, track("b"), true, 6_000)), []);
    }

    #[test]
    fn a_play_after_the_end_starts_from_the_top() {
        let mut deck = playing();
        ended(&mut deck, "a", 5_000);
        let acts = deck.order(PageOrder::Play, 6_000);
        assert_eq!(seeks(&acts), [0]);
        assert!(acts.contains(&Act::Play));
        assert_eq!(deck.snapshot().ended_at, None);
    }

    #[test]
    fn a_timer_for_the_end_stops_there() {
        let mut deck = playing();
        next(&mut deck, &["b"]);
        sleep(&mut deck, None, true);
        let acts = ended(&mut deck, "a", 5_000);
        assert_eq!(loads(&acts), []);
        let snapshot = deck.snapshot();
        assert!(snapshot.slept && !snapshot.sleep_at_end);
        assert_eq!(snapshot.ended_at, Some(5_000));
    }

    #[test]
    fn the_timer_fades_and_pauses() {
        let mut deck = playing();
        sleep(&mut deck, Some(20_000), false);
        let acts = run(&mut deck, "a", 0, 15_000, 0);
        assert!(acts.contains(&Act::Volume(0.5)));
        let acts = run(&mut deck, "a", 15_500, 20_000, 15_500);
        assert!(acts.contains(&Act::Pause));
        assert!(acts.contains(&Act::Volume(1.0)));
        let snapshot = deck.snapshot();
        assert!(snapshot.slept && !snapshot.playing);
        assert_eq!(snapshot.sleep_at_ms, None);

        // Still on its way from before the pause.
        state(&mut deck, "a", 20_500, true, 20_200);
        assert!(deck.snapshot().slept && !deck.snapshot().playing);

        deck.order(PageOrder::Play, 30_000);
        assert!(!deck.snapshot().slept);
    }

    #[test]
    fn a_timer_that_ran_out_while_paused_does_not_stop_the_next_play() {
        let mut deck = playing();
        sleep(&mut deck, Some(10_000), false);
        deck.order(PageOrder::Pause, 1_000);
        deck.order(PageOrder::Play, 30_000);
        let acts = state(&mut deck, "a", 500, true, 30_500);
        assert!(!acts.contains(&Act::Pause));
        assert!(deck.snapshot().playing && !deck.snapshot().slept);
    }

    #[test]
    fn next_moves_on_without_finishing() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let heard = Heard::Next { key: "a".into() };
        assert_eq!(loads(&deck.heard(heard.clone(), 3_100)), []);
        next(&mut deck, &["b"]);
        run(&mut deck, "a", 3_500, 4_000, 3_500);
        let acts = deck.heard(heard, 4_100);
        // Half a second is too short a stretch to write down.
        assert_eq!(reports(&acts), [(4_000, None, false)]);
        assert_eq!(loads(&acts), [("b".into(), true, false)]);
    }

    #[test]
    fn the_native_side_is_told_when_there_starts_or_stops_being_a_next() {
        let mut deck = playing();
        assert_eq!(next(&mut deck, &["b"]), [Act::HasNext(true)]);
        assert_eq!(next(&mut deck, &["c", "d"]), Vec::new());
        assert_eq!(next(&mut deck, &[]), [Act::HasNext(false)]);
    }

    #[test]
    fn a_failure_is_shown_and_a_play_tries_again() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let acts = failed(&mut deck, "a", FailureReason::Read);
        assert_eq!(reports(&acts), [(3_000, Some((0, 3_000)), false)]);
        assert!(deck.snapshot().failure.is_some() && !deck.snapshot().playing);
        let acts = deck.order(PageOrder::Play, 5_000);
        assert_eq!(loads(&acts), [("a".into(), true, false)]);
        let snapshot = deck.snapshot();
        assert_eq!((snapshot.failure, snapshot.position_ms), (None, 3_000));
    }

    #[test]
    fn a_track_moved_on_to_that_cannot_be_played_is_passed_over() {
        let mut deck = playing();
        next(&mut deck, &["b", "c"]);
        // Chosen by a person, so it stays and says why.
        assert_eq!(loads(&failed(&mut deck, "a", FailureReason::Unsupported)), []);
        ended(&mut deck, "a", 20);
        let acts = failed(&mut deck, "b", FailureReason::Unsupported);
        assert_eq!(loads(&acts), [("c".into(), true, false)]);
    }

    #[test]
    fn a_button_finishes_and_keeps_it() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let acts = deck.order(PageOrder::Finish, 3_100);
        assert_eq!(reports(&acts), [(3_000, Some((0, 3_000)), true)]);
        assert_eq!(acts.last(), Some(&Act::Tell));
        assert!(deck.snapshot().track.is_some());
    }

    #[test]
    fn unloading_reports_and_lets_go() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let acts = deck.order(PageOrder::Unload, 3_100);
        assert_eq!(reports(&acts), [(3_000, Some((0, 3_000)), false)]);
        assert!(acts.contains(&Act::Unload));
        assert_eq!(deck.snapshot().track, None);
        assert!(!deck.snapshot().playing);
    }

    #[test]
    fn a_held_player_pauses_and_does_not_start_again_by_itself() {
        let mut deck = playing();
        run(&mut deck, "a", 0, 3_000, 0);
        let acts = deck.hold(true, 3_100);
        assert!(matches!(acts[..], [Act::Hold(true), Act::Report(_), Act::Pause, Act::Tell]));
        assert_eq!(deck.hold(false, 4_000), [Act::Hold(false)]);
    }

    #[test]
    fn a_play_asked_for_while_held_waits() {
        let mut deck = Deck::default();
        deck.hold(true, 0);
        let acts = load(&mut deck, track("a"), true, 10);
        assert_eq!(loads(&acts), [("a".into(), false, false)]);
        assert!(deck.hold(false, 20).contains(&Act::Play));

        deck.hold(true, 30);
        assert_eq!(deck.order(PageOrder::Play, 40), Vec::new());
        assert!(deck.hold(false, 50).contains(&Act::Play));

        deck.hold(true, 60);
        deck.order(PageOrder::Play, 70);
        deck.order(PageOrder::Pause, 80);
        assert!(!deck.hold(false, 90).contains(&Act::Play));
    }

    #[test]
    fn the_speed_is_part_of_what_is_loaded() {
        let mut deck = playing();
        let acts = deck.order(PageOrder::Speed { speed: 1.5 }, 10);
        assert_eq!(acts, [Act::Speed(1.5), Act::Tell]);
        assert_eq!(deck.snapshot().track.map(|t| t.speed), Some(1.5));
    }
}
