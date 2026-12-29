//! The router inside a real service: what the sink records, one notice for
//! one delivery, the router's own desktop notices, standing requests,
//! quiet hours, batches, the log in the vault, and answers.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jatayu_core::activity::{Activity, ActivityKind, ActivityQuery};
use jatayu_core::id::RoutineRunId;
use jatayu_core::notice::{
    Away, Channel, HelperAsk, Notice, NoticeAnswer, NoticeState, Reply, StandingRequest, Until,
    Urgency, chat_address,
};
use jatayu_core::{AccountId, AgentSettings, ConversationId, JobId, QuietHours, Vault};
use jiff::{SignedDuration, Timestamp};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::channels::push_payload;
use super::run::{ENDED_TITLE, WHILE_OUT_TITLE, ended_line, pass};
use super::{QUESTION_ENDED, lock};
use crate::ctx::Scope;
use crate::events::{Change, EventSink, Kind, Level, Notification};
use crate::service::Service;
use crate::voice::VoiceInput;

// ---- the fakes ----------------------------------------------------------

/// What the service said to the outside, behind the router's sink.
#[derive(Clone, Default)]
struct Told {
    notifications: Arc<Mutex<Vec<Notification>>>,
    changes: Arc<Mutex<Vec<Change>>>,
}

impl EventSink for Told {
    fn notify(&self, notification: Notification) {
        self.notifications.lock().unwrap().push(notification);
    }
    fn changed(&self, change: Change) {
        self.changes.lock().unwrap().push(change);
    }
}

impl Told {
    fn keys(&self) -> Vec<String> {
        self.notifications.lock().unwrap().iter().filter_map(|n| n.key.clone()).collect()
    }

    fn notice_changes(&self) -> usize {
        self.changes.lock().unwrap().iter().filter(|c| matches!(c.kind, Kind::Notice)).count()
    }
}

/// A clock a test moves by hand.
struct Hands(Mutex<Timestamp>);

impl Hands {
    fn at(now: Timestamp) -> Arc<Self> {
        Arc::new(Self(Mutex::new(now)))
    }

    fn forward(&self, by: SignedDuration) {
        let mut now = self.0.lock().unwrap();
        *now = now.checked_add(by).unwrap();
    }
}

impl crate::clock::Clock for Hands {
    fn now(&self) -> Timestamp {
        *self.0.lock().unwrap()
    }
    fn instant(&self) -> std::time::Instant {
        std::time::Instant::now()
    }
}

/// The phone app, reachable, with Apple's stand-in answering every push.
async fn phone_app(svc: &Arc<Service>, status: u16) -> crate::push::testing::AtApple {
    crate::push::testing::phone_app(svc, status).await
}

/// A phone app whose pushes hang: Apple's stand-in accepts the connection
/// and never answers.
async fn stuck_phone(svc: &Arc<Service>) {
    let _ = crate::push::testing::phone_app(svc, 200).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    svc.set_apple_hosts(host.clone(), host);
}

/// An account that can send mail, chosen to email notices from.
fn email_from(vault: &Vault) -> AccountId {
    let mut account = jatayu_core::account::Account::new(
        jatayu_core::account::Provider::Custom,
        "me@example.com",
    );
    account.services.mail = true;
    vault.save_account(&account).unwrap();
    vault
        .update_notice_settings(|s| {
            s.email_from = Some(account.id);
            Ok(())
        })
        .unwrap();
    account.id
}

fn service() -> (Arc<Service>, Told) {
    let told = Told::default();
    let svc = Arc::new(Service::new());
    svc.set_events(Arc::new(told.clone()));
    (svc, told)
}

const PASSWORD: &str = "correct horse battery staple";

/// A new vault in `dir`, unlocked.
fn new_vault(dir: &std::path::Path) -> Vault {
    jatayu_vault::create(
        dir,
        jatayu_core::VaultConfig {
            password: Some(PASSWORD.into()),
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            ..Default::default()
        },
    )
    .unwrap()
}

fn with_vault() -> (Arc<Service>, Arc<Vault>, Told, tempfile::TempDir) {
    let (svc, told) = service();
    let dir = tempfile::tempdir().unwrap();
    let vault = svc.set(new_vault(dir.path()));
    (svc, vault, told, dir)
}

/// A voice session as its transport holds it: the registry keeps only a
/// weak sender, so this is what keeps the session open.
struct Session {
    heard: UnboundedReceiver<VoiceInput>,
    _input: UnboundedSender<VoiceInput>,
}

impl Session {
    /// Everything it was handed to say, since the last look.
    fn said(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(input) = self.heard.try_recv() {
            if let VoiceInput::Update(text) = input {
                out.push(text);
            }
        }
        out
    }
}

fn open_voice(svc: &Arc<Service>) -> Session {
    let (input, heard) = unbounded_channel();
    svc.register_voice(ConversationId::new(), input.clone());
    Session { heard, _input: input }
}

fn from_a_helper(svc: &Service, text: &str) -> Notice {
    Notice::new("helpers", "Paseo · brave chipmunk", text, Urgency::Normal, svc.now())
        .with_about("brave chipmunk")
        .with_domain(Some("agent"))
}

/// News from a helper no standing request in these tests names.
fn an_otter(svc: &Service, text: &str) -> Notice {
    Notice::new("helpers", "Paseo · eager otter", text, Urgency::Normal, svc.now())
        .with_about("eager otter")
        .with_domain(Some("agent"))
}

fn a_jobs_update(svc: &Service, job: JobId) -> Notice {
    Notice::new("jobs", "Watch: CI", "It passed.", Urgency::Normal, svc.now())
        .with_key(format!("update:{job}"))
        .with_job(Some(job))
        .with_about("CI")
        .with_domain(Some("agent"))
}

fn a_mail(key: &str) -> Notification {
    Notification::new(Level::Info, "Sam Lee")
        .body("Lunch on Friday?")
        .key(key)
        .domain(Scope::Mail)
        .for_user()
}

fn a_permission_request(svc: &Service) -> Notice {
    Notice::new(
        "helpers",
        "Paseo · brave chipmunk",
        "May it run the migration?",
        Urgency::High,
        svc.now(),
    )
    .with_answers(
        vec![NoticeAnswer::new("Allow", "allow"), NoticeAnswer::new("Deny", "deny")],
        Some(0),
    )
    .with_reply(Reply::Helper {
        connection: "paseo".into(),
        helper: "agent-1".into(),
        ask: HelperAsk::Permission,
        request: Some("request-1".into()),
    })
}

