//! Asking the person on their phone.
//!
//! A run, a project or a job that needs a yes or an answer while the person
//! is away asks in the app on their phone when it can be reached
//! ([`Service::has_phone_app`]), where it used to ask in their chat
//! ([`crate::chat::ChatOutlet`]). The question is a notice from the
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
//!   ([`crate::asking::DeskOrChat`]) the same question is not shown twice on
//!   this computer. The router's own choice would put it on the panel, or say
//!   it aloud in a voice session, where nothing could take the answer.
//! - **Silence means what it means in the chat**: after [`DESK_WAIT`], later
//!   where that is offered, no otherwise, and nothing for a question in
//!   words. The notice is then withdrawn.
//! - **A phone that did not take it is asked in the chat.** With a chat
//!   running, the same question is put there too, and whichever is answered
//!   first is the answer; the notice stays open meanwhile, to be answered in
//!   the app. With no chat it is shown on this computer.
//! - **A question nobody waits for is withdrawn**: its run was stopped, it
//!   went unanswered, or it was answered at the desk beside it (then it is
//!   settled as answered there, not withdrawn). A push already on the phone
//!   is left; opening it finds the notice settled.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use jatayu_core::notice::{Channel, Notice, NoticeAnswer, NoticeState, Reply, Urgency, clip};
use tokio::sync::{oneshot, watch};

use crate::agent::{Asker, ConfirmAnswer};
use crate::asking::DESK_WAIT;
use crate::chat::FromRun;
use crate::service::Service;

/// What an answer to a question nobody waits for says.
pub(crate) const NOT_WAITING: &str = "That question is no longer waiting.";

/// Why a question nobody answered was withdrawn.
const NOBODY_ANSWERED: &str = "no answer came";

/// Why a question whose run stopped waiting was withdrawn.
const STOPPED_WAITING: &str = "the run that asked stopped waiting";

/// Why a question whose run went away was withdrawn.
const DROPPED: &str = "the run that asked went away before an answer came";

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
    /// Their chat, asked when no phone took the question.
    chat: Option<Arc<dyn Asker>>,
    /// The id of the desk's card for the question, when it is put there too:
    /// the notice is filed under it so an answer at the desk can settle it.
    id: Option<String>,
}

impl PhoneAsker {
    pub(crate) fn new(service: Arc<Service>, from: FromRun, chat: Option<Arc<dyn Asker>>) -> Self {
        Self { service, from, chat, id: None }
    }

    /// Raise the question and register its wait: the notice, pushed to the
    /// phone alone. `words`: the person's own words are taken too, not only
    /// the answers on it.
    fn put(&self, text: &str, answers: Vec<NoticeAnswer>, words: bool) -> Put {
        let id = self.id.clone().unwrap_or_else(|| format!("ask-{}", uuid::Uuid::now_v7()));
        let key = format!("question:{id}");
        let waiting = self.service.phone_questions.register(&id);
        let title = if self.from.routine.trim().is_empty() { "Jatayu" } else { &self.from.routine };
        let notice = Notice::new("questions", title, text, Urgency::High, self.service.now())
            .with_answers(answers, None)
            .with_reply(Reply::Ask { id: id.clone(), words })
            .with_key(key.clone())
            .with_conversation(self.from.conversation)
            // Only a reader holding every scope: what is asked about may be
            // a mail's words, a page's address, a file's name.
            .with_domain(Some("all"));
        let taken = self.service.notice_on(notice, Channel::Push);
        Put {
            service: self.service.clone(),
            id,
            key,
            waiting,
            taken: Some(taken),
            stop: self.service.runs_withdrawn(),
            ended: false,
        }
    }
}

