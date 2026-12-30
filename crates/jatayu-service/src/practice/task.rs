//! The background pass: what is left to do to Practice's items, done one at a
//! time.
//!
//! # What a pass does
//!
//! It lists the items with [`work`](PracticeItem::work) on them, takes the one
//! that matters most, does it, and lists again: what somebody did meanwhile is
//! seen before the next is chosen. Marking comes first, because a finished case
//! is what somebody is waiting for; then cases and rounds of questions, then
//! chapters and sets of cards, one step of a set at a time, then cards, which
//! can be asked as they are, and pages last, since the words they go with are
//! already in use.
//!
//! Every write is made to the item as it is now, and only while it still has
//! the work it was doing: it may have been deleted, retried or finished while
//! the model was thinking.
//!
//! # When
//!
//! Shortly after unlock, at once when something leaves work behind ([`wake`]),
//! when an item that failed is due again, and every few minutes besides.
//!
//! # What goes wrong
//!
//! A locked vault, or the task told to stop, ends the pass where it is. A limit
//! on the account waits half an hour and is not counted against anything; what
//! somebody is waiting for says so meanwhile. Any other failure is tried [`TRIES`] times, further apart, and then the item is
//! left with a sentence for the person and a Try again. The count is kept in
//! memory, so a restart tries afresh.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use jatayu_core::PracticeItemId;
use jatayu_core::Vault;
use jatayu_core::llm::ModelTier;
use jatayu_core::practice::{
    PracticeBody, PracticeItem, PracticeKind, PracticePhase, PracticeWork,
};
use jatayu_core::store::practice::PracticeQuery;
use serde::de::DeserializeOwned;
use tokio::sync::watch;
use tokio::time::Instant;

use super::{
    Asker, BACKGROUND, Models, Prompt, Subject, ask_for, decks, draw, import, mark, prepare, sets,
};
use crate::background::{self, Work};
use crate::ctx::Scope;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Level, Notification, Op};
use crate::service::{Service, blocking};
use crate::supervisor::{Outcome, TaskResult};
use crate::worker::{self, Woke};

/// The supervised task's key.
pub const TASK_KEY: &str = "practice";

/// How long after the vault unlocks the first pass starts.
const FIRST: Duration = Duration::from_secs(15);

/// How often a pass runs when nothing prompts one.
const EVERY: Duration = Duration::from_secs(10 * 60);

/// How long after a [`wake`] the pass it brings forward starts. Barely at all:
/// somebody is waiting for their case.
const SOON: Duration = Duration::from_millis(200);

/// How many times a piece of work is tried before it is given up on.
const TRIES: u32 = 3;

/// How long is left after the first failure, and after the second.
const WAITS: [Duration; 2] = [Duration::from_secs(60), Duration::from_secs(5 * 60)];

/// How long a limit on the account is waited out before anything is asked.
const LIMITED: Duration = Duration::from_secs(30 * 60);

/// Ask for a pass soon: something has been left for a model to do.
pub fn wake(svc: &Service) {
    svc.state.practice_wake.notify_one();
}

/// Start the pass if it is not already running. Idempotent. Only a process
/// holding the vault's write claim runs it, and only for a vault that keeps
/// Practice.
pub fn ensure_task(svc: &Arc<Service>, vault: &Arc<Vault>) {
    worker::ensure(svc, vault, TASK_KEY, runs_on, run);
}

/// Whether `vault` is one this task may work on.
fn runs_on(vault: &Vault) -> bool {
    vault.is_writable() && vault.supports_practice()
}

