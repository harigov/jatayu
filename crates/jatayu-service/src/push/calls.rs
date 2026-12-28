//! A call that rings the person's phone through its notifications, and is
//! answered by opening voice mode.
//!
//! A web app cannot ring the way a phone call does -- no ringing lock
//! screen, and on an iPhone no call screen at all -- so a call to a phone
//! with the web app's notifications is:
//!
//! 1. **The ring**: an urgent push, "Jatayu is calling", with what it is
//!    about ([`Payload`] of kind `call`), and a [`Ring`] event to every app
//!    open now, which shows a full-screen Answer / Decline card. An iPhone
//!    with a VoIP token rings with CallKit (through a VoIP pass at the relay,
//!    or directly through Apple with its owner's key); an Android phone
//!    rings with a full-screen call notification. A browser with the web app
//!    shows the card.
//! 2. **The answer**: tapping the notification opens the app; Answer on the
//!    card asks `answer_call`, which hands back the conversation; the app
//!    opens voice mode there. The call is picked up only once that voice
//!    session has opened in that conversation and been told what the call is
//!    about ([`Service::take_answer_words`]), which the assistant then says
//!    -- a voice mode that never opens (the microphone refused, the app gone)
//!    leaves the call unanswered, and what it was about goes the other way,
//!    rather than being counted as heard. A voice session already open in
//!    that conversation is told at once.
//! 3. **No answer** in [`RING_FOR`]: the ringing notification becomes a
//!    missed call on the phone. The phone app rang and nobody answered, so it
//!    ends there ([`CallDelivered::LeftOnPhone`]); nothing more is sent. A
//!    decline ends there too ([`CallDelivered::Declined`]). When no phone
//!    could ring, or only a browser rang and nobody answered, the caller
//!    sends the result its usual way ([`CallDelivered::NotRung`]).
//!
//! The page on a phone tapped open from the notification may first have to
//! sign in, which takes longer than a ring. It says it is opening with the
//! call's token ([`Service::ring_from_notification`]), which holds the call
//! [`OPENING_GRACE`] more, once. The token is a secret only the sealed push
//! carries; it does nothing else -- answering still needs the signed-in
//! page.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jatayu_core::ConversationId;
use ring::rand::{SecureRandom, SystemRandom};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::{Payload, PayloadKind, Urgency, clip, crypto};
use crate::error::{CommandError, CommandResult, codes};
use crate::events::Ring;
use crate::reach::FromRun;
use crate::service::Service;
use crate::voice::VoiceInput;

/// What a call's notification says under who is calling: what it is about,
/// else a phrase of ours, never nothing.
fn call_words(title: &str, kind: PayloadKind) -> String {
    let words = if title.is_empty() { super::hidden_words(kind) } else { title };
    words.to_string()
}

/// How a call to the owner ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallDelivered {
    /// They answered; the assistant said it on the call.
    PickedUp,
    /// They declined on a phone. Nothing more is sent.
    Declined,
    /// The phone app rang and nobody answered: the missed call on the phone
    /// opens the conversation. Nothing more is sent.
    LeftOnPhone { why: String },
    /// No phone could ring, or only a browser rang and nobody answered: the
    /// caller sends the result its usual way instead (a notification, an
    /// email).
    NotRung { why: String },
}

/// How long a phone rings before the call goes the other way.
pub(crate) const RING_FOR: Duration = Duration::from_secs(45);

/// How much longer a call is held for a page that opened on it and is
/// signing in.
pub(crate) const OPENING_GRACE: Duration = Duration::from_secs(90);

/// How soon after Answer the voice session has to open to pick the call up.
pub(crate) const ANSWER_OPENS_WITHIN: Duration = Duration::from_secs(30);

/// The push topic every call's pushes share: a ring the phone has not
/// fetched yet is replaced by the missed call, not shown after it.
const CALL_TOPIC: &str = "call";

/// How a ring ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RingOutcome {
    Answered,
    Declined,
    Unanswered,
    /// No phone has notifications: nothing rang.
    NoPhone,
}

/// A ring that is over: how it ended, and whether the phone app took it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rang {
    pub outcome: RingOutcome,
    /// The ring reached the phone app, where a missed call waits.
    pub app: bool,
}

/// What answered or declined a ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pickup {
    Answered,
    Declined,
}

/// What a notification's action asks of a ringing call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingAction {
    /// The page is opening on it, and may be signing in first.
    Opening,
    Decline,
}