/// A question a turn waits on, as `OpenQuestion::raise` records it.
fn a_question(svc: &Service, call: &str) -> Notice {
    Notice::new("questions", "Assistant", "Send the mail to Sam?", Urgency::High, svc.now())
        .with_key(format!("question:{call}"))
        .with_answers(vec![NoticeAnswer::new("Yes", "yes"), NoticeAnswer::new("No", "no")], None)
        .with_reply(Reply::Question { id: call.into() })
}

fn the_update_banner(job: JobId) -> Notification {
    Notification::new(Level::Info, "Watch: CI")
        .domain(Scope::Agent)
        .for_user()
        .key(format!("update:{job}"))
}

fn ask_for(vault: &Vault, request: StandingRequest) {
    vault
        .update_notice_settings(|s| {
            s.add(request);
            Ok(())
        })
        .unwrap();
}

fn went(notice: &Notice) -> Vec<(Channel, bool)> {
    notice.deliveries.iter().map(|d| (d.channel, d.ok)).collect()
}

/// Quiet hours that began two hours ago and end in two, switched `enabled`.
fn set_quiet_hours(vault: &Vault, enabled: bool) {
    let mut settings = vault.agent_settings().unwrap();
    let now = settings.now();
    let around = |seconds: i64| {
        let at = now.checked_add(SignedDuration::from_secs(seconds)).unwrap();
        at.strftime("%H:%M").to_string()
    };
    settings.quiet_hours = QuietHours { enabled, start: around(-7_200), end: around(7_200) };
    vault.save_agent_settings(&settings).unwrap();
}

// ---- what the sink records -----------------------------------------------

#[tokio::test]
async fn a_notification_passes_through_unchanged_and_is_recorded_with_its_source() {
    let (svc, told) = service();
    svc.events().notify(
        Notification::new(Level::Info, "Sam Lee")
            .body("Lunch on Friday?")
            .key("mail:42")
            .domain(Scope::Mail)
            .for_user(),
    );

    {
        let out = told.notifications.lock().unwrap();
        assert_eq!(out.len(), 1, "handed on at once, inline");
        assert_eq!(out[0].title, "Sam Lee");
        assert_eq!(out[0].body.as_deref(), Some("Lunch on Friday?"));
        assert_eq!(out[0].key.as_deref(), Some("mail:42"));
        assert_eq!(out[0].domain, Some(Scope::Mail));
    }
    let notices = svc.notices_now();
    assert_eq!(notices.len(), 1);
    let notice = &notices[0];
    assert_eq!(notice.source, "mail");
    assert_eq!(notice.title, "Sam Lee");
    assert_eq!(notice.text, "Lunch on Friday?");
    assert_eq!(notice.key.as_deref(), Some("mail:42"));
    assert_eq!(notice.domain.as_deref(), Some("mail"));
    assert!(notice.legacy, "today's path showed it");
    assert_eq!(went(notice), [(Channel::Desktop, true)]);
}

/// A page posts a notification of its own from what it is sent, and is not
/// sent what the notice is about: where a tap goes is said here, or lost.
#[tokio::test]
async fn a_notification_goes_out_saying_where_a_tap_goes() {
    let (svc, _vault, told, _dir) = with_vault();
    let chat = ConversationId::new();
    let new = |title: &str| Notification::new(Level::Info, title).for_user();
    svc.events().notify(new("By its key").key("mail:42"));
    svc.events().notify(new("By its app").domain(Scope::Health));
    svc.events().notify(new("By what it says").key("job:7").opens(chat_address(chat)));
    svc.events().notify(new("By nothing"));
    svc.notice(a_jobs_update(&svc, JobId::new()).with_conversation(Some(chat)));
    pass(&svc).await;

    let out: Vec<_> = told.notifications.lock().unwrap().iter().map(|n| n.opens.clone()).collect();
    // Each says which notice it is, for the page to say why it opened.
    let notices = svc.notices_now();
    let from = |title: &str, address: &str| {
        let id = notices.iter().find(|n| n.title == title).unwrap().id;
        Some(format!("{address}&from={id}"))
    };
    let chat_at = chat_address(chat);
    assert_eq!(
        out,
        [
            from("By its key", "/?app=mail&item=message%3A42"),
            from("By its app", "/?app=health"),
            from("By what it says", &chat_at),
            None,
            from("Watch: CI", &chat_at),
        ]
    );
    // And the log opens the same place.
    let said = svc.notices_now().into_iter().find(|n| n.title == "By what it says").unwrap();
    assert_eq!(said.address(), chat_address(chat));
}

#[tokio::test]
async fn an_update_and_its_banner_are_one_notice_whichever_comes_first() {
    // The banner first, as `deliver_update` raises it before it records.
    let (svc, _told) = service();
    let job = JobId::new();
    svc.events().notify(the_update_banner(job));
    let id = svc.notice_delivered(a_jobs_update(&svc, job), &[Channel::Desktop]);
    let notices = svc.notices_now();
    assert_eq!(notices.len(), 1, "{notices:?}");
    let notice = &notices[0];
    assert_eq!(notice.id, id, "the id handed back is the one kept");
    assert_eq!(notice.text, "It passed.", "the update's own words, not the banner's title");
    assert_eq!(notice.about, "CI");
    assert_eq!(notice.job, Some(job));
    assert_eq!(notice.source, "jobs");
    assert!(notice.is_open());
    assert_eq!(went(notice), [(Channel::Desktop, true)], "one desktop delivery, not two");

    // The record first, then the banner.
    let (svc, _told) = service();
    let job = JobId::new();
    let id = svc.notice_delivered(a_jobs_update(&svc, job), &[Channel::Desktop]);
    svc.events().notify(the_update_banner(job));
    let notices = svc.notices_now();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].id, id);
    assert_eq!(notices[0].text, "It passed.");
    assert_eq!(notices[0].job, Some(job));
    assert_eq!(went(&notices[0]), [(Channel::Desktop, true)]);
}

