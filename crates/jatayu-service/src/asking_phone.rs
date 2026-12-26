//! Asking the person on their phone.
//!
//! A run, a project or a job that needs a yes or an answer while the person
//! is away asks in the app on their phone when it can be reached
//! ([`Service::has_phone_app`]). The question is a notice from the
//! `questions` source with its answers on it and [`Reply::Ask`], pushed to
//! the app; a tap opens it, and answering it ([`Service::answer_notice`])
//! hands the answer to the run that waits.
//!
//! # Things decided here
//!
//! - **The notice is the record.** [`Asker::records`] is true, so the gate
//!   and the recording asker raise no second notice for the same question.
//! - **Only the phone gets it.** The question is delivered on the phone and
//!   nowhere else ([`Service::notice_on`]), so beside a desk's panel card
//!   ([`crate::asking::DeskOrPhone`]) the same question is not shown twice on
//!   this computer. The router's own choice would put it on the panel, or say
//!   it aloud in a voice session, where nothing could take the answer.
//! - **A yes is to all of it.** A card longer than a notice's detail can hold
//!   ([`MAX_DETAIL_CHARS`]) says how much is not shown, and offers no yes: it
//!   is read whole in Jatayu, on the desk's card or as a suggestion.
//! - **Silence is later where that is offered**, no otherwise, and nothing
//!   for a question in words: after [`DESK_WAIT`] the notice is withdrawn.
//! - **A phone that did not take it leaves it to the desk.** The notice did
//!   not reach the app, so the asker says it did not put the question
//!   ([`Asker::put_confirm`], [`Asker::put_ask`]) and the desk card decides;
//!   with no desk, the park rule does -- later where that is offered, no
//!   otherwise, and nothing for a question in words.
//! - **A question nobody waits for is withdrawn**: its run was stopped, it
//!   went unanswered, or it was answered at the desk beside it (then it is
//!   settled as answered there, not withdrawn). A push already on the phone
//!   is left; opening it finds the notice settled.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use jatayu_core::notice::{
    Channel, MAX_DETAIL_CHARS, Notice, NoticeAnswer, NoticeState, Reply, Urgency, ask_title, clip,
    clip_saying_how_much, plain, question_title,
};
use tokio::sync::{oneshot, watch};

use crate::agent::{Asker, ConfirmAnswer};
use crate::asking::DESK_WAIT;
use crate::reach::FromRun;
use crate::service::Service;

/// What an answer to a question nobody waits for says.
pub(crate) const NOT_WAITING: &str = "That question is no longer waiting.";

/// Why a question nobody answered was withdrawn.
const NOBODY_ANSWERED: &str = "no answer came";

/// Why a question whose run stopped waiting was withdrawn.
const STOPPED_WAITING: &str = "the run that asked stopped waiting";

/// Why a question whose run went away was withdrawn.
const DROPPED: &str = "the run that asked went away before an answer came";

/// Why a question no phone took was withdrawn.
const NOT_TAKEN: &str = "no phone took the question";

const YES: &str = "yes";
const NO: &str = "no";
const LATER: &str = "later";
const ALWAYS: &str = "always";

/// The most choices of a question in words that are put as answers; the
/// rest can still be written.
const MOST_CHOICES: usize = 8;

/// The longest a choice's label is.
const LABEL_CHARS: usize = 80;

/// The questions waiting for an answer, by id: the run's end of each. Kept
/// by the [`Service`]; an entry goes when its question is answered or its
/// asker stops waiting.
#[derive(Default)]
pub(crate) struct Waiting(Mutex<HashMap<String, oneshot::Sender<String>>>);

impl Waiting {
    fn register(&self, id: &str) -> oneshot::Receiver<String> {
        let (tx, rx) = oneshot::channel();
        self.lock().insert(id.to_string(), tx);
        rx
    }

    fn take(&self, id: &str) -> Option<oneshot::Sender<String>> {
        self.lock().remove(id)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, oneshot::Sender<String>>> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.lock().len()
    }
}