struct Waiting {
    token: String,
    conversation: Option<ConversationId>,
    spoken: String,
    title: String,
    deadline: Instant,
    held: bool,
    pickup: Option<oneshot::Sender<Pickup>>,
}

impl Waiting {
    /// Hold the call [`OPENING_GRACE`] more, once.
    fn hold_opening(&mut self) {
        if !self.held {
            self.held = true;
            self.hold_until(Instant::now() + OPENING_GRACE);
        }
    }

    /// Ring until at least `until`: a deadline is only ever pushed out.
    fn hold_until(&mut self, until: Instant) {
        if until > self.deadline {
            self.deadline = until;
        }
    }
}

/// Answer was pressed for a call, and its voice session has yet to open.
struct Answered {
    call: String,
    conversation: Option<ConversationId>,
    at: Instant,
}

/// The calls ringing now, and what the next voice session is to say.
#[derive(Default)]
pub(crate) struct Calls {
    ringing: Mutex<HashMap<String, Waiting>>,
    answered: Mutex<Option<Answered>>,
}

impl Calls {
    fn ringing(&self) -> std::sync::MutexGuard<'_, HashMap<String, Waiting>> {
        self.ringing.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn deadline(&self, id: &str) -> Option<Instant> {
        self.ringing().get(id).map(|w| w.deadline)
    }

    /// The call Answer was pressed for, if its voice session has yet to open.
    fn answered_call(&self) -> Option<String> {
        self.answered.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|a| a.call.clone())
    }

    /// Answer or decline call `id`, if it is still ringing. The ring's
    /// words and conversation.
    fn pick_up(&self, id: &str, how: Pickup) -> Option<(Option<ConversationId>, String)> {
        let mut ringing = self.ringing();
        let waiting = ringing.get_mut(id)?;
        let sender = waiting.pickup.take()?;
        let _ = sender.send(how);
        Some((waiting.conversation, waiting.spoken.clone()))
    }
}

/// Two strings equal in time that does not depend on where they differ.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn new_token() -> String {
    let mut bytes = [0u8; 24];
    if SystemRandom::new().fill(&mut bytes).is_err() {
        // Without randomness there is no secret worth having; a token
        // nobody can guess is still better than none, but refuse to pretend.
        return String::new();
    }
    crypto::encode_b64(&bytes)
}