#[tokio::test]
async fn two_banners_under_one_key_are_two_notices_and_the_newer_replaces_the_older() {
    let (svc, _told) = service();
    for title in ["Mail is not syncing", "Mail is syncing again"] {
        svc.events().notify(
            Notification::new(Level::Info, title)
                .domain(Scope::Accounts)
                .for_user()
                .key("account:a:mail"),
        );
    }
    let notices = svc.notices_now();
    assert_eq!(notices.len(), 2, "the same path twice is two notices: {notices:?}");
    assert_eq!(notices[0].state, NoticeState::Resolved);
    assert!(notices[1].is_open());
    assert_eq!(notices[1].title, "Mail is syncing again");
}

#[tokio::test]
async fn a_sink_handed_back_to_set_events_records_each_notification_once() {
    // `jatayu serve` sets its sink, then hands `events()` back to
    // `set_events` when it brings the service up.
    let (svc, told) = service();
    svc.set_events(svc.events());
    svc.events().notify(a_mail("mail:42"));
    assert_eq!(told.notifications.lock().unwrap().len(), 1, "handed on once");
    let notices = svc.notices_now();
    assert_eq!(notices.len(), 1, "recorded once: {notices:?}");
    assert!(notices[0].is_open());
}

#[tokio::test]
async fn the_routers_own_desktop_notice_is_not_recorded_a_second_time() {
    let (svc, _vault, told, _dir) = with_vault();
    let id = svc.notice(from_a_helper(&svc, "Finished saved filters."));
    pass(&svc).await;

    assert_eq!(told.keys(), [format!("notice:{id}")], "nobody anywhere else: the desktop");
    {
        let out = told.notifications.lock().unwrap();
        assert_eq!(out[0].title, "Paseo · brave chipmunk");
        assert_eq!(
            out[0].body, None,
            "a helper's news keeps its words off a lock screen, as a job's update does"
        );
        assert_eq!(out[0].domain, Some(Scope::Agent));
    }
    let notices = svc.notices_now();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(!notices[0].legacy);
    assert_eq!(went(&notices[0]), [(Channel::Desktop, true)]);
}

#[tokio::test]
async fn a_private_notice_shows_no_words_on_the_desktop() {
    let (svc, _vault, told, _dir) = with_vault();
    let notice = Notice::new("helpers", "Health", "Your dose is due.", Urgency::Normal, svc.now())
        .with_domain(Some("health"));
    svc.notice(notice);
    pass(&svc).await;
    let out = told.notifications.lock().unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].body, None, "it may be drawn over a lock screen");
}

// ---- one question, one notice ----------------------------------------------

#[tokio::test]
async fn the_same_request_raised_again_is_brought_up_to_date_and_told_once() {
    let (svc, _vault, _told, _dir) = with_vault();
    let apple = phone_app(&svc, 200).await;
    let key = "helpers:paseo:agent-1:request-1";
    let first = svc.notice(a_permission_request(&svc).with_key(key));
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 1);

    // A follow job whose last look was not saved sees the request as new,
    // and raises it again under a fresh id.
    let mut again = a_permission_request(&svc).with_key(key);
    again.text = "May it run the migration on staging?".into();
    assert_eq!(svc.notice(again), first, "the same notice");
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 1, "not told again");

    // And once more before the saved log was read, as after a restart.
    svc.events().lock_state(true);
    let mut once_more = a_permission_request(&svc).with_key(key);
    once_more.text = "May it run the migration on production?".into();
    svc.notice(once_more);
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 1, "still not told again");

    let under_key: Vec<Notice> =
        svc.notices_now().into_iter().filter(|n| n.key.as_deref() == Some(key)).collect();
    assert_eq!(under_key.len(), 1, "{under_key:?}");
    let notice = &under_key[0];
    assert_eq!(notice.id, first);
    assert!(notice.is_open());
    assert_eq!(notice.text, "May it run the migration on production?", "its words brought up");
    assert_eq!(went(notice), [(Channel::Push, true)], "told once");
}

#[tokio::test]
async fn a_helpers_news_under_the_same_key_is_newer_news_and_is_told_again() {
    let (svc, _vault, _told, _dir) = with_vault();
    let apple = phone_app(&svc, 200).await;
    let key = "helpers:paseo:agent-1:done";
    let first = svc.notice(from_a_helper(&svc, "Finished saved filters.").with_key(key));
    pass(&svc).await;
    let second = svc.notice(from_a_helper(&svc, "Finished the export.").with_key(key));
    pass(&svc).await;

    assert_ne!(first, second);
    assert_eq!(apple.titles().len(), 2, "it finished again: told again");
    assert_eq!(svc.notice_by_id(first).unwrap().state, NoticeState::Resolved);
    assert!(svc.notice_by_id(second).unwrap().is_open());
}

// ---- routing ---------------------------------------------------------------