/// The supervised loop. Returns when `stop` turns `true`.
async fn run(svc: Arc<Service>, vault: Arc<Vault>, mut stop: watch::Receiver<bool>) -> TaskResult {
    let wake = svc.state.practice_wake.clone();
    let models = Models::of(&vault);
    let mut tries = Tries::default();
    let begun = svc.now();
    let mut swept = false;
    let mut pass_at = Instant::now() + FIRST;
    loop {
        if *stop.borrow() {
            return Ok(Outcome::Done);
        }
        match worker::rest(&mut stop, Some(&wake), Some(pass_at)).await {
            Woke::Stop => return Ok(Outcome::Done),
            Woke::Rung => {
                pass_at = pass_at.min(Instant::now() + SOON);
            }
            Woke::Due => {
                if !vault.is_unlocked() {
                    pass_at = Instant::now() + EVERY;
                    continue;
                }
                if !swept {
                    swept = true;
                    // What was added since is a deck that is coming in now.
                    let vault = vault.clone();
                    if let Err(e) = blocking(move || decks::sweep(&vault, begun)).await {
                        tracing::debug!(error = %e, "practice: could not clear up after a deck");
                    }
                }
                let desk = Desk { svc: &svc, vault: &vault, asker: &models };
                // A model may take minutes, which a stop does not wait for.
                let Some(due) = worker::unless_stopped(&mut stop, pass(&desk, &mut tries)).await
                else {
                    return Ok(Outcome::Done);
                };
                let latest = Instant::now() + EVERY;
                pass_at = due.map_or(latest, |due| due.min(latest));
            }
        }
    }
}

/// What a piece of work is done with.
pub(super) struct Desk<'a> {
    pub svc: &'a Arc<Service>,
    pub vault: &'a Arc<Vault>,
    pub asker: &'a dyn Asker,
}

/// Why a piece of work was not done.
#[derive(Debug)]
pub(super) enum Trouble {
    /// The vault locked.
    Locked,
    /// A limit on the account, which is waited out.
    Limit,
    /// There is no model to ask.
    NoModel,
    /// Trying again would come to the same: the sentence says why.
    Refused(&'static str),
    /// Anything else, which may go better another time.
    Again(CommandError),
}

impl Trouble {
    /// Whether it would be the same for anything else that was asked now.
    pub(super) fn is_for_all(&self) -> bool {
        matches!(self, Trouble::Locked | Trouble::Limit | Trouble::NoModel)
    }
}

impl From<CommandError> for Trouble {
    fn from(error: CommandError) -> Self {
        if error.is_quota() {
            Trouble::Limit
        } else if error.code == codes::LOCKED {
            Trouble::Locked
        } else {
            Trouble::Again(error)
        }
    }
}

impl From<jatayu_core::Error> for Trouble {
    fn from(error: jatayu_core::Error) -> Self {
        CommandError::from(error).into()
    }
}

impl Desk<'_> {
    /// Ask the Large model and read its answer as a `T`.
    pub(super) async fn ask<T: DeserializeOwned>(&self, prompt: Prompt) -> Result<T, Trouble> {
        self.ask_at(ModelTier::Large, prompt).await
    }

    /// Ask the model of `tier` and read its answer as a `T`.
    pub(super) async fn ask_at<T: DeserializeOwned>(
        &self,
        tier: ModelTier,
        prompt: Prompt,
    ) -> Result<T, Trouble> {
        ask_for(self.asker, tier, prompt, BACKGROUND).await.map_err(|error| {
            // Only the model's own settings are refused as invalid on the
            // way to asking it: see `Vault::model_access`.
            if error.code == codes::INVALID { Trouble::NoModel } else { error.into() }
        })
    }