/// Give the run waiting on the question `id` the answer `value`. The error
/// says nobody waits for it any more.
pub(crate) fn resolve(service: &Service, id: &str, value: &str) -> Result<String, String> {
    let waiting = service.phone_questions.take(id).ok_or(NOT_WAITING)?;
    waiting.send(value.to_string()).map_err(|_| NOT_WAITING.to_string())?;
    Ok("Passed on to what asked.".to_string())
}

/// The person's phone, as somebody a run may ask.
#[derive(Clone)]
pub(crate) struct PhoneAsker {
    service: Arc<Service>,
    from: FromRun,
    /// The id of the desk's card for the question, when it is put there too:
    /// the notice is filed under it so an answer at the desk can settle it.
    id: Option<String>,
    /// Tests: wait as if a phone took every question, whatever the push did
    /// (a service with no vault has no phone to take one).
    #[cfg(test)]
    assume_taken: bool,
}

impl PhoneAsker {
    pub(crate) fn new(service: Arc<Service>, from: FromRun) -> Self {
        Self {
            service,
            from,
            id: None,
            #[cfg(test)]
            assume_taken: false,
        }
    }

    /// Raise the question and register its wait: the notice, pushed to the
    /// phone alone. `title` says what is wanted, `text` is its line, and
    /// `whole` is kept under it when the line is not all of it. `words`: the
    /// person's own words are taken too, not only the answers on it.
    fn put(
        &self,
        title: &str,
        text: &str,
        whole: &str,
        answers: Vec<NoticeAnswer>,
        words: bool,
    ) -> Put {
        let id = self.id.clone().unwrap_or_else(|| format!("ask-{}", uuid::Uuid::now_v7()));
        let key = format!("question:{id}");
        let waiting = self.service.phone_questions.register(&id);
        let mut notice = Notice::new("questions", title, text, Urgency::High, self.service.now())
            .with_answers(answers, None)
            .with_reply(Reply::Ask { id: id.clone(), words })
            .with_key(key.clone())
            .with_conversation(self.from.conversation)
            // Only a reader holding every scope: what is asked about may be
            // a mail's words, a page's address, a file's name.
            .with_domain(Some("all"));
        if !self.from.routine.trim().is_empty() {
            notice = notice.with_about(self.from.routine.as_str());
        }
        // Cut to fit, or run together: what they agree to is all there.
        if notice.text != whole.trim() {
            notice = notice.with_detail(whole);
        }
        let taken = self.service.notice_on(notice, Channel::Push);
        #[cfg(test)]
        let taken = (!self.assume_taken).then_some(taken);
        #[cfg(not(test))]
        let taken = Some(taken);
        Put {
            service: self.service.clone(),
            id,
            key,
            waiting,
            taken,
            stop: self.service.runs_withdrawn(),
            ended: false,
        }
    }
}

/// A yes-or-no question's line: its first two lines read as one sentence,
/// since the first only says what kind of thing is asked about.
pub(crate) fn summary(subject: &str) -> String {
    let mut lines = subject.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    match lines.next() {
        Some(second) => {
            let join = if first.ends_with([':', '.', '?', '!']) { " " } else { ": " };
            format!("{first}{join}{second}")
        }
        None => first.to_string(),
    }
}

/// How a wait ended.
enum Ended {
    /// On the notice.
    Answer(String),
    /// No phone took it: the question was not put.
    NotTaken,
    Silence,
    Stopped,
}

/// A raised question, waited on. Dropped before it is answered -- the run
/// went away, or stopped waiting -- it takes its notice down.
struct Put {
    service: Arc<Service>,
    id: String,
    key: String,
    waiting: oneshot::Receiver<String>,
    /// Whether a phone took it, once that is known.
    taken: Option<oneshot::Receiver<bool>>,
    stop: watch::Receiver<bool>,
    ended: bool,
}