#[tokio::test]
async fn a_legacy_notice_with_nothing_asked_for_gets_nothing_more() {
    let (svc, _vault, told, _dir) = with_vault();
    let mut session = open_voice(&svc);
    svc.notice_delivered(a_jobs_update(&svc, JobId::new()), &[Channel::Push]);
    pass(&svc).await;
    assert!(session.said().is_empty(), "the promise: nothing said beyond today's path");
    assert!(told.notifications.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_standing_request_for_voice_says_it_in_the_open_session() {
    let (svc, vault, _told, _dir) = with_vault();
    let mut session = open_voice(&svc);
    let now = svc.now();
    ask_for(
        &vault,
        StandingRequest::new("helpers", "", Some(Channel::Voice), None, Until::Stop, "", now),
    );
    ask_for(
        &vault,
        StandingRequest::new("jobs", "CI", Some(Channel::Voice), None, Until::Stop, "", now),
    );

    let helper = svc.notice(from_a_helper(&svc, "Finished saved filters."));
    // A job's update the phone already took: voice as well, because asked.
    let update = svc.notice_delivered(a_jobs_update(&svc, JobId::new()), &[Channel::Push]);
    pass(&svc).await;

    let said = session.said();
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("Finished saved filters."), "{said:?}");
    assert!(said[1].contains("It passed."), "{said:?}");
    let helper = svc.notice_by_id(helper).unwrap();
    assert_eq!(went(&helper), [(Channel::Voice, true)]);
    let update = svc.notice_by_id(update).unwrap();
    assert_eq!(went(&update), [(Channel::Push, true), (Channel::Voice, true)]);

    // Routed once: another pass says nothing again.
    pass(&svc).await;
    assert!(session.said().is_empty());
}

#[tokio::test]
async fn quiet_hours_keep_a_standing_request_for_voice_from_being_said_aloud() {
    let (svc, vault, _told, _dir) = with_vault();
    set_quiet_hours(&vault, true);
    let mut session = open_voice(&svc);
    ask_for(
        &vault,
        StandingRequest::new("helpers", "", Some(Channel::Voice), None, Until::Stop, "", svc.now()),
    );
    let id = svc.notice(from_a_helper(&svc, "Finished saved filters."));
    pass(&svc).await;
    assert!(session.said().is_empty(), "nothing said in quiet hours");
    let notice = svc.notice_by_id(id).unwrap();
    assert!(!went(&notice).contains(&(Channel::Voice, true)), "{:?}", notice.deliveries);
    assert!(
        notice.reached() || notice.held,
        "reached them quietly, or kept: {:?}",
        notice.deliveries
    );

    set_quiet_hours(&vault, false);
    let later = svc.notice(from_a_helper(&svc, "Tests pass on the branch."));
    pass(&svc).await;
    let said = session.said();
    assert_eq!(
        said.iter().filter(|s| s.contains("Tests pass on the branch.")).count(),
        1,
        "{said:?}"
    );
    assert!(went(&svc.notice_by_id(later).unwrap()).contains(&(Channel::Voice, true)));
}

#[tokio::test]
async fn while_away_normal_news_is_batched_and_sent_as_one() {
    let (svc, vault, told, _dir) = with_vault();
    let hands = Hands::at(Timestamp::now());
    svc.set_clock(hands.clone());
    vault
        .update_notice_settings(|s| {
            s.away = Some(Away { said: "out for a walk".into(), since: svc.now(), until: None });
            Ok(())
        })
        .unwrap();
    let first = svc.notice(from_a_helper(&svc, "Finished saved filters."));
    let second = svc.notice(from_a_helper(&svc, "Tests pass on the branch."));
    pass(&svc).await;
    assert!(told.notifications.lock().unwrap().is_empty(), "batched, not sent");
    assert!(svc.notice_by_id(first).unwrap().held);
    // Everything in memory forgotten, as after a restart: the batch is
    // found again in the saved log.
    svc.events().lock_state(true);

    hands.forward(SignedDuration::from_mins(16));
    pass(&svc).await;
    let notices = svc.notices_now();
    let batch = notices.iter().find(|n| n.title == "2 updates").expect("one notice for the batch");
    assert!(batch.text.contains("Finished saved filters."), "{}", batch.text);
    assert!(batch.text.contains("Tests pass on the branch."), "{}", batch.text);
    assert_eq!(batch.about, "2 from Coding tools and helpers");
    assert_eq!(
        push_payload(batch).body.as_deref(),
        Some("2 from Coding tools and helpers"),
        "where they came from, and none of their words"
    );
    assert_eq!(told.keys(), [format!("notice:{}", batch.id)], "sent once, as one");
    for id in [first, second] {
        let member = svc.notice_by_id(id).unwrap();
        assert!(!member.held);
        assert!(went(&member).contains(&(Channel::Desktop, true)));
    }
}

fn go_away(vault: &Vault, since: Timestamp) {
    vault
        .update_notice_settings(|s| {
            s.away = Some(Away { said: "out for a walk".into(), since, until: None });
            Ok(())
        })
        .unwrap();
}

fn come_back(vault: &Vault) {
    vault
        .update_notice_settings(|s| {
            s.away = None;
            Ok(())
        })
        .unwrap();
}

/// The router's "while you were out", once told.
fn while_you_were_out(svc: &Service) -> Notice {
    let notes: Vec<Notice> =
        svc.notices_now().into_iter().filter(|n| n.title == WHILE_OUT_TITLE).collect();
    assert_eq!(notes.len(), 1, "{notes:?}");
    notes[0].clone()
}

#[tokio::test]
async fn while_you_were_out_counts_each_notice_once_and_not_the_routers_own_notes() {
    let (svc, vault, _told, _dir) = with_vault();
    let hands = Hands::at(Timestamp::now());
    svc.set_clock(hands.clone());
    go_away(&vault, svc.now());
    // A standing request that ends while they are out: the router's note
    // saying so is its own, not news that came in.
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "",
            Some(Channel::Voice),
            None,
            Until::VoiceEnds,
            "",
            svc.now(),
        ),
    );
    pass(&svc).await;
    assert_eq!(svc.notices_now().iter().filter(|n| n.title == ENDED_TITLE).count(), 1);

    let members = [
        svc.notice(from_a_helper(&svc, "Finished saved filters.")),
        svc.notice(from_a_helper(&svc, "Tests pass on the branch.")),
    ];
    pass(&svc).await;
    hands.forward(SignedDuration::from_mins(16));
    pass(&svc).await;
    assert!(svc.notices_now().iter().any(|n| n.title == "2 updates"), "sent as one batch");
    for id in members {
        assert!(went(&svc.notice_by_id(id).unwrap()).contains(&(Channel::Desktop, true)));
    }

    come_back(&vault);
    pass(&svc).await;
    assert_eq!(
        while_you_were_out(&svc).text,
        "Also: Coding tools and helpers: 2.",
        "the batch is its two members, and the request's end is not counted"
    );
}

#[tokio::test]
async fn a_notice_settled_while_kept_for_the_persons_return_is_not_told_as_kept() {
    let (svc, vault, _told, _dir) = with_vault();
    go_away(&vault, svc.now());
    let low = |text: &str, key: &str| {
        Notice::new("helpers", "Paseo · brave chipmunk", text, Urgency::Low, svc.now())
            .with_key(key)
            .with_domain(Some("agent"))
    };
    let settled = svc.notice(low("Tidied the docs.", "helpers:paseo:agent-1:done"));
    let withdrawn = svc.notice(low("Renamed a test.", "helpers:paseo:agent-2:done"));
    let kept = svc.notice(low("Bumped a version.", "helpers:paseo:agent-3:done"));
    pass(&svc).await;
    for id in [settled, withdrawn, kept] {
        assert!(svc.notice_by_id(id).unwrap().held, "kept for their return");
    }

    assert!(svc.settle_notice("helpers:paseo:agent-1:done", NoticeState::Resolved, "seen"));
    assert!(!svc.notice_by_id(settled).unwrap().held, "settled: no longer kept");
    // Closed by a path that did not let go of it: still not told as kept.
    svc.router().shared.update(withdrawn, |n| n.state = NoticeState::Withdrawn);

    come_back(&vault);
    pass(&svc).await;
    let told = |id| {
        svc.notice_by_id(id)
            .unwrap()
            .deliveries
            .iter()
            .any(|d| d.detail == "told in while you were out")
    };
    assert!(told(kept), "{:?}", svc.notice_by_id(kept).unwrap().deliveries);
    assert!(!told(settled));
    assert!(!told(withdrawn));
    assert!(!svc.notice_by_id(kept).unwrap().held);
}