    /// Read from the vault, on the blocking pool.
    pub(super) async fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce(&Vault) -> CommandResult<T> + Send + 'static,
    ) -> Result<T, Trouble> {
        let vault = self.vault.clone();
        Ok(blocking(move || read(&vault)).await?)
    }

    /// Change an item as it is now, if it is still there and still has `work`
    /// on it. None when it does not, and nothing is written.
    pub(super) async fn write<T: Send + 'static>(
        &self,
        id: PracticeItemId,
        work: PracticeWork,
        change: impl FnOnce(&mut PracticeItem) -> jatayu_core::Result<T> + Send + 'static,
    ) -> Result<Option<T>, Trouble> {
        let vault = self.vault.clone();
        let now = self.svc.now();
        let written = blocking(move || {
            let written = vault.update_practice_item(id, now, |item| {
                if item.work != Some(work) {
                    return Ok(None);
                }
                // Whatever was said about why it was waiting is over.
                item.failure = None;
                change(item).map(Some)
            });
            match written {
                Ok((_, out)) => Ok(out),
                Err(jatayu_core::Error::NotFound { .. }) => Ok(None),
                Err(e) => Err(e.into()),
            }
        })
        .await?;
        if written.is_some() {
            self.changed();
        }
        Ok(written)
    }

    /// Take the work off an item that turns out to have nothing to do.
    pub(super) async fn settle(
        &self,
        id: PracticeItemId,
        work: PracticeWork,
    ) -> Result<(), Trouble> {
        self.write(id, work, |item| {
            item.work = None;
            Ok(())
        })
        .await
        .map(drop)
    }

    /// Tell an open window that items have changed.
    pub(super) fn changed(&self) {
        self.svc.events().changed(Change::new(Kind::PracticeItem, Op::Updated));
    }

    /// Say that something is finished. The title only: a case's brief and
    /// what came of it are not for a lock screen.
    pub(super) fn tell(&self, id: PracticeItemId, title: String) {
        self.svc.events().notify(
            Notification::new(Level::Info, title)
                .domain(Scope::Practice)
                .for_user()
                .key(format!("practice:{id}")),
        );
    }
}

/// What has failed, and when it may be tried again.
#[derive(Default)]
pub(super) struct Tries {
    items: HashMap<(PracticeItemId, PracticeWork), Attempt>,
    /// Nothing is asked before this: the account is at its limit.
    limited_until: Option<Instant>,
}

struct Attempt {
    failed: u32,
    again: Instant,
}

impl Tries {
    fn limited(&self, now: Instant) -> bool {
        self.limited_until.is_some_and(|until| until > now)
    }

    fn resting(&self, key: (PracticeItemId, PracticeWork), now: Instant) -> bool {
        self.items.get(&key).is_some_and(|attempt| attempt.again > now)
    }

    /// Count a failure, and say whether that was the last try.
    fn failed(&mut self, key: (PracticeItemId, PracticeWork), now: Instant) -> bool {
        let attempt = self.items.entry(key).or_insert(Attempt { failed: 0, again: now });
        attempt.failed += 1;
        match WAITS.get(attempt.failed as usize - 1) {
            Some(wait) if attempt.failed < TRIES => {
                attempt.again = now + *wait;
                false
            }
            _ => true,
        }
    }

    /// Leave an item alone for a while: what became of it could not be
    /// written down, or there is no model to do it.
    fn rest(&mut self, key: (PracticeItemId, PracticeWork), now: Instant) {
        self.items.insert(key, Attempt { failed: 0, again: now + LIMITED });
    }

    /// Forget what is no longer waiting to be done.
    fn keep(&mut self, working: &[PracticeItem]) {
        let waiting: HashSet<_> = working.iter().filter_map(key).collect();
        self.items.retain(|key, _| waiting.contains(key));
    }

    /// When the next thing that is waiting may be tried.
    fn next_due(&self, now: Instant) -> Option<Instant> {
        match self.limited_until.filter(|until| *until > now) {
            Some(until) => Some(until),
            None => self.items.values().map(|attempt| attempt.again).filter(|at| *at > now).min(),
        }
    }
}

fn key(item: &PracticeItem) -> Option<(PracticeItemId, PracticeWork)> {
    Some((item.id, item.work?))
}

/// What is done first: the lower, the sooner.
fn rank(item: &PracticeItem) -> u8 {
    match (item.work, item.kind()) {
        (Some(PracticeWork::Mark), _) => 0,
        (Some(PracticeWork::Prepare), PracticeKind::Case | PracticeKind::Gaps) => 1,
        (Some(PracticeWork::Prepare), PracticeKind::Import | PracticeKind::Set) => 2,
        (Some(PracticeWork::Prepare), PracticeKind::Card) => 3,
        _ => 4,
    }
}

