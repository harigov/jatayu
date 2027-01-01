//! A conversation's voice that does not go silent when a cloud voice hangs
//! or fails.
//!
//! A voice reached over a connection sometimes stops answering, or drops the
//! download half way ("error decoding response body"), for a minute or for
//! minutes at a time. A clip that failed was skipped and the next one asked
//! of the same voice, each waiting out the request's own timeout first, so
//! the assistant went quiet for as long as the patch lasted. [`Steady`] is
//! what a conversation speaks through instead, with these rules:
//!
//! - Every request to the chosen voice has a deadline sized to the clip:
//!   [`FLOOR`] and three times what the voice has been taking, never past
//!   [`CAP`]. A voice that has not answered by then is as good as failed, and
//!   a clip that is late is worse than none.
//! - When the chosen voice fails, the clip is said by a voice on this
//!   computer instead ([`MakeBackup`]), built the first time it is needed.
//! - For [`FAILING_FOR`] after a failure the chosen voice is not asked at
//!   all: a hang costs the whole deadline each time, and the next clip would
//!   hit the same patch. After that it is tried again.
//! - With no voice on this computer to fall back on, a failure that came back
//!   at once -- a dropped connection rather than a hang -- is tried once
//!   more, as the next request is likely to get through; a hang is not.
//! - A failure that is about the text rather than the voice -- refused as it
//!   is, or answered with no speech in it -- is handed back as it came, and
//!   changes nothing: the narrator tries a clip's sentences one by one, and
//!   the voice is as good as ever for the next.

use super::{Speech, Synthesiser};
use crate::error::{CommandError, CommandResult, codes};
use crate::speech::transcribe::BoxFuture;
use jatayu_core::speech::Cue;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::time::{Instant, timeout};

/// The least a request to the chosen voice is given.
const FLOOR: Duration = Duration::from_secs(6);

/// The most it is given, however long the clip: a conversation is waiting.
const CAP: Duration = Duration::from_secs(15);

/// Characters a second assumed of a voice that has not been timed yet.
const ASSUMED_RATE: f64 = 60.0;

/// How long the chosen voice is left alone after it fails.
const FAILING_FOR: Duration = Duration::from_secs(60);

/// A failure that came back in less than this was a dropped connection, not
/// a hang.
const QUICK_FAILURE: Duration = Duration::from_secs(2);

/// Whether `error` is about the text asked for rather than the voice: the
/// same voice may well say the next.
fn about_the_text(error: &CommandError) -> bool {
    matches!(error.code.as_str(), codes::INVALID | codes::UNREADABLE | codes::TOO_LARGE)
}

/// Whether `error` is one that asking again at once may get past: the
/// connection dropped.
fn dropped(error: &CommandError) -> bool {
    matches!(error.code.as_str(), codes::NETWORK | codes::UNREACHABLE)
}

/// Makes the voice used when the chosen one fails: built only when first
/// needed, since most conversations never need it.
pub type MakeBackup =
    Arc<dyn Fn() -> BoxFuture<'static, CommandResult<Arc<dyn Synthesiser>>> + Send + Sync>;

/// How long a request for `chars` characters may take at `rate` characters a
/// second: [`FLOOR`] and three times what the voice should need, to [`CAP`].
fn deadline(chars: usize, rate: Option<f64>) -> Duration {
    let rate = rate.filter(|r| r.is_finite() && *r > 0.0).unwrap_or(ASSUMED_RATE);
    let wanted = FLOOR.as_secs_f64() + chars as f64 / rate * 3.0;
    Duration::from_secs_f64(wanted.min(CAP.as_secs_f64()))
}

/// The voice a conversation speaks through. See the [module](self).
pub struct Steady {
    voice: Arc<dyn Synthesiser>,
    make_backup: Option<MakeBackup>,
    /// Built by the first failure that needs it, and kept; a build that failed
    /// is not kept, so the next failure tries again.
    backup: OnceCell<Arc<dyn Synthesiser>>,
    /// When the chosen voice last failed, until it next answers.
    failing_since: Mutex<Option<Instant>>,
}

impl Steady {
    /// `voice`, with `backup` to say what it cannot.
    pub fn new(voice: Arc<dyn Synthesiser>, backup: Option<MakeBackup>) -> Self {
        Self {
            voice,
            make_backup: backup,
            backup: OnceCell::new(),
            failing_since: Mutex::new(None),
        }
    }

    /// Whether the chosen voice failed within [`FAILING_FOR`].
    fn failing(&self) -> bool {
        let since = *self.failing_since.lock().unwrap_or_else(|e| e.into_inner());
        since.is_some_and(|at| at.elapsed() < FAILING_FOR)
    }

    fn set_failing(&self, since: Option<Instant>) {
        *self.failing_since.lock().unwrap_or_else(|e| e.into_inner()) = since;
    }

    /// The voice to fall back on, built if it has not been; `None` when there
    /// is none, or it could not be built this time.
    async fn backup(&self) -> Option<&Arc<dyn Synthesiser>> {
        let make = self.make_backup.as_ref()?;
        match self.backup.get_or_try_init(|| make()).await {
            Ok(backup) => Some(backup),
            Err(error) => {
                tracing::warn!(error = %error, "could not make the backup voice");
                None
            }
        }
    }

