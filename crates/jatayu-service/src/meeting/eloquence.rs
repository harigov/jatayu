//! Scoring how well the owner put it in a meeting: the background half of
//! `jatayu_core::meeting::eloquence`.
//!
//! One meeting of a vault is judged at a time. Nothing here holds the vault
//! while a model thinks: a minute of that would keep a closed vault's write
//! claim, and a locked one has nothing to write to anyway. The vault is asked
//! for again afterwards, and the answer dropped when it is not there.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use jatayu_core::llm::ModelAccess;
use jatayu_core::meeting::eloquence::{
    self, CHECK_MEETINGS, Checked, Eloquence, EloquenceCheckMeeting, EloquenceCheckView,
    EloquenceReport, Judgement, Sample,
};
use jatayu_core::meeting::{Stage, Transcript, speaking, words};
use jatayu_core::{NoteId, Vault};

use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};

/// How long one answer may take: what the meeting's notes are given, since
/// this is the same model reading much the same.
const TIMEOUT: Duration = Duration::from_secs(180);

/// What this session knows about one vault's scoring.
#[derive(Default)]
struct VaultState {
    /// Held while a meeting is being judged.
    turn: Arc<tokio::sync::Mutex<()>>,
    /// Meetings waiting for their turn in the background.
    queued: HashSet<NoteId>,
    /// The check is running.
    checking: bool,
    /// What went wrong the last time it did.
    problem: Option<String>,
    /// Meetings already found to have too little of the owner to score, so the
    /// check's list does not open them every time it is drawn. One leaves when
    /// its words or speakers change, which is what [`score_later`] is told of.
    short: HashSet<NoteId>,
}

static VAULTS: LazyLock<Mutex<HashMap<PathBuf, VaultState>>> = LazyLock::new(Mutex::default);

fn state<T>(vault: &Path, f: impl FnOnce(&mut VaultState) -> T) -> T {
    let mut vaults = VAULTS.lock().unwrap_or_else(PoisonError::into_inner);
    f(vaults.entry(vault.to_path_buf()).or_default())
}

/// Why a meeting came away without a score.
enum Unscored {
    /// The model could not be asked, or did not answer.
    Model(CommandError),
    /// It answered, twice, with something that does not hold up.
    Answer,
    /// The owner's lines changed while it was thinking.
    Changed,
}

impl From<CommandError> for Unscored {
    fn from(e: CommandError) -> Self {
        Self::Model(e)
    }
}

impl From<Unscored> for CommandError {
    fn from(why: Unscored) -> Self {
        match why {
            Unscored::Model(e) => e,
            Unscored::Answer => CommandError::new(
                codes::AGENT,
                "the model did not give a score that rests on your own words",
            ),
            Unscored::Changed => CommandError::new(
                codes::CONFLICT,
                "the transcript changed while it was being judged; try again",
            ),
        }
    }
}

/// One fresh conversation about `sample`, and one more when the first answer
/// does not hold up.
async fn judge(access: &ModelAccess, sample: &Sample) -> Result<Judgement, Unscored> {
    let client = crate::llm::client_for(access)
        .map_err(|e| CommandError::new(codes::AGENT, format!("could not reach the model: {e}")))?;
    for _ in 0..2 {
        let asked = crate::quick::run_prompt_within(
            client.clone(),
            &access.config.model,
            &eloquence::rubric(),
            &sample.message(),
            eloquence::schema(),
            TIMEOUT,
        )
        .await;
        match asked {
            Ok(answer) => match eloquence::parse(&answer, sample) {
                Ok(judgement) => return Ok(judgement),
                Err(why) => tracing::warn!(why, "an eloquence answer was refused"),
            },
            Err(e) if e.message == crate::quick::NO_ANSWER => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(Unscored::Answer)
}

/// Every part's words are the finished ones. A transcript written before parts
/// were kept is finished when its recording is done, or gone.
fn is_final(vault: &Vault, transcript: &Transcript) -> bool {
    if !transcript.parts.is_empty() {
        return transcript.parts.iter().all(|p| p.is_final);
    }
    transcript
        .recording_id
        .and_then(|id| vault.recording(id).ok())
        .is_none_or(|r| r.stage == Stage::Done)
}

/// The score `transcript` has, when it was made by `method` from the lines it
/// has now.
fn standing<'a>(transcript: &'a Transcript, method: &str) -> Option<&'a Eloquence> {
    transcript
        .eloquence
        .as_ref()
        .filter(|e| e.method() == method && e.judged_from == eloquence::judged_from(transcript))
}