impl Put {
    /// Wait for the answer.
    async fn wait(mut self) -> Ended {
        let stop = self.stop.clone();
        let not_taken = not_taken(self.taken.take());
        let ended = tokio::select! {
            answer = tokio::time::timeout(DESK_WAIT, &mut self.waiting) => match answer {
                Ok(Ok(answer)) => Ended::Answer(answer),
                _ => Ended::Silence,
            },
            () = not_taken => Ended::NotTaken,
            () = told_to_stop(stop) => Ended::Stopped,
        };
        self.ended = true;
        match &ended {
            Ended::Answer(_) => {}
            Ended::NotTaken => self.withdraw(NOT_TAKEN),
            Ended::Silence => self.withdraw(NOBODY_ANSWERED),
            Ended::Stopped => self.withdraw(STOPPED_WAITING),
        }
        ended
    }

    fn withdraw(&self, why: &str) {
        self.service.phone_questions.take(&self.id);
        self.service.settle_notice(&self.key, NoticeState::Withdrawn, why);
    }
}

/// Resolve once `taken` says no phone took the question, and never otherwise:
/// one that did leaves the wait to the answer or its timeout.
async fn not_taken(taken: Option<oneshot::Receiver<bool>>) {
    let Some(taken) = taken else { std::future::pending().await };
    if taken.await != Ok(true) {
        return;
    }
    std::future::pending().await
}

/// Resolve once `stop` turns true, and never otherwise: a sender gone without
/// turning it is "never", not "now".
async fn told_to_stop(mut stop: watch::Receiver<bool>) {
    if stop.wait_for(|stop| *stop).await.is_err() {
        std::future::pending::<()>().await;
    }
}

impl Drop for Put {
    fn drop(&mut self) {
        if !self.ended {
            self.withdraw(DROPPED);
        }
    }
}

impl PhoneAsker {
    /// Build the notice for a confirmation, and wait on it. `Some(None)`:
    /// no phone took the question, so it was not put.
    fn confirm_put(
        &self,
        kind: &str,
        subject: &str,
        can_park: bool,
        site: Option<&str>,
    ) -> BoxFuture<'static, Option<ConfirmAnswer>> {
        let whole = match subject.trim() {
            "" => kind.replace('_', " "),
            // The notice is all of the question there is on a lock screen, and
            // an address can be long: what the yes is to comes before it.
            subject if kind == "own_browser" => {
                format!("{}\n{subject}", crate::asking::OWN_BROWSER_TERMS)
            }
            subject => subject.to_string(),
        };
        // Kept for later, it can be read whole in the app. Anything else is
        // only here, and can't be agreed to unread.
        let after = if can_park {
            "Open Jatayu to read it all."
        } else {
            "That is too long to agree to here. Ask for it in a chat in Jatayu instead."
        };
        let cut = clip_saying_how_much(&whole, MAX_DETAIL_CHARS, after);
        let mut answers = Vec::new();
        if cut.is_none() {
            answers.push(NoticeAnswer::new("Yes", YES));
        }
        answers.push(NoticeAnswer::new("No", NO));
        if can_park {
            answers.push(NoticeAnswer::new("Later", LATER));
        }
        // "Always allow" is a yes as well.
        if let Some(site) = site
            && cut.is_none()
        {
            answers.push(NoticeAnswer::new(format!("Always allow {site}"), ALWAYS));
        }
        let whole = cut.unwrap_or(whole);
        let put = self.put(ask_title(kind), &summary(&whole), &whole, answers, false);
        Box::pin(async move {
            match put.wait().await {
                Ended::Answer(value) => Some(match value.as_str() {
                    YES => ConfirmAnswer::Confirm,
                    ALWAYS => ConfirmAnswer::TrustSite,
                    LATER if can_park => ConfirmAnswer::Later,
                    _ => ConfirmAnswer::Decline,
                }),
                Ended::NotTaken => None,
                // Nobody answered on a phone that took it: later where that
                // is offered, no otherwise.
                Ended::Silence if can_park => Some(ConfirmAnswer::Later),
                // Not later: parking writes to a vault that may be closing.
                Ended::Silence | Ended::Stopped => Some(ConfirmAnswer::Decline),
            }
        })
    }

    /// Build the notice for a question in words, and wait on it. The outer
    /// `None`: no phone took the question, so it was not put.
    fn ask_put(
        &self,
        question: String,
        choices: Vec<String>,
    ) -> BoxFuture<'static, Option<Option<String>>> {
        let answers = choices
            .iter()
            .take(MOST_CHOICES)
            .map(|choice| NoticeAnswer::new(clip(choice, LABEL_CHARS), choice.clone()))
            .collect();
        let title = question_title(&self.from.routine);
        let put = self.put(&title, &plain(&question), &question, answers, true);
        Box::pin(async move {
            match put.wait().await {
                Ended::Answer(answer) => Some(Some(answer)),
                Ended::NotTaken => None,
                Ended::Silence | Ended::Stopped => Some(None),
            }
        })
    }
}