    /// One request to the chosen voice, under its deadline. An answer clears
    /// the failure.
    async fn ask(&self, text: &str) -> CommandResult<Speech> {
        let limit = deadline(text.chars().count(), self.voice.rate());
        let spoken = match timeout(limit, self.voice.synthesise(text)).await {
            Ok(spoken) => spoken,
            Err(_) => Err(CommandError::new(codes::NETWORK, "The voice took too long to answer.")),
        };
        if spoken.is_ok() {
            self.set_failing(None);
        }
        spoken
    }
}

impl Synthesiser for Steady {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(async move {
            let was_failing = self.failing();
            if was_failing && let Some(backup) = self.backup().await {
                return backup.synthesise(text).await;
            }

            let asked = Instant::now();
            let error = match self.ask(text).await {
                Ok(spoken) => return Ok(spoken),
                Err(error) if about_the_text(&error) => return Err(error),
                Err(error) => error,
            };
            self.set_failing(Some(Instant::now()));

            // A backup that could not be built a moment ago is not asked again.
            let backup = if was_failing { None } else { self.backup().await };
            tracing::warn!(
                error = %error,
                backup = backup.is_some(),
                "the chosen voice failed{}",
                if backup.is_some() { ", using the voice on this computer" } else { "" },
            );
            if let Some(backup) = backup {
                return backup.synthesise(text).await;
            }
            if !was_failing && dropped(&error) && asked.elapsed() < QUICK_FAILURE {
                return self.ask(text).await;
            }
            Err(error)
        })
    }

    fn rate(&self) -> Option<f64> {
        if self.failing()
            && let Some(backup) = self.backup.get()
        {
            return backup.rate();
        }
        self.voice.rate()
    }

    fn standing_in(&self) -> bool {
        self.failing() && self.backup.get().is_some()
    }

    /// The chosen voice's, and nobody's while another stands in for it. The
    /// rest of what a voice can say of itself is left unsaid: a voice over a
    /// connection makes clips whole, and not on this computer.
    fn kept_as(&self, text: &str) -> Option<String> {
        if self.standing_in() { None } else { self.voice.kept_as(text) }
    }

    /// The chosen voice's: what the one standing in cannot do, it leaves out.
    fn cues(&self) -> &'static [Cue] {
        self.voice.cues()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};

    enum Step {
        Say,
        Fail,
        Hang,
        Refuse,
    }

    /// A voice that does what it is scripted to, call by call, and says
    /// `sample_rate` Hz when it speaks (so who spoke can be told); with the
    /// script spent it speaks.
    struct Fake {
        script: Mutex<VecDeque<Step>>,
        calls: AtomicUsize,
        sample_rate: u32,
        rate: Option<f64>,
    }

    impl Fake {
        fn new(sample_rate: u32, rate: Option<f64>, script: Vec<Step>) -> Arc<Self> {
            Arc::new(Self {
                script: Mutex::new(script.into()),
                calls: AtomicUsize::new(0),
                sample_rate,
                rate,
            })
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl Synthesiser for Fake {
        fn synthesise<'a>(&'a self, _text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let step = self.script.lock().unwrap().pop_front().unwrap_or(Step::Say);
                match step {
                    Step::Say => Ok(Speech { samples: vec![1; 10], sample_rate: self.sample_rate }),
                    Step::Fail => Err(CommandError::new(codes::NETWORK, "dropped")),
                    Step::Hang => std::future::pending().await,
                    Step::Refuse => Err(CommandError::new(codes::INVALID, "not that text")),
                }
            })
        }

        fn rate(&self) -> Option<f64> {
            self.rate
        }

        fn kept_as(&self, text: &str) -> Option<String> {
            Some(format!("{}: {text}", self.sample_rate))
        }
    }

    /// A maker of `voice` that fails its first `fail` builds, counting them.
    fn maker(builds: Arc<AtomicUsize>, fail: usize, voice: Arc<dyn Synthesiser>) -> MakeBackup {
        Arc::new(move || {
            let builds = builds.clone();
            let voice = voice.clone();
            Box::pin(async move {
                let n = builds.fetch_add(1, Ordering::SeqCst);
                if n < fail {
                    Err(CommandError::new(codes::INTERNAL, "no voice"))
                } else {
                    Ok(voice)
                }
            })
        })
    }

    const PRIMARY: u32 = 16_000;
    const BACKUP: u32 = 24_000;

    async fn said(steady: &Steady) -> CommandResult<u32> {
        steady.synthesise("Hello there.").await.map(|s| s.sample_rate)
    }

    #[test]
    fn the_deadline_follows_the_clip_and_is_capped() {
        assert_eq!(deadline(0, None), FLOOR);
        assert_eq!(deadline(60, Some(60.0)), Duration::from_secs(9));
        assert_eq!(deadline(60, None), Duration::from_secs(9));
        assert_eq!(deadline(100_000, Some(10.0)), CAP);
        assert_eq!(deadline(60, Some(0.0)), Duration::from_secs(9));
    }

    #[tokio::test(start_paused = true)]
    async fn the_chosen_voice_is_used_and_the_backup_never_built() {
        let primary = Fake::new(PRIMARY, None, vec![]);
        let builds = Arc::new(AtomicUsize::new(0));
        let backup = Fake::new(BACKUP, None, vec![]);
        let steady = Steady::new(primary.clone(), Some(maker(builds.clone(), 0, backup)));
        assert_eq!(said(&steady).await.unwrap(), PRIMARY);
        assert_eq!(said(&steady).await.unwrap(), PRIMARY);
        assert_eq!(builds.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hang_is_said_by_the_backup_and_the_voice_left_alone_for_a_minute() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Hang]);
        let backup = Fake::new(BACKUP, None, vec![]);
        let builds = Arc::new(AtomicUsize::new(0));
        let steady = Steady::new(primary.clone(), Some(maker(builds.clone(), 0, backup)));

        let before = Instant::now();
        assert_eq!(said(&steady).await.unwrap(), BACKUP);
        assert!(before.elapsed() >= deadline(12, None));
        assert_eq!(primary.calls(), 1);

        tokio::time::advance(Duration::from_secs(30)).await;
        assert_eq!(said(&steady).await.unwrap(), BACKUP);
        assert_eq!(primary.calls(), 1);
        assert_eq!(builds.load(Ordering::SeqCst), 1);

        tokio::time::advance(Duration::from_secs(31)).await;
        assert_eq!(said(&steady).await.unwrap(), PRIMARY);
        assert_eq!(primary.calls(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_quick_failure_with_no_backup_is_tried_once_more() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Fail]);
        let steady = Steady::new(primary.clone(), None);
        assert_eq!(said(&steady).await.unwrap(), PRIMARY);
        assert_eq!(primary.calls(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_quick_failure_twice_is_an_error() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Fail, Step::Fail]);
        let steady = Steady::new(primary.clone(), None);
        assert!(said(&steady).await.is_err());
        assert_eq!(primary.calls(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hang_with_no_backup_is_an_error_without_a_retry() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Hang]);
        let steady = Steady::new(primary.clone(), None);
        let error = said(&steady).await.unwrap_err();
        assert_eq!(error.code, codes::NETWORK);
        assert_eq!(primary.calls(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_backup_that_could_not_be_built_is_tried_again_next_time() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Hang]);
        let backup = Fake::new(BACKUP, None, vec![]);
        let builds = Arc::new(AtomicUsize::new(0));
        let steady = Steady::new(primary.clone(), Some(maker(builds.clone(), 1, backup)));

        assert!(said(&steady).await.is_err());
        assert_eq!(builds.load(Ordering::SeqCst), 1);

        assert_eq!(said(&steady).await.unwrap(), BACKUP);
        assert_eq!(builds.load(Ordering::SeqCst), 2);
        assert_eq!(primary.calls(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_rate_is_the_backups_while_the_voice_is_failing() {
        let primary = Fake::new(PRIMARY, Some(50.0), vec![Step::Hang]);
        let backup = Fake::new(BACKUP, Some(400.0), vec![]);
        let builds = Arc::new(AtomicUsize::new(0));
        let steady = Steady::new(primary.clone(), Some(maker(builds, 0, backup)));

        assert_eq!(steady.rate(), Some(50.0));
        assert!(!steady.standing_in());
        assert_eq!(said(&steady).await.unwrap(), BACKUP);
        assert_eq!(steady.rate(), Some(400.0));
        assert!(steady.standing_in());

        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(steady.rate(), Some(50.0));
        assert!(!steady.standing_in());
    }

    #[tokio::test(start_paused = true)]
    async fn clips_are_kept_as_the_chosen_voices_and_as_nobodys_while_it_is_failing() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Hang]);
        let backup = Fake::new(BACKUP, None, vec![]);
        let steady = Steady::new(primary, Some(maker(Arc::default(), 0, backup)));
        let chosen = Some(format!("{PRIMARY}: One sec."));
        assert_eq!(steady.kept_as("One sec."), chosen);
        assert_eq!(said(&steady).await.unwrap(), BACKUP);
        assert_eq!(steady.kept_as("One sec."), None);
        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(steady.kept_as("One sec."), chosen);
    }

    #[tokio::test(start_paused = true)]
    async fn a_text_the_voice_refuses_is_handed_back_and_changes_nothing() {
        let primary = Fake::new(PRIMARY, None, vec![Step::Refuse]);
        let backup = Fake::new(BACKUP, None, vec![]);
        let builds = Arc::new(AtomicUsize::new(0));
        let steady = Steady::new(primary.clone(), Some(maker(builds.clone(), 0, backup)));

        assert_eq!(said(&steady).await.unwrap_err().code, codes::INVALID);
        assert_eq!(primary.calls(), 1, "not asked again");
        assert_eq!(builds.load(Ordering::SeqCst), 0);
        assert!(!steady.standing_in());
        assert_eq!(said(&steady).await.unwrap(), PRIMARY);
    }
}