/// Put a score on the transcript. A second scoring kept for the check goes
/// with the first it was to be set against: one by another model, or of other
/// lines, says nothing about this one.
fn set_score(transcript: &mut Transcript, score: Eloquence) {
    let same = transcript
        .eloquence
        .as_ref()
        .is_some_and(|e| e.method() == score.method() && e.judged_from == score.judged_from);
    if !same && let Some(check) = &mut transcript.eloquence_check {
        check.again = None;
    }
    transcript.eloquence = Some(score);
}

/// Save what was judged, on the vault at `path` if that is still the one open
/// and its lines are still those judged.
async fn keep(
    svc: &Arc<Service>,
    path: &Path,
    note_id: NoteId,
    judged_from: String,
    change: impl FnOnce(&mut Transcript) + Send + 'static,
) -> Result<Transcript, Unscored> {
    let vault = still_open(svc, path)?;
    let kept = blocking(move || Ok(vault.keep_eloquence(note_id, Some(&judged_from), change)?))
        .await?
        .ok_or(Unscored::Changed)?;
    if kept.1 {
        svc.events().changed(Change::new(Kind::Observation, Op::Updated));
    }
    Ok(kept.0)
}

fn still_open(svc: &Arc<Service>, path: &Path) -> CommandResult<Arc<Vault>> {
    let vault = svc.require()?;
    if vault.path() != path {
        return Err(CommandError::new(codes::NO_VAULT, "that vault is no longer open"));
    }
    Ok(vault)
}

/// Score the meeting whose words are in note `note_id`, when scoring is
/// switched on and the meeting has none that still stands. In the background,
/// and best effort: a meeting's notes never wait for it, nor fail for it.
///
/// Called once the finished transcript is saved, and again when who said what
/// in it has changed.
pub(crate) fn score_later(svc: &Arc<Service>, note_id: NoteId) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else { return };
    let Some(path) = svc.get().map(|v| v.path().to_path_buf()) else { return };
    let (first, turn) = state(&path, |s| {
        s.short.remove(&note_id);
        (s.queued.insert(note_id), s.turn.clone())
    });
    if !first {
        return;
    }
    let svc = svc.clone();
    runtime.spawn(async move {
        let _turn = turn.lock().await;
        // Out of the queue before the lines are read: a change from here on
        // wants judging again.
        state(&path, |s| s.queued.remove(&note_id));
        match score_if_due(&svc, &path, note_id).await {
            Ok(true) => svc.events().changed(Change::new(Kind::Transcript, Op::Updated)),
            Ok(false) => {}
            // Whoever changed the lines has asked again.
            Err(Unscored::Changed) => {}
            Err(Unscored::Answer) => {
                tracing::warn!(note = %note_id, "no eloquence score: no answer held up");
            }
            Err(Unscored::Model(e)) => {
                tracing::warn!(note = %note_id, code = %e.code, "no eloquence score");
            }
        }
    });
}

/// [`score_later`]'s own work: whether a score was made and kept.
async fn score_if_due(svc: &Arc<Service>, path: &Path, note_id: NoteId) -> Result<bool, Unscored> {
    let vault = still_open(svc, path)?;
    let due = blocking(move || {
        if !vault.meeting_settings()?.eloquence.enabled {
            return Ok(None);
        }
        let Some(method) = vault.eloquence_method()? else { return Ok(None) };
        let Some(transcript) = vault.transcript_for_note(note_id)? else { return Ok(None) };
        if transcript.left_out
            || !is_final(&vault, &transcript)
            || standing(&transcript, &method).is_some()
        {
            return Ok(None);
        }
        let Some(sample) = eloquence::sample(&transcript) else { return Ok(None) };
        Ok(Some((sample, vault.eloquence_access()?)))
    })
    .await?;
    let Some((sample, access)) = due else { return Ok(false) };
    let score =
        judge(&access, &sample).await?.into_eloquence(access.config.model.model.clone(), svc.now());
    keep(svc, path, note_id, sample.judged_from().to_string(), move |t| set_score(t, score))
        .await?;
    Ok(true)
}