/// One pass: see the module docs. Answers when something that was left is
/// due, if anything was.
pub(super) async fn pass(desk: &Desk<'_>, tries: &mut Tries) -> Option<Instant> {
    loop {
        if !crate::files::still_open(desk.svc, desk.vault) {
            break;
        }
        if tries.limited(Instant::now()) {
            say_limited(desk).await;
            break;
        }
        let working =
            match desk.read(|vault| Ok(vault.practice_items(&PracticeQuery::working())?)).await {
                Ok(working) => working,
                Err(e) => {
                    tracing::debug!(trouble = ?e, "practice: could not list what there is to do");
                    break;
                }
            };
        tries.keep(&working);
        let now = Instant::now();
        let next = working
            .iter()
            .filter(|item| key(item).is_some_and(|key| !tries.resting(key, now)))
            .min_by_key(|item| (rank(item), item.created_at, item.id));
        let Some((id, work)) = next.and_then(key) else { break };
        let kind = next.map(PracticeItem::kind);

        let outcome = {
            let _at_work = background::working(desk.svc, Work::Practice);
            attempt(desk, id, work).await
        };
        let given_up = match outcome {
            Ok(()) => {
                tries.items.remove(&(id, work));
                continue;
            }
            Err(Trouble::Locked) => break,
            Err(Trouble::Limit) => {
                tries.limited_until = Some(Instant::now() + LIMITED);
                continue;
            }
            // A card can be asked without its questions, so it is not worth
            // telling anybody that there is no model to write them. They are
            // written when there is one.
            Err(Trouble::NoModel)
                if kind == Some(PracticeKind::Card) && work == PracticeWork::Prepare =>
            {
                let cards = working.iter().filter(|item| item.kind() == PracticeKind::Card);
                for key in cards.filter_map(key) {
                    tries.rest(key, Instant::now());
                }
                continue;
            }
            Err(Trouble::NoModel) => Some(no_model(work)),
            Err(Trouble::Refused(why)) => Some(why),
            Err(Trouble::Again(e)) => {
                tracing::debug!(error = %e, %id, ?work, "practice: a try that did not come off");
                if !tries.failed((id, work), Instant::now()) {
                    continue;
                }
                kind.map(|kind| gave_up(work, kind))
            }
        };
        match give_up(desk, id, work, given_up).await {
            Ok(()) => {
                tries.items.remove(&(id, work));
            }
            Err(Trouble::Locked) => break,
            Err(e) => {
                tracing::debug!(trouble = ?e, %id, "practice: could not give up on an item");
                tries.rest((id, work), Instant::now());
            }
        }
    }
    tries.next_due(Instant::now())
}

/// Do one item's work.
async fn attempt(desk: &Desk<'_>, id: PracticeItemId, work: PracticeWork) -> Result<(), Trouble> {
    let subject = desk
        .read(move |vault| match Subject::read(vault, id) {
            Ok(subject) => Ok(Some(subject)),
            Err(e) if e.code == codes::NOT_FOUND => Ok(None),
            Err(e) => Err(e),
        })
        .await?;
    let Some(subject) = subject else { return Ok(()) };
    let phase = subject.item.phase();
    match (work, &subject.item.body) {
        (PracticeWork::Mark, PracticeBody::Case(case)) if case.phase == PracticePhase::Marking => {
            mark::case(desk, &subject, case).await
        }
        (PracticeWork::Prepare, PracticeBody::Card(card)) => {
            prepare::card(desk, &subject, card).await
        }
        (PracticeWork::Prepare, PracticeBody::Case(case))
            if phase == Some(PracticePhase::Preparing) =>
        {
            prepare::case(desk, &subject, case).await
        }
        (PracticeWork::Prepare, PracticeBody::Gaps(gaps))
            if phase == Some(PracticePhase::Preparing) =>
        {
            prepare::round(desk, &subject, gaps).await
        }
        (PracticeWork::Prepare, PracticeBody::Import(import)) => {
            import::chapter(desk, &subject, import).await
        }
        (PracticeWork::Prepare, PracticeBody::Set(set)) => sets::step(desk, &subject, set).await,
        (PracticeWork::Draw, _) => draw::page(desk, &subject).await,
        _ => desk.settle(id, work).await,
    }
}