/// How a wait ended.
enum Ended<T> {
    /// On the notice.
    Answer(String),
    /// In the chat, which was asked because no phone took it.
    Chat(T),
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
    /// Wait for the answer. `chat` puts the question in their chat, and is
    /// called only when no phone took it.
    async fn wait<T>(
        mut self,
        chat: Option<impl FnOnce() -> BoxFuture<'static, T>>,
        in_words: impl FnOnce(&T) -> Option<String>,
    ) -> Ended<T> {
        let stop = self.stop.clone();
        let in_chat = asked_in_chat(self.taken.take(), chat);
        let ended = tokio::select! {
            answer = tokio::time::timeout(DESK_WAIT, &mut self.waiting) => match answer {
                Ok(Ok(answer)) => Ended::Answer(answer),
                _ => Ended::Silence,
            },
            said = in_chat => Ended::Chat(said),
            () = told_to_stop(stop) => Ended::Stopped,
        };
        self.ended = true;
        match &ended {
            Ended::Answer(_) => {}
            Ended::Chat(said) => match in_words(said) {
                Some(answer) => {
                    self.service.phone_questions.take(&self.id);
                    self.service.settle_answered(&self.key, &answer, Channel::Chat);
                }
                None => self.withdraw(NOBODY_ANSWERED),
            },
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

/// Ask in the chat once `taken` says no phone took the question, and answer
/// what it was told there. Never, when one did, or there is no chat to ask.
async fn asked_in_chat<T>(
    taken: Option<oneshot::Receiver<bool>>,
    chat: Option<impl FnOnce() -> BoxFuture<'static, T>>,
) -> T {
    if let (Some(taken), Some(chat)) = (taken, chat)
        && taken.await == Ok(false)
    {
        return chat().await;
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

impl Asker for PhoneAsker {
    fn confirm(
        &self,
        kind: &str,
        subject: &str,
        can_park: bool,
        site: Option<&str>,
    ) -> BoxFuture<'static, ConfirmAnswer> {
        let mut answers = vec![NoticeAnswer::new("Yes", YES), NoticeAnswer::new("No", NO)];
        if can_park {
            answers.push(NoticeAnswer::new("Later", LATER));
        }
        if let Some(site) = site {
            answers.push(NoticeAnswer::new(format!("Always allow {site}"), ALWAYS));
        }
        let text = match subject.trim() {
            "" => kind.replace('_', " "),
            subject => subject.to_string(),
        };
        let put = self.put(&text, answers, false);
        let chat = self.chat.clone().map(|chat| {
            let (kind, subject, site) =
                (kind.to_string(), subject.to_string(), site.map(str::to_string));
            move || chat.confirm(&kind, &subject, can_park, site.as_deref())
        });
        Box::pin(async move {
            match put.wait(chat, |answer| Some(answer_word(*answer).to_string())).await {
                Ended::Answer(value) => match value.as_str() {
                    YES => ConfirmAnswer::Confirm,
                    ALWAYS => ConfirmAnswer::TrustSite,
                    LATER if can_park => ConfirmAnswer::Later,
                    _ => ConfirmAnswer::Decline,
                },
                Ended::Chat(answer) => answer,
                // The chat's reading of nobody answering: later where that is
                // offered, no otherwise.
                Ended::Silence if can_park => ConfirmAnswer::Later,
                // Not later: parking writes to a vault that may be closing.
                Ended::Silence | Ended::Stopped => ConfirmAnswer::Decline,
            }
        })
    }

    fn ask(&self, question: String, choices: Vec<String>) -> BoxFuture<'static, Option<String>> {
        let answers = choices
            .iter()
            .take(MOST_CHOICES)
            .map(|choice| NoticeAnswer::new(clip(choice, LABEL_CHARS), choice.clone()))
            .collect();
        let put = self.put(&question, answers, true);
        let chat = self.chat.clone().map(|chat| move || chat.ask(question, choices));
        Box::pin(async move {
            match put.wait(chat, Option::clone).await {
                Ended::Answer(answer) => Some(answer),
                Ended::Chat(answer) => answer,
                Ended::Silence | Ended::Stopped => None,
            }
        })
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

    fn asker() -> (Arc<Service>, PhoneAsker) {
        let svc = Arc::new(Service::new());
        let asker = PhoneAsker::new(svc.clone(), from_run(), None);
        (svc, asker)
    }

    /// A chat that answers every question, and keeps what it was asked.
    #[derive(Default)]
    struct Chat(Mutex<Vec<String>>);

    impl Asker for Chat {
        fn confirm(
            &self,
            _kind: &str,
            subject: &str,
            _can_park: bool,
            _site: Option<&str>,
        ) -> BoxFuture<'static, ConfirmAnswer> {
            self.0.lock().unwrap().push(subject.to_string());
            Box::pin(async { ConfirmAnswer::Confirm })
        }

        fn ask(&self, question: String, _: Vec<String>) -> BoxFuture<'static, Option<String>> {
            self.0.lock().unwrap().push(question);
            Box::pin(async { Some("Tuesday".to_string()) })
        }
    }

    #[tokio::test]
    async fn a_question_no_phone_took_is_asked_in_the_chat() {
        // No vault, so no phone takes a push.
        let svc = Arc::new(Service::new());
        let chat = Arc::new(Chat::default());
        let asker = PhoneAsker::new(svc.clone(), from_run(), Some(chat.clone()));
        let answer = asker.confirm("x", "Delete Book the dentist", false, None).await;
        assert_eq!(answer, ConfirmAnswer::Confirm);
        let said = asker.ask("Which day?".into(), Vec::new()).await;
        assert_eq!(said.as_deref(), Some("Tuesday"));
        assert_eq!(*chat.0.lock().unwrap(), ["Delete Book the dentist", "Which day?"]);
        let questions = svc.notices_now();
        assert_eq!(questions.len(), 2);
        for question in questions {
            assert_eq!(question.state, NoticeState::Answered);
            assert_eq!(question.answer.unwrap().by, Channel::Chat);
        }
        assert_eq!(svc.phone_questions.len(), 0);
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
            tokio::spawn(asker.confirm("delete_task", "Delete Book the dentist", true, None));
        let notice = the_question(&svc).await;
        assert!(matches!(notice.reply, Reply::Ask { words: false, .. }));
        assert_eq!(notice.title, "Tidy up");
        let said = svc.answer_notice(notice.id, "Yes", Channel::Push).await;
        assert!(said.is_ok(), "{said:?}");
        assert_eq!(waiting.await.unwrap(), ConfirmAnswer::Confirm);
        let notice = svc.notice_by_id(notice.id).unwrap();
        assert_eq!(notice.state, NoticeState::Answered);
        assert_eq!(notice.answer.unwrap().by, Channel::Push);
        assert_eq!(svc.phone_questions.len(), 0);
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