/// Why there is nothing to sample, for the person who asked.
fn why_no_sample(transcript: &Transcript) -> String {
    let Some(owner) = transcript.owner().filter(|_| !transcript.room) else {
        return "your voice was not told apart from the others in this meeting".into();
    };
    if speaking::whose_is_unsure(transcript, owner.key) {
        return "nobody else was invited and no call was heard, so a meeting in a room cannot be \
                told from you alone"
            .into();
    }
    let said: u32 = transcript
        .segments
        .iter()
        .filter(|s| s.speaker == owner.key)
        .map(|s| words::count(&s.text))
        .sum();
    if said as usize >= eloquence::MIN_WORDS {
        return "your lines in this meeting are too long to take a sample from".into();
    }
    format!("you said {said} words in this meeting: a score needs {}", eloquence::MIN_WORDS)
}

/// Judge one meeting now, whatever the setting for new ones says: its
/// transcript, with the score on it.
pub(crate) async fn score_now(svc: &Arc<Service>, note_id: NoteId) -> CommandResult<Transcript> {
    let path = svc.require()?.path().to_path_buf();
    let turn = state(&path, |s| s.turn.clone());
    let _turn = turn.lock().await;

    let vault = still_open(svc, &path)?;
    let (sample, access) = blocking(move || {
        let refuse = |why: String| CommandError::new(codes::INVALID, why);
        let transcript = vault
            .transcript_for_note(note_id)?
            .ok_or_else(|| jatayu_core::Error::not_found("transcript", note_id))?;
        if !is_final(&vault, &transcript) {
            return Err(refuse("this meeting's notes are still being written".into()));
        }
        let method = vault.eloquence_method()?;
        let stands = method.as_deref().is_some_and(|m| standing(&transcript, m).is_some());
        if stands && eloquence::held_back(&transcript, vault.eloquence_trusted()?.as_deref()) {
            return Err(refuse("this meeting is scored: rate it yourself to see how".into()));
        }
        let Some(sample) = eloquence::sample(&transcript) else {
            return Err(refuse(why_no_sample(&transcript)));
        };
        Ok((sample, vault.eloquence_access()?))
    })
    .await?;

    let score =
        judge(&access, &sample).await?.into_eloquence(access.config.model.model.clone(), svc.now());
    let judged_from = sample.judged_from().to_string();
    Ok(keep(svc, &path, note_id, judged_from, move |t| set_score(t, score)).await?)
}

/// The meetings the check is made on: the newest with enough of the owner to
/// score, each with its note's title.
fn check_meetings(vault: &Vault) -> CommandResult<Vec<(Transcript, String)>> {
    let mut meetings = Vec::new();
    for (id, note_id) in vault.transcripts_newest_first()? {
        if meetings.len() == CHECK_MEETINGS {
            break;
        }
        if state(vault.path(), |s| s.short.contains(&note_id)) {
            continue;
        }
        let transcript = match vault.transcript(id) {
            Ok(transcript) => transcript,
            Err(e) => {
                tracing::warn!(transcript = %id, code = e.code(), "a transcript will not open");
                continue;
            }
        };
        if transcript.left_out || !is_final(vault, &transcript) {
            continue;
        }
        if eloquence::sample(&transcript).is_none() {
            state(vault.path(), |s| s.short.insert(note_id));
            continue;
        }
        let Ok(note) = vault.note(note_id) else { continue };
        meetings.push((transcript, note.title));
    }
    Ok(meetings)
}

/// Scored twice with the method in use: both scorings, and the owner's mark.
fn checked(transcript: &Transcript, method: &str) -> Option<Checked> {
    let score = standing(transcript, method)?;
    let check = transcript.eloquence_check.as_ref()?;
    Some(Checked {
        first: [
            score.clarity.score,
            score.concision.score,
            score.structure.score,
            score.wording.score,
        ],
        again: check.again?,
        own: check.own,
    })
}

fn report_of(meetings: &[(Transcript, String)], method: &str) -> EloquenceReport {
    let scored: Vec<Checked> = meetings.iter().filter_map(|(t, _)| checked(t, method)).collect();
    eloquence::report(&scored, meetings.len())
}