impl Service {
    /// Ring the person's phones about `from` and wait for an answer, a
    /// decline, or [`RING_FOR`] -- plus [`OPENING_GRACE`] once when the app
    /// is opening on it. `spoken` is what the assistant says once they pick
    /// up. The open apps are told the ring and its end ([`Ring`]).
    pub(crate) async fn ring_phones(self: &Arc<Self>, from: &FromRun, spoken: &str) -> Rang {
        let no_phone = Rang { outcome: RingOutcome::NoPhone, app: false };
        if !self.has_phone().await {
            return no_phone;
        }
        let token = new_token();
        if token.is_empty() {
            return no_phone;
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let title = clip(&from.routine, 120);
        let (tx, mut rx) = oneshot::channel();
        self.phones.calls.ringing().insert(
            id.clone(),
            Waiting {
                token: token.clone(),
                conversation: from.conversation,
                spoken: spoken.to_string(),
                title: title.clone(),
                deadline: Instant::now() + RING_FOR,
                held: false,
                pickup: Some(tx),
            },
        );
        self.events().ring(Ring {
            id: id.clone(),
            title: title.clone(),
            conversation: from.conversation,
            ringing: true,
        });
        let ring = Payload {
            kind: PayloadKind::Call,
            title: format!("{} is calling", jatayu_core::agent::ASSISTANT_NAME),
            body: Some(call_words(&title, PayloadKind::Call)),
            tag: format!("call-{id}"),
            url: format!("/?call={id}&token={token}"),
            call: Some(id.clone()),
            token: Some(token.clone()),
            conversation: from.conversation,
            notice: None,
            full: None,
            stands_for: Vec::new(),
        };
        let pushed = self
            .push(&ring, RING_FOR.as_secs() as u32, Urgency::High, Some(CALL_TOPIC), None)
            .await;
        let (rang, app) = match pushed {
            Ok(pushed) => (pushed.took > 0, pushed.app_took),
            Err(why) => {
                tracing::info!(%why, "no phone took the call's ring");
                (false, false)
            }
        };
        // An app that was open showed the card meanwhile, and may have been
        // answered on: that call goes on as answered calls do, rung or not.
        let answering = self.phones.calls.answered_call().as_deref() == Some(id.as_str());
        let outcome = if rang || answering {
            self.wait_for_pickup(&id, &mut rx).await
        } else {
            match rx.try_recv() {
                Ok(Pickup::Declined) => RingOutcome::Declined,
                _ => RingOutcome::NoPhone,
            }
        };
        self.phones.calls.ringing().remove(&id);
        self.events().ring(Ring {
            id: id.clone(),
            title: title.clone(),
            conversation: from.conversation,
            ringing: false,
        });
        if outcome == RingOutcome::Unanswered {
            // The ringing notification is replaced by a missed call, so a
            // phone looked at later does not seem to be ringing still.
            let missed = Payload {
                kind: PayloadKind::MissedCall,
                title: format!("Missed call from {}", jatayu_core::agent::ASSISTANT_NAME),
                body: Some(call_words(&title, PayloadKind::MissedCall)),
                tag: format!("call-{id}"),
                url: from.conversation.map_or_else(
                    || jatayu_core::notice::RECENT.to_string(),
                    jatayu_core::notice::chat_address,
                ),
                call: Some(id.clone()),
                token: None,
                conversation: from.conversation,
                notice: None,
                full: None,
                stands_for: Vec::new(),
            };
            if let Err(why) = self
                .push_to_phones(&missed, 24 * 60 * 60, Urgency::Normal, Some(CALL_TOPIC), None)
                .await
            {
                tracing::debug!(%why, "the missed call could not be pushed");
            }
        }
        Rang { outcome, app }
    }

    async fn wait_for_pickup(&self, id: &str, rx: &mut oneshot::Receiver<Pickup>) -> RingOutcome {
        let outcome = |picked: Result<Pickup, _>| match picked {
            Ok(Pickup::Answered) => RingOutcome::Answered,
            Ok(Pickup::Declined) => RingOutcome::Declined,
            Err(_) => RingOutcome::Unanswered,
        };
        loop {
            let Some(deadline) = self.phones.calls.deadline(id) else {
                return RingOutcome::Unanswered;
            };
            tokio::select! {
                // An answer that came in the same moment as the deadline wins.
                biased;
                picked = &mut *rx => return outcome(picked),
                () = tokio::time::sleep_until(deadline) => {
                    // Held longer since this sleep began: wait again.
                    if self.phones.calls.deadline(id).is_some_and(|d| d > deadline) {
                        continue;
                    }
                    // Picked up under the wire, between the wake and the look.
                    return match rx.try_recv() {
                        Ok(picked) => outcome(Ok(picked)),
                        Err(_) => RingOutcome::Unanswered,
                    };
                }
            }
        }
    }

    /// Call the person about `from` by ringing their phones. `spoken` is what
    /// the assistant says when they pick up.
    ///
    /// Bounded by the ring: [`RING_FOR`], and once [`OPENING_GRACE`] more for
    /// a page opening on it. Declined ends there; an app phone that rang and
    /// nobody answered leaves the missed call on the phone; when no phone
    /// could ring, or only a browser rang and nobody answered, the caller
    /// sends the result its usual way.
    pub(crate) async fn call_owner(
        self: &Arc<Self>,
        from: FromRun,
        spoken: String,
    ) -> CallDelivered {
        let rang = self.ring_phones(&from, &spoken).await;
        match rang.outcome {
            RingOutcome::Answered => CallDelivered::PickedUp,
            RingOutcome::Declined => CallDelivered::Declined,
            RingOutcome::Unanswered if rang.app => {
                CallDelivered::LeftOnPhone { why: "they did not answer on their phone".into() }
            }
            RingOutcome::Unanswered => {
                CallDelivered::NotRung { why: "they did not answer on their phone".into() }
            }
            RingOutcome::NoPhone => {
                CallDelivered::NotRung { why: "there is no phone to call".into() }
            }
        }
    }

    /// Answer ringing call `id`, from an app the person is signed in to: the
    /// conversation the call carries on in, if it has one, for the app to
    /// open voice mode in. The call is picked up when that voice session
    /// opens ([`Service::take_answer_words`]) -- at once when one is open in
    /// that conversation already -- and given [`ANSWER_OPENS_WITHIN`] to.
    pub fn answer_call(&self, id: &str) -> CommandResult<Option<ConversationId>> {
        let ended = || CommandError::new(codes::NOT_FOUND, "That call has ended.");
        let (conversation, spoken) = {
            let mut ringing = self.phones.calls.ringing();
            let waiting = ringing.get_mut(id).filter(|w| w.pickup.is_some()).ok_or_else(ended)?;
            waiting.hold_until(Instant::now() + ANSWER_OPENS_WITHIN);
            (waiting.conversation, waiting.spoken.clone())
        };
        let open =
            conversation.and_then(|c| self.open_voices().into_iter().find(|v| v.conversation == c));
        if let Some(input) = open.and_then(|v| v.sender()) {
            if !spoken.trim().is_empty() {
                let _ = input.send(VoiceInput::Say(spoken));
            }
            self.phones.calls.pick_up(id, Pickup::Answered).ok_or_else(ended)?;
            return Ok(conversation);
        }
        *self.phones.calls.answered.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Answered { call: id.to_string(), conversation, at: Instant::now() });
        Ok(conversation)
    }