#[tokio::test]
async fn a_post_that_hangs_holds_up_no_other_notice() {
    let (svc, vault, _told, _dir) = with_vault();
    stuck_phone(&svc).await;
    let mut session = open_voice(&svc);
    let now = svc.now();
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "brave chipmunk",
            Some(Channel::Push),
            None,
            Until::Stop,
            "",
            now,
        ),
    );
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "eager otter",
            Some(Channel::Voice),
            None,
            Until::Stop,
            "",
            now,
        ),
    );
    let posted = svc.notice(from_a_helper(&svc, "Finished saved filters."));
    let said = svc.notice(
        Notice::new(
            "helpers",
            "Paseo · eager otter",
            "Tests pass on the branch.",
            Urgency::Normal,
            now,
        )
        .with_about("eager otter")
        .with_domain(Some("agent")),
    );

    let started = Instant::now();
    pass(&svc).await;
    assert!(started.elapsed() < Duration::from_secs(30), "the pass went on without the post");
    let heard = session.said();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(heard[0].contains("Tests pass on the branch."), "{heard:?}");
    assert_eq!(went(&svc.notice_by_id(said).unwrap()), [(Channel::Voice, true)]);
    assert!(went(&svc.notice_by_id(posted).unwrap()).is_empty(), "the post is still going");

    let router = &svc.router().shared;
    assert_eq!(router.in_flight(posted), [Channel::Push]);
    assert_eq!(
        router.interruptions_last_hour(svc.now()),
        0,
        "both were asked for by a standing request: neither counts against the limit"
    );
}

#[tokio::test]
async fn a_post_on_its_way_counts_against_the_limit_only_when_the_router_chose_it() {
    let (svc, vault, _told, _dir) = with_vault();
    stuck_phone(&svc).await;
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "brave chipmunk",
            Some(Channel::Push),
            None,
            Until::Stop,
            "",
            svc.now(),
        ),
    );
    let asked = svc.notice(from_a_helper(&svc, "Finished saved filters."));
    let chosen = svc.notice(an_otter(&svc, "Tests pass on the branch."));
    pass(&svc).await;

    let router = &svc.router().shared;
    assert_eq!(router.in_flight(asked), [Channel::Push]);
    assert_eq!(router.in_flight(chosen), [Channel::Push]);
    assert_eq!(
        router.interruptions_last_hour(svc.now()),
        1,
        "the post nobody asked for is weighed against the limit before it lands; the asked-for \
         one is not"
    );
}

#[tokio::test]
async fn only_what_the_router_chose_by_itself_counts_against_the_hourly_limit() {
    let (svc, vault, _told, _dir) = with_vault();
    let apple = phone_app(&svc, 200).await;
    vault
        .update_notice_settings(|s| {
            s.limit_per_hour = 1;
            Ok(())
        })
        .unwrap();
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "brave chipmunk",
            Some(Channel::Push),
            None,
            Until::Stop,
            "",
            svc.now(),
        ),
    );
    svc.notice(from_a_helper(&svc, "Finished saved filters."));
    svc.notice(from_a_helper(&svc, "Tests pass on the branch."));
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 2, "asked for: both pushed");
    let router = &svc.router().shared;
    assert_eq!(router.interruptions_last_hour(svc.now()), 0, "and neither counted");

    // Nobody asked about this helper: the router's own choice, which counts.
    let chosen = svc.notice(an_otter(&svc, "Lint is clean."));
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 3, "under the limit: pushed");
    assert_eq!(went(&svc.notice_by_id(chosen).unwrap()), [(Channel::Push, true)]);
    assert_eq!(router.interruptions_last_hour(svc.now()), 1);

    let over = svc.notice(an_otter(&svc, "The docs are updated."));
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 3, "over the limit: not pushed");
    let over = svc.notice_by_id(over).unwrap();
    assert!(over.held, "batched instead");
    assert!(
        over.deliveries.iter().any(|d| d.detail.contains("hourly limit")),
        "{:?}",
        over.deliveries
    );
}

#[tokio::test]
async fn a_must_reach_notice_tries_the_next_channel_until_it_is_seen() {
    let (svc, _vault, told, _dir) = with_vault();
    let hands = Hands::at(Timestamp::now());
    svc.set_clock(hands.clone());
    let apple = phone_app(&svc, 200).await;
    let id = svc.notice(
        Notice::new(
            "helpers",
            "Paseo · brave chipmunk",
            "It deleted the wrong branch.",
            Urgency::Critical,
            svc.now(),
        )
        .with_domain(Some("agent")),
    );
    pass(&svc).await;
    assert_eq!(apple.titles(), ["Paseo · brave chipmunk"], "away from the desk: their phone first");
    pass(&svc).await;
    assert!(told.keys().is_empty(), "not again before it has waited");

    hands.forward(SignedDuration::from_mins(11));
    pass(&svc).await;
    assert_eq!(told.keys(), [format!("notice:{id}")], "then the desktop");
    assert_eq!(
        went(&svc.notice_by_id(id).unwrap()),
        [(Channel::Push, true), (Channel::Desktop, true)]
    );

    // Calls are not allowed, and once it is seen nothing more is tried.
    svc.mark_notices_seen(&[id]);
    hands.forward(SignedDuration::from_mins(11));
    pass(&svc).await;
    assert_eq!(apple.titles().len(), 1);
    assert_eq!(told.keys().len(), 1);
}

// ---- the thread channel ------------------------------------------------------