impl Asker for PhoneAsker {
    fn confirm(
        &self,
        kind: &str,
        subject: &str,
        can_park: bool,
        site: Option<&str>,
    ) -> BoxFuture<'static, ConfirmAnswer> {
        let put = self.confirm_put(kind, subject, can_park, site);
        Box::pin(async move {
            match put.await {
                Some(answer) => answer,
                None if can_park => ConfirmAnswer::Later,
                None => ConfirmAnswer::Decline,
            }
        })
    }

    fn ask(&self, question: String, choices: Vec<String>) -> BoxFuture<'static, Option<String>> {
        let put = self.ask_put(question, choices);
        Box::pin(async move { put.await.flatten() })
    }

    fn put_confirm(
        &self,
        kind: &str,
        subject: &str,
        can_park: bool,
        site: Option<&str>,
    ) -> BoxFuture<'static, Option<ConfirmAnswer>> {
        self.confirm_put(kind, subject, can_park, site)
    }

    fn put_ask(
        &self,
        question: String,
        choices: Vec<String>,
    ) -> BoxFuture<'static, Option<Option<String>>> {
        self.ask_put(question, choices)
    }

    fn records(&self) -> bool {
        true
    }

    fn beside_desk(&self, desk_id: &str) -> Option<Arc<dyn Asker>> {
        Some(Arc::new(Self { id: Some(desk_id.to_string()), ..self.clone() }))
    }

    fn desk_answered(&self, answer: &str) {
        if let Some(id) = &self.id {
            let key = format!("question:{id}");
            self.service.settle_answered(&key, answer, Channel::Panel);
            self.service.phone_questions.take(id);
        }
    }
}