    /// Decline ringing call `id`. A call that has ended already is not an
    /// error: there is nothing left to decline.
    pub fn decline_call(&self, id: &str) {
        let _ = self.phones.calls.pick_up(id, Pickup::Declined);
    }

    /// What a notification asks of call `id`, proved by the token only its
    /// push carried. Whether the call was ringing and the token right.
    pub fn ring_from_notification(&self, id: &str, token: &str, action: RingAction) -> bool {
        {
            let mut ringing = self.phones.calls.ringing();
            let Some(waiting) = ringing.get_mut(id) else { return false };
            if waiting.token.is_empty() || !same_secret(&waiting.token, token) {
                return false;
            }
            if action == RingAction::Opening {
                waiting.hold_opening();
                return true;
            }
        }
        self.phones.calls.pick_up(id, Pickup::Declined).is_some()
    }

    /// A signed-in app is opening on call `id` and may be signing in first:
    /// what [`RingAction::Opening`] does, with no token, for a caller that is
    /// already known. A call that has ended is not an error.
    pub fn hold_call(&self, id: &str) {
        if let Some(waiting) = self.phones.calls.ringing().get_mut(id) {
            waiting.hold_opening();
        }
    }

    /// The calls ringing now, for an app that opens while one rings.
    pub fn ringing_calls(&self) -> Vec<Ring> {
        let answering = self.phones.calls.answered_call();
        self.phones
            .calls
            .ringing()
            .iter()
            .filter(|(id, w)| w.pickup.is_some() && answering.as_deref() != Some(id.as_str()))
            .map(|(id, w)| Ring {
                id: id.clone(),
                title: w.title.clone(),
                conversation: w.conversation,
                ringing: true,
            })
            .collect()
    }

    /// A voice session opening in `conversation`: if Answer was just pressed
    /// for a call that carries on there (or in no conversation in
    /// particular), this session is its answer. The call is picked up now,
    /// and what it is about is handed back for the session to say first.
    /// Taken, so it is said once; a session in another conversation leaves
    /// it for the right one.
    pub(crate) fn take_answer_words(&self, conversation: ConversationId) -> Option<String> {
        let call = {
            let mut answered = self.phones.calls.answered.lock().unwrap_or_else(|e| e.into_inner());
            let pending = answered.as_ref()?;
            if pending.at.elapsed() > ANSWER_OPENS_WITHIN {
                *answered = None;
                return None;
            }
            if pending.conversation.is_some_and(|c| c != conversation) {
                return None;
            }
            answered.take()?.call
        };
        let (_, spoken) = self.phones.calls.pick_up(&call, Pickup::Answered)?;
        (!spoken.trim().is_empty()).then_some(spoken)
    }
}