/// How the check is going. No score of any one meeting is in it.
fn view(vault: &Vault) -> CommandResult<EloquenceCheckView> {
    let method = vault.eloquence_method()?;
    // Asked first: a check that ends while the meetings are read is still
    // running here, not finished without its last scores.
    let (running, problem) = state(vault.path(), |s| (s.checking, s.problem.clone()));
    let meetings = check_meetings(vault)?;
    // Only once there is enough to say: a figure drawn from a few meetings
    // would tell the owner what the unrated ones had been given.
    let report = method.as_deref().map(|m| report_of(&meetings, m)).filter(|r| {
        let needed = eloquence::needed(meetings.len());
        r.meetings as usize >= needed && r.rated as usize >= eloquence::CHECK_FEWEST
    });
    Ok(EloquenceCheckView {
        meetings: meetings
            .into_iter()
            .map(|(t, title)| EloquenceCheckMeeting {
                note_id: t.note_id,
                title,
                started_at: t
                    .parts
                    .first()
                    .map(|p| p.started_at)
                    .or_else(|| {
                        t.recording_id.and_then(|id| vault.recording(id).ok()).map(|r| r.started_at)
                    })
                    .unwrap_or(t.created_at),
                scored: method.as_deref().and_then(|m| checked(&t, m)).is_some(),
                own: t.eloquence_check.as_ref().and_then(|c| c.own),
                locked: eloquence::rating_locked(&t),
            })
            .collect(),
        running,
        problem,
        report,
        trusted: vault.eloquence_trusted()?.is_some(),
        method,
    })
}

pub(crate) async fn check_view(svc: &Arc<Service>) -> CommandResult<EloquenceCheckView> {
    let vault = svc.require()?;
    blocking(move || view(&vault)).await
}

/// Marks the check as no longer running however it ends.
struct Running {
    svc: Arc<Service>,
    path: PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        state(&self.path, |s| s.checking = false);
        self.svc.events().changed(Change::new(Kind::Transcript, Op::Updated));
    }
}

/// Score each of the check's meetings twice, in the background, leaving those
/// already done. Asking while it runs changes nothing.
pub(crate) async fn start_check(svc: &Arc<Service>) -> CommandResult<EloquenceCheckView> {
    let vault = svc.require()?;
    let path = vault.path().to_path_buf();
    let notes: Vec<NoteId> = blocking(move || {
        // Refused here, in words, rather than found out meeting by meeting.
        if !vault.meeting_settings()?.eloquence.enabled {
            return Err(CommandError::new(codes::INVALID, "eloquence scoring is switched off"));
        }
        vault.eloquence_access()?;
        let meetings = check_meetings(&vault)?;
        if meetings.is_empty() {
            return Err(CommandError::new(
                codes::INVALID,
                format!(
                    "no meeting has {} words of yours yet, which is what a score needs",
                    eloquence::MIN_WORDS
                ),
            ));
        }
        Ok(meetings.into_iter().map(|(t, _)| t.note_id).collect())
    })
    .await?;

    let turn = state(&path, |s| {
        let idle = !std::mem::replace(&mut s.checking, true);
        idle.then(|| {
            s.problem = None;
            s.turn.clone()
        })
    });
    if let Some(turn) = turn {
        let running = Running { svc: svc.clone(), path };
        tokio::spawn(async move { run_check(&running, &turn, notes).await });
    }
    check_view(svc).await
}

async fn run_check(running: &Running, turn: &tokio::sync::Mutex<()>, notes: Vec<NoteId>) {
    let Running { svc, path } = running;
    for note_id in notes {
        // Taken for each meeting, so that one asked for by hand does not wait
        // for all of them.
        let _turn = turn.lock().await;
        let problem = match check_one(svc, path, note_id).await {
            Ok(true) => {
                svc.events().changed(Change::new(Kind::Transcript, Op::Updated));
                continue;
            }
            Ok(false) => continue,
            Err(Unscored::Answer) => {
                tracing::warn!(note = %note_id, "no eloquence score: no answer held up");
                "Some meetings could not be scored: the model's answers did not hold up."
            }
            Err(Unscored::Changed) => {
                "A meeting changed while it was being scored. Run the check again."
            }
            // A model that is down or refusing is so for every meeting.
            Err(Unscored::Model(e)) => {
                tracing::warn!(note = %note_id, code = %e.code, "the eloquence check stopped");
                state(path, |s| s.problem = Some(e.message));
                return;
            }
        };
        state(path, |s| s.problem = Some(problem.to_string()));
    }
}