#[tokio::test]
async fn only_news_of_a_job_is_written_in_a_pinned_chat() {
    let (svc, vault, _told, _dir) = with_vault();
    let chat = jatayu_core::Conversation::new();
    vault.save_conversation(&chat).unwrap();
    vault.pin_conversation(chat.id, "Fitness", "\u{1f3cb}").unwrap();

    let helper = from_a_helper(&svc, "Done.").with_conversation(Some(chat.id));
    let (ok, why) = super::channels::deliver(&svc, &helper, Channel::Thread, false).await;
    assert!(!ok, "{why}");
    assert!(why.contains("pinned"), "{why}");
    assert!(vault.messages(chat.id).unwrap().is_empty());

    let job = a_jobs_update(&svc, JobId::new()).with_conversation(Some(chat.id));
    let (ok, why) = super::channels::deliver(&svc, &job, Channel::Thread, false).await;
    assert!(ok, "{why}");
    assert_eq!(vault.messages(chat.id).unwrap().len(), 1);
}

// ---- standing requests ---------------------------------------------------

#[tokio::test]
async fn a_request_until_voice_mode_ends_ends_when_the_session_does_and_says_so_once() {
    let (svc, vault, told, _dir) = with_vault();
    let session = open_voice(&svc);
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "",
            Some(Channel::Voice),
            None,
            Until::VoiceEnds,
            "",
            svc.now(),
        ),
    );
    pass(&svc).await;
    assert!(vault.notice_settings().unwrap().standing[0].is_active(), "the session is still open");
    assert_eq!(told.notice_changes(), 0);

    drop(session);
    pass(&svc).await;
    let request = vault.notice_settings().unwrap().standing[0].clone();
    assert!(!request.is_active());
    assert_eq!(request.ended_why, "voice mode ended");
    assert_eq!(told.notice_changes(), 1, "one change for the person's half");
    let notes: Vec<Notice> =
        svc.notices_now().into_iter().filter(|n| n.title == ENDED_TITLE).collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].source, "assistant");
    assert!(
        notes[0].text.starts_with(
            "I’ve stopped keeping you informed about coding tools and helpers by voice: voice mode ended."
        ),
        "{}",
        notes[0].text
    );
    assert_eq!(told.keys(), [format!("notice:{}", notes[0].id)]);

    pass(&svc).await;
    assert_eq!(told.notice_changes(), 1, "ended once");
    assert_eq!(told.notifications.lock().unwrap().len(), 1, "told once");
}

#[tokio::test]
async fn a_request_until_voice_mode_ends_made_with_no_session_ends_at_once() {
    let (svc, vault, told, _dir) = with_vault();
    ask_for(
        &vault,
        StandingRequest::new(
            "helpers",
            "",
            Some(Channel::Voice),
            None,
            Until::VoiceEnds,
            "",
            svc.now(),
        ),
    );
    pass(&svc).await;
    assert!(!vault.notice_settings().unwrap().standing[0].is_active());
    assert_eq!(told.notice_changes(), 1);
    let notes = svc.notices_now().into_iter().filter(|n| n.title == ENDED_TITLE).count();
    assert_eq!(notes, 1);
}

#[test]
fn the_end_of_a_request_is_said_in_plain_words() {
    let now = Timestamp::now();
    let request =
        StandingRequest::new("helpers", "", Some(Channel::Voice), None, Until::VoiceEnds, "", now);
    assert_eq!(
        ended_line(&request, "voice mode ended", "They come to your phone now."),
        "I’ve stopped keeping you informed about coding tools and helpers by voice: voice mode ended. \
         They come to your phone now."
    );
    let about = StandingRequest::new("jobs", "CI", None, None, Until::EndOfDay, "", now);
    assert_eq!(
        ended_line(&about, "your day ended", ""),
        "I’ve stopped keeping you informed about CI: your day ended."
    );
}

#[test]
fn the_persons_settings_say_when_it_is_quiet_when_a_call_may_go_and_when_the_day_ends() {
    let settings = AgentSettings {
        timezone: Some("UTC".into()),
        quiet_hours: QuietHours { enabled: true, start: "22:00".into(), end: "07:00".into() },
        calls: true,
        ..AgentSettings::default()
    };
    let at = |text: &str| text.parse::<Timestamp>().unwrap();
    let person_at = |now: &str, phone: bool| {
        let mut person = jatayu_core::notice::PersonNow::nowhere(at(now));
        person.phone = phone;
        super::situation::apply_settings(&mut person, &settings);
        person
    };
    let afternoon = person_at("2026-12-03T15:00:00Z", true);
    assert!(!afternoon.quiet);
    assert!(afternoon.calls_allowed);
    assert_eq!(afternoon.end_of_day, Some(at("2026-12-03T22:00:00Z")), "tonight's night");
    assert!(!person_at("2026-12-03T15:00:00Z", false).calls_allowed, "no phone to ring");
    let late = person_at("2026-12-03T23:00:00Z", true);
    assert!(late.quiet);
    assert!(!late.calls_allowed, "never in their night");
    assert_eq!(late.end_of_day, Some(at("2026-12-03T22:00:00Z")), "the night they are in");
}

// ---- the log in the vault ---------------------------------------------------

/// The Activity rows of notices in `vault`.
fn rows(vault: &Vault) -> Vec<Activity> {
    let query = ActivityQuery { kinds: vec![ActivityKind::Notice], ..ActivityQuery::default() };
    vault.activities(&query).unwrap().rows
}

#[tokio::test]
async fn a_recorded_notification_becomes_a_row_after_a_pass() {
    let (svc, vault, _told, _dir) = with_vault();
    svc.events().notify(a_mail("mail:42"));
    assert!(rows(&vault).is_empty(), "written by the loop");
    pass(&svc).await;
    let written = rows(&vault);
    assert_eq!(written.len(), 1, "{written:?}");
    assert_eq!(written[0].id.as_uuid(), svc.notices_now()[0].id.as_uuid());
    assert_eq!(written[0].text, "Sam Lee");
    assert_eq!(written[0].detail, "Lunch on Friday?");
}

#[tokio::test]
async fn answering_a_notice_changes_its_row_and_adds_none() {
    let (svc, vault, _told, _dir) = with_vault();
    let id =
        svc.notice_delivered(a_permission_request(&svc).with_key("ask:1"), &[Channel::Desktop]);
    pass(&svc).await;
    assert_eq!(rows(&vault)[0].answer, "");

    assert!(svc.settle_answered("ask:1", "allow", Channel::Desktop));
    // Not held back by the last write a moment ago.
    *lock(&svc.router().shared.last_saved) = None;
    pass(&svc).await;
    let written = rows(&vault);
    assert_eq!(written.len(), 1, "{written:?}");
    assert_eq!(written[0].id.as_uuid(), id.as_uuid());
    assert_eq!(written[0].answer, "allow");
}