/// Take the work off an item and leave `why` on it. A page that could not be
/// drawn is simply not asked for any more: the words are all there.
async fn give_up(
    desk: &Desk<'_>,
    id: PracticeItemId,
    work: PracticeWork,
    why: Option<&'static str>,
) -> Result<(), Trouble> {
    desk.write(id, work, move |item| {
        item.work = None;
        if work == PracticeWork::Draw {
            match &mut item.body {
                PracticeBody::Card(card) => card.wanted = None,
                PracticeBody::Case(case) => case.wanted = None,
                PracticeBody::Gaps(_) | PracticeBody::Import(_) | PracticeBody::Set(_) => {}
            }
        } else {
            item.failure = why.map(str::to_string);
        }
        Ok(())
    })
    .await
    .map(drop)
}

/// Say on what somebody is waiting for that it waits for the account, and
/// leave the work on it. A card or a page is not waited for.
async fn say_limited(desk: &Desk<'_>) {
    let waiting = desk
        .read(|vault| {
            let mut working = vault.practice_items(&PracticeQuery::working())?;
            working.retain(|item| {
                item.kind() != PracticeKind::Card
                    && item.work != Some(PracticeWork::Draw)
                    && item.failure.is_none()
            });
            Ok(working.iter().filter_map(key).collect::<Vec<_>>())
        })
        .await;
    for (id, work) in waiting.unwrap_or_default() {
        let said = desk
            .write(id, work, |item| {
                item.failure = Some(LIMIT_REACHED.to_string());
                Ok(())
            })
            .await;
        if let Err(e) = said {
            tracing::debug!(trouble = ?e, %id, "practice: could not say what an item waits for");
        }
    }
}

const LIMIT_REACHED: &str =
    "The model’s account has reached its limit for now; this will be done when it can be.";

fn gave_up(work: PracticeWork, kind: PracticeKind) -> &'static str {
    match (work, kind) {
        (PracticeWork::Mark, _) => {
            "The case could not be marked; press Try again, or mark it yourself."
        }
        (_, PracticeKind::Case) => "The case could not be written; press Try again.",
        (_, PracticeKind::Gaps) => "The questions could not be written; press Try again.",
        (_, PracticeKind::Import) => "That part could not be read; press Try again.",
        (_, PracticeKind::Set) => {
            "The set could not be finished; press Try again, and it goes on from where it stopped."
        }
        (_, PracticeKind::Card) => {
            "Questions could not be written for this card; it can be asked as it is, or press \
             Try again."
        }
    }
}