/// Score one meeting of the check until it has two scorings by the method in
/// use: whether anything was asked.
async fn check_one(svc: &Arc<Service>, path: &Path, note_id: NoteId) -> Result<bool, Unscored> {
    let vault = still_open(svc, path)?;
    let due = blocking(move || {
        // Switched off while the check runs: no more words are sent.
        if !vault.meeting_settings()?.eloquence.enabled {
            return Ok(None);
        }
        let access = vault.eloquence_access()?;
        let method = vault.eloquence_method()?.unwrap_or_default();
        let Some(transcript) = vault.transcript_for_note(note_id)? else { return Ok(None) };
        if transcript.left_out || checked(&transcript, &method).is_some() {
            return Ok(None);
        }
        let scored = standing(&transcript, &method).is_some();
        Ok(eloquence::sample(&transcript).map(|sample| (sample, access, scored)))
    })
    .await?;
    let Some((sample, access, scored)) = due else { return Ok(false) };

    // Both scorings are saved together: a first one saved alone would be on
    // the note for the owner to read before they had rated the meeting.
    let first = match scored {
        true => None,
        false => Some(
            judge(&access, &sample)
                .await?
                .into_eloquence(access.config.model.model.clone(), svc.now()),
        ),
    };
    let again = judge(&access, &sample).await?.scores();
    keep(svc, path, note_id, sample.judged_from().to_string(), move |t| {
        if let Some(first) = first {
            set_score(t, first);
        }
        t.eloquence_check.get_or_insert_default().again = Some(again);
    })
    .await?;
    Ok(true)
}

/// The owner's own mark for a meeting that is scored, is one of the check's,
/// or was rated before.
pub(crate) async fn rate(
    svc: &Arc<Service>,
    note_id: NoteId,
    rating: Option<u8>,
) -> CommandResult<EloquenceCheckView> {
    if rating.is_some_and(|r| !(1..=10).contains(&r)) {
        return Err(CommandError::new(codes::INVALID, "a rating is from 1 to 10"));
    }
    let vault = svc.require()?;
    let (view, projected) = blocking(move || {
        let transcript = vault
            .transcript_for_note(note_id)?
            .ok_or_else(|| jatayu_core::Error::not_found("transcript", note_id))?;
        let may_rate = transcript.eloquence.is_some()
            || transcript.eloquence_check.is_some()
            || check_meetings(&vault)?.iter().any(|(t, _)| t.note_id == note_id);
        if !may_rate {
            return Err(CommandError::new(
                codes::INVALID,
                "that meeting has no score to set a rating against",
            ));
        }
        // Asked of the transcript as it is written, so that a score landing
        // meanwhile cannot be rated after it was shown.
        let mut fixed = false;
        let kept = vault.keep_eloquence(note_id, None, |t| {
            let own = t.eloquence_check.as_ref().and_then(|c| c.own);
            if eloquence::rating_locked(t) && rating != own {
                fixed = true;
                return;
            }
            let check = t.eloquence_check.get_or_insert_default();
            check.own = rating;
            if *check == Default::default() {
                t.eloquence_check = None;
            }
        })?;
        if fixed {
            return Err(CommandError::new(
                codes::INVALID,
                "you have seen this meeting's score, so your rating of it can no longer be changed",
            ));
        }
        Ok((view(&vault)?, kept.is_some_and(|(_, projected)| projected)))
    })
    .await?;
    if projected {
        svc.events().changed(Change::new(Kind::Observation, Op::Updated));
    }
    Ok(view)
}

/// Start, or stop, using the scores made the way they are made now. Starting
/// takes a check that passed.
pub(crate) async fn trust(svc: &Arc<Service>, trusted: bool) -> CommandResult<EloquenceCheckView> {
    let vault = svc.require()?;
    let view = blocking(move || {
        let mut settings = vault.meeting_settings()?;
        settings.eloquence.trusted = if trusted {
            let Some(method) = vault.eloquence_method()? else {
                return Err(CommandError::new(codes::INVALID, "no model is set up to score with"));
            };
            let report = report_of(&check_meetings(&vault)?, &method);
            if !report.passed {
                return Err(CommandError::new(
                    codes::INVALID,
                    format!("the scores have not passed the check. {}", report.short_on.join(" ")),
                ));
            }
            Some(method)
        } else {
            None
        };
        vault.save_meeting_settings(&settings)?;
        view(&vault)
    })
    .await?;
    // Whether the scores are drawn has changed, and with it what charts show.
    svc.events().changed(Change::new(Kind::Observation, Op::Updated));
    Ok(view)
}

#[cfg(test)]
#[path = "eloquence_tests.rs"]
mod tests;