#[tokio::test]
async fn a_notice_about_a_run_carries_it_to_its_row() {
    let (svc, vault, _told, _dir) = with_vault();
    let run = RoutineRunId::new();
    svc.events().notify(Notification::new(Level::Info, "Brief is ready").for_user().run(run));
    assert_eq!(svc.notices_now()[0].run, Some(run));
    pass(&svc).await;
    let written = rows(&vault);
    assert_eq!(written[0].run, Some(run));
    assert_eq!(written[0].about.map(|id| *id.as_uuid()), Some(*run.as_uuid()));
}

#[tokio::test]
async fn the_log_is_saved_and_read_back_after_a_lock() {
    let (svc, vault, told, _dir) = with_vault();
    let id = svc.notice_delivered(a_jobs_update(&svc, JobId::new()), &[Channel::Push]);
    pass(&svc).await;
    assert!(vault.notice_log().unwrap().get(id).is_some(), "written by the loop");
    assert_eq!(told.notice_changes(), 0, "with no change raised");

    svc.events().lock_state(true);
    assert!(svc.router().shared.snapshot().notices.is_empty(), "forgotten in memory");
    let back = svc.notices_now();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].id, id);
    assert_eq!(went(&back[0]), [(Channel::Push, true)]);
}

#[tokio::test]
async fn what_is_looked_at_while_the_vault_is_locked_never_costs_the_saved_log() {
    let (svc, vault, _told, _dir) = with_vault();
    let before = svc.notice_delivered(a_jobs_update(&svc, JobId::new()), &[Channel::Push]);
    pass(&svc).await;
    assert!(vault.notice_log().unwrap().get(before).is_some());

    // Locked as `Service::locked` does it, the vault before the sink. A
    // question card the lock took down settles its notice, and a poll asks
    // for the list, both while it is locked.
    vault.lock();
    svc.events().lock_state(true);
    assert!(!svc.settle_notice("question:call-1", NoticeState::Withdrawn, "no answer"));
    assert!(svc.notices_now().is_empty(), "nothing can be read while it is locked");
    assert!(svc.notice_by_id(before).is_none());
    assert!(lock(&svc.router().shared.log).vault.is_none(), "and nothing is marked as read");

    vault.unlock(Some(PASSWORD)).unwrap();
    svc.events().lock_state(false);
    svc.events().notify(a_mail("mail:42"));
    pass(&svc).await;
    let saved = vault.notice_log().unwrap();
    assert!(saved.get(before).is_some(), "the saved log was read again, not written over");
    assert!(saved.notices.iter().any(|n| n.key.as_deref() == Some("mail:42")), "{saved:?}");
    assert_eq!(svc.notices_now().len(), 2);
}

#[tokio::test]
async fn another_vault_opened_in_the_same_window_is_given_none_of_the_first_ones_notices() {
    let (svc, first, _told, _dir) = with_vault();
    svc.events().notify(a_mail("mail:1"));
    pass(&svc).await;
    // One more, not saved yet when the person opens another vault.
    svc.events().notify(a_mail("mail:2"));

    let dir = tempfile::tempdir().unwrap();
    let second = svc.set(new_vault(dir.path()));
    assert!(svc.notices_now().is_empty(), "the first vault's notices stay with it");
    svc.events().notify(a_mail("mail:3"));
    pass(&svc).await;
    let keys = |vault: &Vault| -> Vec<String> {
        vault.notice_log().unwrap().notices.iter().filter_map(|n| n.key.clone()).collect()
    };
    assert_eq!(keys(&second), ["mail:3"]);
    assert_eq!(keys(&first), ["mail:1"], "and the first one's log is as it was");
}

#[tokio::test]
async fn a_question_whose_turn_has_ended_is_withdrawn_when_the_log_is_read() {
    let (svc, vault, _told, _dir) = with_vault();
    let ended = svc.notice_delivered(a_question(&svc, "call-1"), &[Channel::Panel]);
    pass(&svc).await;
    assert!(vault.notice_log().unwrap().get(ended).unwrap().is_open(), "saved while it waited");

    // Forgotten in memory with its card up, as when the app quits; a new
    // turn asks before the saved log is read again.
    svc.events().lock_state(true);
    let waiting = svc.notice_delivered(a_question(&svc, "call-2"), &[Channel::Panel]);

    let ended = svc.notice_by_id(ended).unwrap();
    assert_eq!(ended.state, NoticeState::Withdrawn);
    assert!(!ended.needs_answer(), "out of Needs you");
    assert!(
        ended.deliveries.iter().any(|d| d.channel == Channel::Thread && d.detail == QUESTION_ENDED),
        "{:?}",
        ended.deliveries
    );
    assert!(svc.notice_by_id(waiting).unwrap().is_open(), "the question a turn waits on stays");
    pass(&svc).await;
    assert_eq!(vault.notice_log().unwrap().get(ended.id).unwrap().state, NoticeState::Withdrawn);
}

// ---- answers ---------------------------------------------------------------

#[tokio::test]
async fn the_first_answer_wins_and_the_rest_are_told_why_not() {
    let (svc, _vault, _told, _dir) = with_vault();
    let id = svc.notice(a_permission_request(&svc));

    let wrong = svc.answer_notice(id, "maybe later", Channel::Desktop).await.unwrap_err();
    assert!(wrong.contains("Allow, Deny"), "{wrong}");

    // Another channel's answer is running: this one is refused.
    lock(&svc.router().shared.log).answering.insert(id);
    assert_eq!(
        svc.answer_notice(id, "Allow", Channel::Push).await.unwrap_err(),
        "That one is being answered already."
    );
    lock(&svc.router().shared.log).answering.remove(&id);

    // Whatever the helper said, nothing is left claimed.
    match svc.answer_notice(id, "allow", Channel::Voice).await {
        Ok(_) => {
            let answered = svc.notice_by_id(id).unwrap();
            assert_eq!(answered.state, NoticeState::Answered);
            assert_eq!(answered.answer.unwrap().value, "allow");
        }
        Err(_) => {
            assert!(svc.notice_by_id(id).unwrap().is_open(), "a failed action leaves it open")
        }
    }
    assert!(!lock(&svc.router().shared.log).answering.contains(&id));

    svc.router().shared.update(id, |n| n.state = NoticeState::Answered);
    assert_eq!(
        svc.answer_notice(id, "Deny", Channel::Push).await.unwrap_err(),
        "That one was already answered."
    );
    svc.router().shared.update(id, |n| n.state = NoticeState::Resolved);
    assert_eq!(
        svc.answer_notice(id, "Deny", Channel::Push).await.unwrap_err(),
        "That one was already settled."
    );
}