#[cfg(test)]
impl Service {
    /// A call ringing, as `ring_phones` leaves one while it waits -- without
    /// a phone to push to. What answering or declining it sends.
    fn ring_for_test(
        &self,
        id: &str,
        token: &str,
        conversation: Option<ConversationId>,
        spoken: &str,
    ) -> oneshot::Receiver<Pickup> {
        let (tx, rx) = oneshot::channel();
        self.phones.calls.ringing().insert(
            id.to_string(),
            Waiting {
                token: token.to_string(),
                conversation,
                spoken: spoken.to_string(),
                title: "Evening review".into(),
                deadline: Instant::now() + RING_FOR,
                held: false,
                pickup: Some(tx),
            },
        );
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc::unbounded_channel;

    #[test]
    fn answering_picks_up_only_once_voice_opens_in_the_calls_conversation() {
        let svc = Arc::new(Service::new());
        let here = ConversationId::new();
        let mut rx = svc.ring_for_test("c1", "t", Some(here), "Your review is ready.");
        assert_eq!(svc.answer_call("c1").unwrap(), Some(here));
        assert!(rx.try_recv().is_err(), "not picked up before a voice session opens");
        assert!(svc.ringing_calls().is_empty(), "no longer shown as ringing to another app");
        // A session in another thread is not its answer.
        assert_eq!(svc.take_answer_words(ConversationId::new()), None);
        assert!(rx.try_recv().is_err());
        assert_eq!(svc.take_answer_words(here).as_deref(), Some("Your review is ready."));
        assert_eq!(rx.try_recv().unwrap(), Pickup::Answered);
        // Said once.
        assert_eq!(svc.take_answer_words(here), None);
    }

    #[test]
    fn a_voice_session_already_open_in_the_thread_is_told_at_once() {
        let svc = Arc::new(Service::new());
        let here = ConversationId::new();
        let (input, mut heard) = unbounded_channel();
        svc.register_voice(here, input.clone());
        let mut rx = svc.ring_for_test("c2", "t", Some(here), "Your dose is due.");
        svc.answer_call("c2").unwrap();
        assert_eq!(rx.try_recv().unwrap(), Pickup::Answered);
        assert!(matches!(heard.try_recv(), Ok(VoiceInput::Say(w)) if w == "Your dose is due."));
        drop(input);
    }

    #[test]
    fn a_declined_call_cannot_then_be_answered() {
        let svc = Arc::new(Service::new());
        let mut rx = svc.ring_for_test("c3", "t", None, "x");
        svc.decline_call("c3");
        assert_eq!(rx.try_recv().unwrap(), Pickup::Declined);
        assert_eq!(svc.answer_call("c3").unwrap_err().code, codes::NOT_FOUND);
        svc.decline_call("never rang");
    }

    #[test]
    fn a_notification_needs_the_calls_own_token() {
        let svc = Arc::new(Service::new());
        let mut rx = svc.ring_for_test("c4", "secret-token", None, "x");
        let before = svc.phones.calls.deadline("c4").unwrap();
        assert!(!svc.ring_from_notification("c4", "guess", RingAction::Decline));
        assert!(rx.try_recv().is_err());
        assert!(svc.ring_from_notification("c4", "secret-token", RingAction::Opening));
        let held = svc.phones.calls.deadline("c4").unwrap();
        assert!(held > before, "held for the sign-in");
        // Once only.
        assert!(svc.ring_from_notification("c4", "secret-token", RingAction::Opening));
        assert_eq!(svc.phones.calls.deadline("c4").unwrap(), held);
        assert!(svc.ring_from_notification("c4", "secret-token", RingAction::Decline));
        assert_eq!(rx.try_recv().unwrap(), Pickup::Declined);
        assert!(!svc.ring_from_notification("gone", "secret-token", RingAction::Opening));
    }

    #[test]
    fn a_secret_is_compared_whole() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "ab"));
        assert!(!same_secret("", "a"));
    }

    #[test]
    fn a_token_is_long_and_different_each_time() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    // ---- through the phone app, with a fake Apple ---------------------------

    use super::super::tests::{
        Seen, TOKEN_A, TOPIC, add_app, app, fake_apple, save_key, test_service,
    };

    fn owner(conversation: Option<ConversationId>) -> FromRun {
        FromRun { routine: "Evening review".into(), conversation, job: None }
    }

    /// Wait until Apple's stand-in has been asked `n` times.
    async fn asked(log: &Arc<std::sync::Mutex<Vec<Seen>>>, n: usize) -> Vec<Seen> {
        for _ in 0..500 {
            if log.lock().unwrap().len() >= n {
                return log.lock().unwrap().clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("Apple was not asked {n} times");
    }

    /// The only call ringing, and its token.
    fn ringing_token(svc: &Service) -> (String, String) {
        let ringing = svc.phones.calls.ringing();
        let (id, waiting) = ringing.iter().next().expect("a call is ringing");
        (id.clone(), waiting.token.clone())
    }

    async fn ringing_app() -> (tempfile::TempDir, Arc<Service>, Arc<std::sync::Mutex<Vec<Seen>>>) {
        let (dir, svc) = test_service();
        let (host, log) = fake_apple(vec![(200, "")]).await;
        svc.set_apple_hosts(host.clone(), host);
        save_key(&svc).await;
        add_app(&svc, Some("dev-1"), TOKEN_A).await;
        (dir, svc, log)
    }

    #[tokio::test]
    async fn the_rings_secret_is_nowhere_in_what_apple_is_sent() {
        let (_dir, svc, log) = ringing_app().await;
        let conversation = ConversationId::new();
        let calling = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.ring_phones(&owner(Some(conversation)), "Hello").await })
        };
        let seen = asked(&log, 1).await;
        let (id, token) = ringing_token(&svc);
        assert!(token.len() >= 16);
        for req in &seen {
            let all = format!("{}\n{}\n{}", req.path, req.head, req.body);
            assert!(!all.contains(&token), "the ring's token reached Apple: {all}");
        }
        let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
        assert_eq!(body["jatayu"]["call"], id);
        assert_eq!(body["jatayu"]["url"], format!("/?call={id}"));
        assert_eq!(body["aps"]["alert"]["title"], "Jatayu is calling");
        assert_eq!(seen[0].header("apns-priority").as_deref(), Some("10"));
        assert_eq!(
            seen[0].header("apns-collapse-id").unwrap(),
            crate::push::collapse_id(&format!("call-{id}"))
        );

        svc.decline_call(&id);
        let rang = calling.await.unwrap();
        assert_eq!(rang, Rang { outcome: RingOutcome::Declined, app: true });
    }

    #[tokio::test]
    async fn a_call_declined_on_the_app_is_left_there() {
        let (_dir, svc, log) = ringing_app().await;
        let calling = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.call_owner(owner(None), "Hello".into()).await })
        };
        asked(&log, 1).await;
        svc.decline_call(&ringing_token(&svc).0);
        assert_eq!(calling.await.unwrap(), CallDelivered::Declined);
    }

    #[tokio::test]
    async fn an_unanswered_call_leaves_a_missed_call_that_opens_its_conversation() {
        let (_dir, svc, log) = ringing_app().await;
        let conversation = ConversationId::new();
        let calling = {
            let svc = svc.clone();
            tokio::spawn(
                async move { svc.call_owner(owner(Some(conversation)), "Hello".into()).await },
            )
        };
        asked(&log, 1).await;
        // The ring's end, as the clock would bring it: nobody answered.
        let id = ringing_token(&svc).0;
        drop(svc.phones.calls.ringing().get_mut(&id).unwrap().pickup.take());
        assert_eq!(
            calling.await.unwrap(),
            CallDelivered::LeftOnPhone { why: "they did not answer on their phone".into() }
        );
        let seen = asked(&log, 2).await;
        let missed: serde_json::Value = serde_json::from_str(&seen[1].body).unwrap();
        assert_eq!(missed["jatayu"]["kind"], "missedCall");
        assert_eq!(missed["jatayu"]["url"], format!("/?conversation={conversation}"));
        assert_eq!(
            seen[1].header("apns-collapse-id").unwrap(),
            crate::push::collapse_id(&format!("call-{id}"))
        );
        assert!(!seen[1].body.contains("token"));
    }

    #[tokio::test]
    async fn answering_on_the_app_is_a_pickup_and_holding_needs_no_token() {
        let (_dir, svc, log) = ringing_app().await;
        let calling = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.call_owner(owner(None), "Hello".into()).await })
        };
        asked(&log, 1).await;
        let id = ringing_token(&svc).0;
        let before = svc.phones.calls.deadline(&id).unwrap();
        svc.hold_call(&id);
        let held = svc.phones.calls.deadline(&id).unwrap();
        assert!(held > before, "held for the sign-in");
        svc.hold_call(&id);
        assert_eq!(svc.phones.calls.deadline(&id).unwrap(), held, "once only");
        svc.hold_call("gone");
        svc.answer_call(&id).unwrap();
        assert_eq!(svc.take_answer_words(ConversationId::new()).as_deref(), Some("Hello"));
        assert_eq!(calling.await.unwrap(), CallDelivered::PickedUp);
    }

    #[tokio::test]
    async fn a_call_with_no_phones_is_not_rung() {
        let (_dir, svc) = test_service();
        let delivered = svc.call_owner(owner(None), "Hello".into()).await;
        assert!(matches!(delivered, CallDelivered::NotRung { .. }), "{delivered:?}");
    }

    const VOIP_A: &str = "b1b2c3d4e5f60718293a4b5c6d7e8f90b1b2c3d4e5f60718293a4b5c6d7e8f90";

    #[tokio::test]
    async fn ringing_uses_voip_when_the_phone_has_it() {
        let (_dir, svc) = test_service();
        let (host, log) = fake_apple(vec![(200, "")]).await;
        svc.set_apple_hosts(host.clone(), host);
        save_key(&svc).await;
        let mut phone = app(TOKEN_A);
        phone.voip = Some(VOIP_A.into());
        svc.add_app_phone(Some("dev-1".into()), phone).await.unwrap();
        let conversation = ConversationId::new();
        let before = jiff::Timestamp::now().as_second();
        let calling = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.ring_phones(&owner(Some(conversation)), "Hello").await })
        };
        let seen = asked(&log, 1).await;
        let (id, token) = ringing_token(&svc);
        let req = &seen[0];
        assert_eq!(req.path, format!("/3/device/{VOIP_A}"));
        let topic = format!("{TOPIC}.voip");
        assert_eq!(req.header("apns-topic").as_deref(), Some(topic.as_str()));
        assert_eq!(req.header("apns-push-type").as_deref(), Some("voip"));
        assert_eq!(req.header("apns-priority").as_deref(), Some("10"));
        let expires: i64 = req.header("apns-expiration").unwrap().parse().unwrap();
        assert!((before + 40..=before + 50).contains(&expires), "{expires}");
        let body: serde_json::Value = serde_json::from_str(&req.body).unwrap();
        assert!(body.get("aps").is_none(), "a VoIP push has no aps: {}", req.body);
        assert_eq!(body["jatayu"]["kind"], "call");
        assert_eq!(body["jatayu"]["title"], "Jatayu is calling");
        assert_eq!(body["jatayu"]["call"], id);
        assert_eq!(body["jatayu"]["url"], format!("/?call={id}"));
        assert_eq!(body["jatayu"]["tag"], format!("call-{id}"));
        assert_eq!(body["jatayu"]["conversation"], conversation.to_string());
        assert!(!req.body.contains(&token));
        svc.decline_call(&id);
        let rang = calling.await.unwrap();
        assert_eq!(rang, Rang { outcome: RingOutcome::Declined, app: true });
    }

    #[tokio::test]
    async fn a_relayed_iphone_with_a_voip_pass_rings_through_the_relay() {
        use crate::push::{AppPhone, RelayKeys};
        let (_dir, svc) = test_service();
        let (url, log) = fake_apple(vec![(200, "{}")]).await;
        svc.set_relay(url);
        let receiver = crypto::tests::Receiver::new();
        let keys = RelayKeys {
            pass: "alert-pass".into(),
            voip_pass: Some("voip-pass".into()),
            p256dh: receiver.p256dh(),
            auth: receiver.auth(),
        };
        let phone =
            AppPhone { topic: crate::push::relay::APP.into(), relay: Some(keys), ..app(TOKEN_A) };
        svc.add_app_phone(Some("dev-1".into()), phone).await.unwrap();
        let conversation = ConversationId::new();
        let calling = {
            let svc = svc.clone();
            tokio::spawn(async move { svc.ring_phones(&owner(Some(conversation)), "Hello").await })
        };
        let seen = asked(&log, 1).await;
        let (id, _) = ringing_token(&svc);
        assert_eq!(seen[0].header("authorization").as_deref(), Some("Bearer voip-pass"));
        let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
        assert_eq!(body["urgency"], "urgent");
        assert_eq!(body["ttl"], 45);
        assert_eq!(body["collapse"], crate::push::collapse_id(&format!("call-{id}")));
        let opened: serde_json::Value =
            serde_json::from_slice(&receiver.open(body["sealed"].as_str().unwrap())).unwrap();
        assert_eq!(opened["kind"], "call");
        assert_eq!(opened["call"], id);
        svc.decline_call(&id);
        let rang = calling.await.unwrap();
        assert_eq!(rang, Rang { outcome: RingOutcome::Declined, app: true });
    }
}