fn no_model(work: PracticeWork) -> &'static str {
    if work == PracticeWork::Mark {
        "No model is set up to mark this; choose one in Settings → Models and press Try again, or \
         mark it yourself."
    } else {
        "No model is set up to write this; choose one in Settings → Models and press Try again."
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use jatayu_core::practice::{CaseMode, PracticeCard, PracticeCase, PracticeOrigin};
    use jiff::Timestamp;
    use serde_json::{Value, json};

    use super::*;
    use crate::speech::transcribe::BoxFuture;

    /// A model that answers what it was told to, in order.
    #[derive(Default)]
    pub(crate) struct Scripted {
        answers: Mutex<VecDeque<CommandResult<Value>>>,
        asked: Mutex<Vec<Prompt>>,
    }

    impl Scripted {
        pub(crate) fn new(answers: impl IntoIterator<Item = Value>) -> Self {
            let answers = answers.into_iter().map(Ok).collect();
            Self { answers: Mutex::new(answers), asked: Mutex::default() }
        }

        pub(crate) fn failing(code: &'static str, message: &str) -> Self {
            let answers = VecDeque::from([Err(CommandError::new(code, message))]);
            Self { answers: Mutex::new(answers), asked: Mutex::default() }
        }

        pub(crate) fn asked(&self) -> Vec<Prompt> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Asker for Scripted {
        fn ask<'a>(
            &'a self,
            _tier: ModelTier,
            prompt: Prompt,
            _within: Duration,
        ) -> BoxFuture<'a, CommandResult<Value>> {
            self.asked.lock().unwrap().push(prompt);
            let answer = self.answers.lock().unwrap().pop_front().unwrap_or_else(|| {
                Err(CommandError::new(codes::QUICK, "nothing more was scripted"))
            });
            Box::pin(async move { answer })
        }
    }

    /// A vault of its own with a service round it.
    pub(crate) struct Bench {
        pub svc: Arc<Service>,
        pub vault: Arc<Vault>,
        pub dir: tempfile::TempDir,
    }

    impl Bench {
        pub(crate) fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let vault = jatayu_vault::create(
                dir.path(),
                jatayu_core::VaultConfig { password: None, ..Default::default() },
            )
            .unwrap();
            let svc = Arc::new(Service::new());
            let vault = svc.set(vault);
            Self { svc, vault, dir }
        }

        pub(in crate::practice) fn desk<'a>(&'a self, asker: &'a Scripted) -> Desk<'a> {
            Desk { svc: &self.svc, vault: &self.vault, asker }
        }

        pub(in crate::practice) async fn pass(&self, asker: &Scripted, tries: &mut Tries) {
            pass(&self.desk(asker), tries).await;
        }

        /// Add an item with `work` on it.
        pub(crate) fn add(
            &self,
            mut item: PracticeItem,
            work: Option<PracticeWork>,
        ) -> PracticeItem {
            item.work = work;
            self.vault.add_practice_item(&item).unwrap();
            item
        }

        pub(crate) fn item(&self, id: PracticeItemId) -> PracticeItem {
            self.vault.practice_item(id).unwrap()
        }

        pub(crate) fn items(&self) -> Vec<PracticeItem> {
            self.vault.practice_items(&PracticeQuery::default()).unwrap()
        }
    }

    pub(crate) fn item(body: PracticeBody) -> PracticeItem {
        PracticeItem::new(None, PracticeOrigin::Written, body, Timestamp::now())
    }

    pub(crate) fn a_card() -> PracticeItem {
        item(PracticeBody::Card(PracticeCard::new("A future does nothing until polled.")))
    }

    fn a_case() -> PracticeItem {
        item(PracticeBody::Case(PracticeCase::new(CaseMode::Decide, "pricing")))
    }

    fn questions() -> Value {
        json!({ "questions": [{ "rung": "recall", "ask": "What is it?", "answer": "That." }] })
    }

    /// Make everything that is resting due now.
    fn hurry(tries: &mut Tries) {
        for attempt in tries.items.values_mut() {
            attempt.again = Instant::now();
        }
    }

    #[test]
    fn marking_comes_first_and_pages_last() {
        let ranked = |mut item: PracticeItem, work| {
            item.work = Some(work);
            rank(&item)
        };
        let mark = ranked(a_case(), PracticeWork::Mark);
        let case = ranked(a_case(), PracticeWork::Prepare);
        let card = ranked(a_card(), PracticeWork::Prepare);
        let page = ranked(a_case(), PracticeWork::Draw);
        assert!(mark < case && case < card && card < page);
    }

    #[tokio::test]
    async fn three_tries_and_then_a_sentence() {
        let bench = Bench::new();
        let case = bench.add(a_case(), Some(PracticeWork::Prepare));
        let asker = Scripted::default();
        let mut tries = Tries::default();
        for _ in 0..2 {
            bench.pass(&asker, &mut tries).await;
            assert_eq!(bench.item(case.id).work, Some(PracticeWork::Prepare));
            // Not due yet, so another pass asks nothing.
            let before = asker.asked().len();
            bench.pass(&asker, &mut tries).await;
            assert_eq!(asker.asked().len(), before);
            hurry(&mut tries);
        }
        bench.pass(&asker, &mut tries).await;
        let after = bench.item(case.id);
        assert_eq!(after.work, None);
        assert_eq!(after.failure.as_deref(), Some(gave_up(PracticeWork::Prepare, after.kind())));
        assert!(tries.items.is_empty());
    }

    #[tokio::test]
    async fn a_limit_waits_and_is_not_a_try() {
        let bench = Bench::new();
        let case = bench.add(a_case(), Some(PracticeWork::Prepare));
        let asker = Scripted::failing(codes::QUOTA_REACHED, "used up");
        let mut tries = Tries::default();
        let due = pass(&bench.desk(&asker), &mut tries).await;
        assert!(due.is_some_and(|at| at > Instant::now() + LIMITED / 2));
        assert!(tries.items.is_empty());
        bench.pass(&asker, &mut tries).await;
        assert_eq!(asker.asked().len(), 1, "nothing is asked while waiting");
        let after = bench.item(case.id);
        assert_eq!(after.work, Some(PracticeWork::Prepare), "it is still to be done");
        assert_eq!(after.failure.as_deref(), Some(LIMIT_REACHED), "and says what it waits for");
    }

    #[tokio::test]
    async fn only_what_is_waited_for_mentions_the_limit() {
        let bench = Bench::new();
        let card = bench.add(a_card(), Some(PracticeWork::Prepare));
        let page = bench.add(a_case(), Some(PracticeWork::Draw));
        let mut tries = Tries::default();
        bench.pass(&Scripted::failing(codes::QUOTA_REACHED, "used up"), &mut tries).await;
        for id in [card.id, page.id] {
            let after = bench.item(id);
            assert!(after.work.is_some() && after.failure.is_none());
        }
    }

    #[tokio::test]
    async fn what_was_said_of_the_limit_goes_once_the_work_is_done() {
        let bench = Bench::new();
        let card = bench.add(a_card(), Some(PracticeWork::Prepare));
        bench
            .vault
            .update_practice_item(card.id, Timestamp::now(), |item| {
                item.failure = Some(LIMIT_REACHED.to_string());
                Ok(())
            })
            .unwrap();
        bench.pass(&Scripted::new([questions()]), &mut Tries::default()).await;
        let after = bench.item(card.id);
        assert_eq!((after.work, after.failure), (None, None));
    }

    #[tokio::test]
    async fn with_no_model_a_case_says_so_and_a_card_does_not() {
        let bench = Bench::new();
        let case = bench.add(a_case(), Some(PracticeWork::Prepare));
        let card = bench.add(a_card(), Some(PracticeWork::Prepare));
        let mut tries = Tries::default();
        bench.pass(&Scripted::failing(codes::INVALID, "no model"), &mut tries).await;
        assert!(bench.item(case.id).failure.is_some());
        // The case took the one scripted answer; the card has its own.
        assert_eq!(bench.item(card.id).work, Some(PracticeWork::Prepare));
        hurry(&mut tries);
        bench.pass(&Scripted::failing(codes::INVALID, "no model"), &mut tries).await;
        let after = bench.item(card.id);
        assert_eq!((after.work, after.failure), (Some(PracticeWork::Prepare), None));

        // Written once there is a model for it.
        hurry(&mut tries);
        bench.pass(&Scripted::new([questions()]), &mut tries).await;
        assert!(!bench.item(card.id).card().unwrap().questions.is_empty());
    }

    #[tokio::test]
    async fn an_item_deleted_or_changed_meanwhile_is_left_alone() {
        let bench = Bench::new();
        let card = bench.add(a_card(), Some(PracticeWork::Prepare));
        let asker = Scripted::new([questions()]);
        let desk = bench.desk(&asker);
        let subject = Subject::read(&bench.vault, card.id).unwrap();

        desk.settle(card.id, PracticeWork::Prepare).await.unwrap();
        prepare::card(&desk, &subject, subject.item.card().unwrap()).await.unwrap();
        assert!(bench.item(card.id).card().unwrap().questions.is_empty());

        bench.vault.delete_practice_item(card.id).unwrap();
        desk.settle(card.id, PracticeWork::Prepare).await.unwrap();
        attempt(&desk, card.id, PracticeWork::Prepare).await.unwrap();
        assert!(bench.items().is_empty());
    }

    #[tokio::test]
    async fn work_that_makes_no_sense_is_taken_off() {
        let bench = Bench::new();
        let card = bench.add(a_card(), Some(PracticeWork::Mark));
        let asker = Scripted::default();
        bench.pass(&asker, &mut Tries::default()).await;
        assert_eq!(bench.item(card.id).work, None);
        assert!(asker.asked().is_empty());
    }
}