#[test]
fn an_answer_whose_caller_went_away_lets_go_of_its_notice() {
    // One thread for the vault's work, which it does in the order asked:
    // while it is held, an answer stays where it waits, however busy the
    // machine is.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let (svc, _vault, _told, _dir) = with_vault();
        let id = svc.notice(a_permission_request(&svc));
        let claimed = || lock(&svc.router().shared.log).answering.contains(&id);
        // Holds the thread from its turn until what this answers is dropped.
        let hold = || {
            let (held, until_dropped) = std::sync::mpsc::channel::<()>();
            tokio::task::spawn_blocking(move || until_dropped.recv().is_ok());
            held
        };
        // The answer first waits for the log to be read, then claims the
        // notice and waits for the helper's service: held there, and dropped,
        // as a stopped turn or a phone that hung up drops it.
        let before_the_log = hold();
        let mut answering = Box::pin(svc.answer_notice(id, "Allow", Channel::Push));
        assert!(futures::poll!(answering.as_mut()).is_pending(), "it waits for the log");
        let before_the_service = hold();
        drop(before_the_log);
        while !claimed() {
            assert!(futures::poll!(answering.as_mut()).is_pending(), "it waits for the service");
            tokio::task::yield_now().await;
        }
        drop(answering);
        assert!(!claimed(), "let go when dropped");
        drop(before_the_service);
        let again = svc.answer_notice(id, "Allow", Channel::Push).await;
        assert_ne!(
            again.as_ref().err().map(String::as_str),
            Some("That one is being answered already."),
            "{again:?}"
        );
    });
}

#[tokio::test]
async fn a_question_a_turn_waits_on_is_answered_where_it_was_asked() {
    let (svc, _told) = service();
    let waiting =
        Notice::new("questions", "Assistant", "Send the mail to Sam?", Urgency::High, svc.now())
            .with_answers(
                vec![NoticeAnswer::new("Yes", "yes"), NoticeAnswer::new("No", "no")],
                None,
            )
            .with_reply(Reply::Question { id: "call-1".into() });
    let id = svc.notice_delivered(waiting, &[Channel::Panel]);
    let why = svc.answer_notice(id, "Yes", Channel::Push).await.unwrap_err();
    assert!(why.contains("where it was asked"), "{why}");
    assert!(svc.notice_by_id(id).unwrap().is_open());
}

// ---- the app on their phone ------------------------------------------------

/// News that is new and urgent, from a source nothing is standing for.
fn urgent_news(svc: &Service) -> Notice {
    Notice::new("helpers", "Paseo · eager otter", "The build broke.", Urgency::High, svc.now())
        .with_domain(Some("agent"))
}

#[tokio::test]
async fn urgent_news_while_away_is_a_push_to_the_app() {
    let (svc, vault, _told, _dir) = with_vault();
    let apple = phone_app(&svc, 200).await;
    go_away(&vault, svc.now());
    let id = svc.notice(urgent_news(&svc));
    pass(&svc).await;
    assert_eq!(apple.titles(), ["Paseo · eager otter"]);
    assert_eq!(went(&svc.notice_by_id(id).unwrap()), [(Channel::Push, true)]);
}

#[tokio::test]
async fn urgent_news_the_app_refuses_goes_by_email_and_the_notice_says_both() {
    let (svc, vault, _told, _dir) = with_vault();
    phone_app(&svc, 400).await;
    let account = email_from(&vault);
    go_away(&vault, svc.now());
    let id = svc.notice(urgent_news(&svc));
    pass(&svc).await;
    assert_eq!(vault.drafts(account).unwrap().len(), 1);
    let sent = went(&svc.notice_by_id(id).unwrap());
    assert!(sent.contains(&(Channel::Push, false)), "{sent:?}");
    assert!(sent.contains(&(Channel::Email, true)), "{sent:?}");
}

#[tokio::test]
async fn away_with_no_phone_and_an_email_account_gets_the_notice_by_email() {
    let (svc, vault, _told, _dir) = with_vault();
    let account = email_from(&vault);
    go_away(&vault, svc.now());
    let id = svc.notice(urgent_news(&svc));
    pass(&svc).await;
    assert_eq!(went(&svc.notice_by_id(id).unwrap()), [(Channel::Email, true)]);
    let drafts = vault.drafts(account).unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].to[0].email, "me@example.com");
    assert_eq!(drafts[0].subject, "Paseo · eager otter");
    assert!(drafts[0].body_html.contains("Open Jatayu to see it."), "{}", drafts[0].body_html);
    assert!(
        !drafts[0].body_html.contains("The build broke."),
        "private words stay out: {}",
        drafts[0].body_html
    );
}

#[tokio::test]
async fn away_with_no_phone_and_no_email_account_gets_the_notice_on_the_desktop() {
    let (svc, vault, told, _dir) = with_vault();
    go_away(&vault, svc.now());
    let id = svc.notice(urgent_news(&svc));
    pass(&svc).await;
    assert_eq!(went(&svc.notice_by_id(id).unwrap()), [(Channel::Desktop, true)]);
    assert_eq!(told.keys(), [format!("notice:{id}")]);
}

#[tokio::test]
async fn a_pushed_question_with_answers_and_no_conversation_opens_its_notice() {
    let (svc, vault, _told, _dir) = with_vault();
    let apple = crate::push::testing::phone_app(&svc, 200).await;
    go_away(&vault, svc.now());
    let id = svc.notice(a_permission_request(&svc));
    pass(&svc).await;
    assert_eq!(apple.sent().len(), 1);
    assert_eq!(apple.sent()[0]["jatayu"]["url"], format!("/?notice={id}"));
}