/// The word a confirmation's answer is recorded under on a notice.
pub(crate) fn answer_word(answer: ConfirmAnswer) -> &'static str {
    match answer {
        ConfirmAnswer::Confirm => YES,
        ConfirmAnswer::Decline => NO,
        ConfirmAnswer::Later => LATER,
        ConfirmAnswer::TrustSite => ALWAYS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_run() -> FromRun {
        FromRun { routine: "Tidy up".into(), conversation: None, job: None }
    }

    /// A service with no phone, and an asker that waits on its questions as
    /// if a phone had taken them.
    fn asker() -> (Arc<Service>, PhoneAsker) {
        let svc = Arc::new(Service::new());
        let asker = PhoneAsker { assume_taken: true, ..PhoneAsker::new(svc.clone(), from_run()) };
        (svc, asker)
    }

    #[tokio::test]
    async fn a_question_no_phone_took_follows_the_park_rule() {
        // No vault, so no phone takes a push.
        let svc = Arc::new(Service::new());
        let asker = PhoneAsker::new(svc.clone(), from_run());
        assert_eq!(
            asker.confirm("x", "Delete it", true, None).await,
            ConfirmAnswer::Later,
            "nothing to ask: later where that is offered"
        );
        assert_eq!(asker.confirm("x", "Delete it now", false, None).await, ConfirmAnswer::Decline);
        assert_eq!(asker.ask("Which day?".into(), Vec::new()).await, None);
        assert_eq_not_put(&asker).await;
        assert_eq!(svc.phone_questions.len(), 0);
    }

    async fn assert_eq_not_put(asker: &PhoneAsker) {
        assert_eq!(asker.put_confirm("x", "Delete it", true, None).await, None);
        assert_eq!(asker.put_ask("Which day?".into(), Vec::new()).await, None);
    }

    /// The question's notice, once it is raised.
    async fn the_question(svc: &Arc<Service>) -> Notice {
        for _ in 0..50 {
            if let Some(notice) = svc.notices_now().into_iter().find(|n| n.source == "questions") {
                return notice;
            }
            tokio::task::yield_now().await;
        }
        panic!("no question was raised");
    }

    #[tokio::test]
    async fn an_answer_on_the_notice_reaches_the_run_that_waits() {
        let (svc, asker) = asker();
        let waiting =
            tokio::spawn(asker.confirm("destructive", "Delete Book the dentist", true, None));
        let notice = the_question(&svc).await;
        assert!(matches!(notice.reply, Reply::Ask { words: false, .. }));
        assert_eq!(notice.title, "Delete this?");
        assert_eq!(notice.about, "Tidy up");
        assert_eq!(notice.text, "Delete Book the dentist");
        assert_eq!(notice.detail, "", "the line is all of it");
        let said = svc.answer_notice(notice.id, "Yes", Channel::Push).await;
        assert!(said.is_ok(), "{said:?}");
        assert_eq!(waiting.await.unwrap(), ConfirmAnswer::Confirm);
        let notice = svc.notice_by_id(notice.id).unwrap();
        assert_eq!(notice.state, NoticeState::Answered);
        assert_eq!(notice.answer.unwrap().by, Channel::Push);
        assert_eq!(svc.phone_questions.len(), 0);
    }

    /// An address says neither that it opens signed in nor that the site is
    /// not asked about again.
    #[tokio::test]
    async fn a_page_for_their_own_browser_says_what_a_yes_is_to() {
        let (svc, asker) = asker();
        let address = "https://shop.example/orders";
        let waiting = tokio::spawn(asker.confirm("own_browser", address, false, None));
        let notice = the_question(&svc).await;
        assert_eq!(notice.title, "Read this in your browser?");
        assert!(notice.text.starts_with(crate::asking::OWN_BROWSER_TERMS), "{}", notice.text);
        assert!(notice.text.ends_with(address), "{}", notice.text);
        svc.answer_notice(notice.id, "No", Channel::Push).await.unwrap();
        assert_eq!(waiting.await.unwrap(), ConfirmAnswer::Decline);
    }

    #[tokio::test]
    async fn a_long_subject_reads_as_one_line_and_is_kept_whole() {
        let (svc, asker) = asker();
        let subject = "A memory, read at the start of every chat\n\nI like window seats\nAlways";
        let waiting = tokio::spawn(asker.confirm("keep", subject, false, None));
        let notice = the_question(&svc).await;
        assert_eq!(notice.title, "Save this?");
        assert_eq!(notice.text, "A memory, read at the start of every chat: I like window seats");
        assert_eq!(notice.detail, subject);
        waiting.abort();
    }

    #[tokio::test]
    async fn a_card_too_long_for_the_notice_takes_no_yes() {
        let (svc, asker) = asker();
        let subject = format!("A memory\n{}", "x".repeat(MAX_DETAIL_CHARS));
        let waiting = tokio::spawn(asker.confirm("keep", &subject, true, Some("shop.example")));
        let notice = the_question(&svc).await;
        let labels: Vec<&str> = notice.answers.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["No", "Later"]);
        assert!(
            notice.detail.ends_with("characters are not shown here. Open Jatayu to read it all."),
            "{}",
            notice.detail
        );
        assert!(notice.detail.chars().count() <= MAX_DETAIL_CHARS);
        assert!(svc.answer_notice(notice.id, "Yes", Channel::Push).await.is_err());
        svc.answer_notice(notice.id, "No", Channel::Push).await.unwrap();
        assert_eq!(waiting.await.unwrap(), ConfirmAnswer::Decline);
    }

    #[tokio::test]
    async fn a_question_in_words_is_headed_by_who_asks_and_shown_without_markdown() {
        let (svc, asker) = asker();
        let waiting = tokio::spawn(asker.ask("**Which** day?".into(), Vec::new()));
        let notice = the_question(&svc).await;
        assert_eq!(notice.title, "Tidy up has a question");
        assert_eq!(notice.text, "Which day?");
        assert_eq!(notice.detail, "**Which** day?");
        waiting.abort();
    }

    #[tokio::test]
    async fn words_answer_a_question_in_words() {
        let (svc, asker) = asker();
        let waiting =
            tokio::spawn(asker.ask("Which one?".into(), vec!["Red".into(), "Blue".into()]));
        let notice = the_question(&svc).await;
        assert!(matches!(notice.reply, Reply::Ask { words: true, .. }));
        svc.answer_notice(notice.id, "Green, please", Channel::Push).await.unwrap();
        assert_eq!(waiting.await.unwrap().as_deref(), Some("Green, please"));
    }

    #[tokio::test]
    async fn an_answer_nobody_waits_for_says_so_and_withdraws_the_notice() {
        let (svc, asker) = asker();
        let waiting = tokio::spawn(asker.confirm("x", "Delete it", false, None));
        let notice = the_question(&svc).await;
        let Reply::Ask { id, .. } = &notice.reply else { panic!("not a question") };
        svc.phone_questions.take(id);
        let said = svc.answer_notice(notice.id, "Yes", Channel::Push).await;
        assert_eq!(said.unwrap_err(), NOT_WAITING);
        assert_eq!(svc.notice_by_id(notice.id).unwrap().state, NoticeState::Withdrawn);
        waiting.abort();
    }

    #[tokio::test]
    async fn a_run_that_goes_away_takes_its_question_down() {
        let (svc, asker) = asker();
        let waiting = tokio::spawn(asker.confirm("x", "Delete it", false, None));
        let notice = the_question(&svc).await;
        waiting.abort();
        let _ = waiting.await;
        assert_eq!(svc.notice_by_id(notice.id).unwrap().state, NoticeState::Withdrawn);
        assert_eq!(svc.phone_questions.len(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn silence_is_later_where_that_is_offered_and_no_otherwise() {
        let (svc, asker) = asker();
        let later = tokio::spawn(asker.confirm("x", "Delete it", true, None));
        the_question(&svc).await;
        tokio::time::advance(DESK_WAIT + std::time::Duration::from_secs(1)).await;
        assert_eq!(later.await.unwrap(), ConfirmAnswer::Later);

        let no = tokio::spawn(asker.confirm("x", "Delete it too", false, None));
        tokio::task::yield_now().await;
        tokio::time::advance(DESK_WAIT + std::time::Duration::from_secs(1)).await;
        assert_eq!(no.await.unwrap(), ConfirmAnswer::Decline);

        let words = tokio::spawn(asker.ask("Which?".into(), Vec::new()));
        tokio::task::yield_now().await;
        tokio::time::advance(DESK_WAIT + std::time::Duration::from_secs(1)).await;
        assert_eq!(words.await.unwrap(), None);
        assert!(svc.notices_now().iter().all(|n| n.state == NoticeState::Withdrawn));
    }

    #[tokio::test]
    async fn an_answer_at_the_desk_settles_the_notice_as_answered_there() {
        let (svc, asker) = asker();
        let beside = asker.beside_desk("desk-1").unwrap();
        let waiting = tokio::spawn(beside.confirm("x", "Delete it", false, None));
        let notice = the_question(&svc).await;
        beside.desk_answered("yes");
        let notice = svc.notice_by_id(notice.id).unwrap();
        assert_eq!(notice.state, NoticeState::Answered);
        assert_eq!(notice.answer.unwrap().by, Channel::Panel);
        waiting.abort();
    }

    #[tokio::test]
    async fn the_assistant_may_not_answer_for_the_person() {
        let (svc, asker) = asker();
        let waiting = tokio::spawn(asker.confirm("x", "Delete it", false, None));
        let notice = the_question(&svc).await;
        assert!(crate::notices::tools::answered_elsewhere(&notice.reply).is_some());
        waiting.abort();
        drop(svc);
    }
}
