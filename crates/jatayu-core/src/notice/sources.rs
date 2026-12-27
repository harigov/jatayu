//! What has something to tell the person, and how a desktop notification is
//! read as coming from one of them.

use super::*;
use serde::Serialize;

// ── Sources ──────────────────────────────────────────────────────────────

/// One kind of thing that has something to tell the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub key: &'static str,
    /// What the person calls it: "Coding agents".
    pub name: &'static str,
    /// How much it matters by default.
    pub urgency: Urgency,
    /// One line on what it tells them.
    pub about: &'static str,
    /// Feedback on the person's own action, never routed anywhere else.
    pub own_action: bool,
}

/// Every source, in the order the interface lists them.
pub const SOURCES: &[SourceInfo] = &[
    SourceInfo {
        key: "helpers",
        name: "Coding tools and helpers",
        urgency: Urgency::Normal,
        about: "Connected coding tools and helpers: when one finishes, fails or needs you.",
        own_action: false,
    },
    SourceInfo {
        key: "questions",
        name: "Questions for you",
        urgency: Urgency::High,
        about: "Questions Jatayu needs answered before it can carry on.",
        own_action: false,
    },
    SourceInfo {
        key: "jobs",
        name: "Background work",
        urgency: Urgency::Normal,
        about: "Research and things Jatayu is keeping an eye on for you.",
        own_action: false,
    },
    SourceInfo {
        key: "practice",
        name: "Practice",
        urgency: Urgency::Normal,
        about: "A practice case is ready or has been scored.",
        own_action: false,
    },
    SourceInfo {
        key: "routines",
        name: "Routines and briefs",
        urgency: Urgency::Normal,
        about: "What your routines and briefs found or made.",
        own_action: false,
    },
    SourceInfo {
        key: "assistant",
        name: "Assistant",
        urgency: Urgency::Normal,
        about: "When Jatayu reaches out on its own.",
        own_action: false,
    },
    SourceInfo {
        key: "schedule",
        name: "Changes to your schedule",
        urgency: Urgency::Normal,
        about: "Time Jatayu set aside or moved for you.",
        own_action: false,
    },
    SourceInfo {
        key: "mail",
        name: "Mail",
        urgency: Urgency::Normal,
        about: "New mail worth telling you about.",
        own_action: false,
    },
    SourceInfo {
        key: "mail-waiting",
        name: "Replies you were waiting for",
        urgency: Urgency::High,
        about: "A reply in a conversation you were waiting on.",
        own_action: false,
    },
    SourceInfo {
        key: "calendar",
        name: "Calendar",
        urgency: Urgency::High,
        about: "Events about to start, and new invitations.",
        own_action: false,
    },
    SourceInfo {
        key: "reminders",
        name: "Reminders",
        urgency: Urgency::High,
        about: "Reminders you set on tasks, and deadlines coming up.",
        own_action: false,
    },
    SourceInfo {
        key: "health",
        name: "Health",
        urgency: Urgency::Critical,
        about: "Medication and other health reminders.",
        own_action: false,
    },
    SourceInfo {
        key: "meetings",
        name: "Meetings",
        urgency: Urgency::Normal,
        about: "Notes and action items from your meetings.",
        own_action: false,
    },
    SourceInfo {
        key: "money",
        name: "Money",
        urgency: Urgency::Low,
        about: "Bank connections and accounts.",
        own_action: false,
    },
    SourceInfo {
        key: "feed",
        name: "Feed",
        urgency: Urgency::Low,
        about: "Your Feed's sources and episodes.",
        own_action: false,
    },
    SourceInfo {
        key: "sync",
        name: "Sync and connections",
        urgency: Urgency::Low,
        about: "When mail, calendar, server or health syncing stops or comes back.",
        own_action: false,
    },
    SourceInfo {
        key: "backup",
        name: "Backups",
        urgency: Urgency::Low,
        about: "Backups that failed or work again.",
        own_action: false,
    },
    SourceInfo {
        key: "versions",
        name: "New versions of Jatayu",
        urgency: Urgency::Low,
        about: "A newer version of the app on your computer.",
        own_action: false,
    },
    SourceInfo {
        key: "app",
        name: "What you just did",
        urgency: Urgency::Low,
        about: "Messages about your own actions, like a file import.",
        own_action: true,
    },
    SourceInfo {
        key: "other",
        name: "Everything else",
        urgency: Urgency::Normal,
        about: "Anything not listed above.",
        own_action: false,
    },
];

/// The source with `key`.
pub fn source(key: &str) -> Option<&'static SourceInfo> {
    SOURCES.iter().find(|s| s.key == key)
}

/// What a desktop notification's key prefix says about it: the source it is
/// read as, and the app it is about. `None` for a source leaves it to the
/// domain. `None` for an app means no app in particular, and the domain is
/// not asked: a listed prefix settles that by itself.
///
/// The apps that are `None` are about no one app: a timer, an account or a
/// feed that will not sync, a job, a routine, a backup, a question, the
/// router's own -- and a message already sent that did not go, which the
/// outbox still sends with Mail switched off, so the person must still hear
/// of it.
const KEYS: &[(&str, Option<&str>, Option<&str>)] = &[
    ("mail", Some("mail"), Some("mail")),
    ("mail-new", Some("mail"), Some("mail")),
    ("mail-send", Some("mail"), None),
    ("mail-ask", Some("questions"), None),
    ("mail-deadline", Some("reminders"), Some("mail")),
    ("reminder", Some("reminders"), Some("todo")),
    ("deadline", Some("reminders"), Some("todo")),
    ("timer", Some("reminders"), None),
    ("event-new", Some("calendar"), Some("calendar")),
    ("calendar-new", Some("calendar"), Some("calendar")),
    ("event-soon", Some("calendar"), Some("calendar")),
    ("dose", Some("health"), Some("health")),
    ("health-stale", Some("sync"), Some("health")),
    ("account", Some("sync"), None),
    ("feed", Some("sync"), Some("feed")),
    ("calendars", Some("sync"), None),
    ("remote", Some("sync"), None),
    ("job", Some("jobs"), None),
    ("update", Some("jobs"), None),
    ("practice", Some("practice"), Some("practice")),
    ("routine", Some("routines"), None),
    ("meeting", Some("meetings"), Some("notes")),
    ("meeting-expiry", Some("meetings"), Some("notes")),
    ("money", Some("money"), Some("money")),
    ("news", Some("feed"), Some("feed")),
    ("backup", Some("backup"), None),
    ("app-version", Some("versions"), None),
    ("browser-extension", Some("versions"), None),
    ("helpers", Some("helpers"), None),
    ("question", Some("questions"), None),
    ("questions", Some("questions"), None),
    ("ask", Some("questions"), None),
    ("confirm", Some("questions"), None),
    ("contact", Some("assistant"), None),
    ("schedule", Some("schedule"), None),
    ("notice", None, None),
];

/// The same for a notification whose key says nothing: the source and the app
/// its domain (a scope name) points to.
const DOMAINS: &[(&str, &str, Option<&str>)] = &[
    ("mail", "mail", Some("mail")),
    ("accounts", "sync", None),
    ("calendars", "calendar", Some("calendar")),
    ("tasks", "reminders", Some("todo")),
    ("health", "health", Some("health")),
    ("agent", "jobs", None),
    ("meetings", "meetings", Some("notes")),
    ("money", "money", Some("money")),
    ("news", "feed", Some("feed")),
    ("practice", "practice", Some("practice")),
    ("files", "app", Some("files")),
];

/// A key's prefix: the part before the first `:`, or the whole key.
pub(super) fn key_prefix(key: Option<&str>) -> &str {
    key.unwrap_or("").trim().split(':').next().unwrap_or("")
}

/// The source a desktop notification came from, read from its key's prefix
/// -- the part before the first `:`, or the whole key when it has none --
/// and, failing that, its domain (a scope name). `"other"` when neither
/// says.
///
/// Today's notifications were never tagged with a source, so this table is
/// how the router tells them apart. Every key the service and the shells
/// set today, where, and the source it is read as. Some keys are shared by
/// two call sites on purpose (a failure and its recovery, a retry and the
/// final word): the newer replaces the older, and both are the same source.
///
/// | Key | Set by | Source |
/// |---|---|---|
/// | `mail:{message}` | one new mail (`arrivals`) | mail |
/// | `mail-new:{account}:{message}` | several new mails (`arrivals`) | mail |
/// | `mail-send:{draft}` | not sent yet / not sent (`mail::outbox`) | mail |
/// | `mail-ask:{draft}` | another tool waiting to send (`notices::sending`) | questions |
/// | `mail-deadline:{task}` | a deadline found in a mail (`mail::deadlines`) | reminders |
/// | `event-new:{calendar}:{uid}` | a new event after a sync (`arrivals`) | calendar |
/// | `calendar-new:{calendar}` | several new events (`arrivals`) | calendar |
/// | `event-soon:{calendar}:{uid}`, `event-soon:several` | events about to start (`arrivals`) | calendar |
/// | `reminder:{task}` | a task's reminder (`reminders`) | reminders |
/// | `deadline:{task}` | a time-sensitive task (`deadlines`) | reminders |
/// | `timer:{id}` | a timer, should one come this way (the desktop's own alarm uses it) | reminders |
/// | `dose:{medication}:{due}` | a medication due (`health::reminders`) | health |
/// | `health-stale:{source}:{when}` | the phone stopped sending health data (`health::reminders`) | sync |
/// | `account:{id}:sign-in`, `account:{id}:mail` | sign in again, mail not syncing / syncing again (`trouble`) | sync |
/// | `feed:{calendar}`, `calendars:{account}` | calendars not refreshing (`domains::calendars`; a calendar *feed*, not the Feed app) | sync |
/// | `remote:unreachable`, `remote:restarted`, `remote:outdated` | the server out of reach / restarted / newer than this copy (the desktop's `remote`) | sync |
/// | `job:{job}` | research or a project ready, the assistant's task done or failed (`jobs`, `jobs::task`) | jobs |
/// | `update:{job or from}` | a job's or a watch's update nobody heard (`reach`) | jobs |
/// | `practice:{item}` | a case written or marked, a round of questions ready (Practice's background work) | practice |
/// | `routine:{id}`, `routine:{id}:{subject}` | a routine ready or failed (`scheduler`) | routines |
/// | `meeting:{recording}` | meeting notes ready (`meeting::pipeline`) | meetings |
/// | `meeting-expiry:{recording}` | a failed recording about to be deleted (`meeting::spool`) | meetings |
/// | `money:{link}` | a bank link failed or needs signing in (`money::refresh`) | money |
/// | `news:{source}` | a Feed source failed or paused (`news::refresh`) | feed |
/// | `backup` | backups failing / working again (`backup::task`) | backup |
/// | `app-version` | a newer version of the desktop app (the desktop's `updates`) | versions |
/// | `browser-extension` | the browser extension's update can do more (the desktop's `browserext`) | versions |
/// | `helpers:{connection}:…` | a followed helper (`jobs::follow`) | helpers |
/// | `question:…`, `ask:…`, `confirm:…` | a question a turn waits on | questions |
/// | `contact:…` | the assistant reaching out on its own | assistant |
/// | `schedule:{run}` | what a run put on their calendar or moved (`told`) | schedule |
/// | none, domain `files` | files that could not be added (`domains::files`) | app |
/// | none, domain `meetings` | a recording stopped (the desktop's `capture`) | meetings |
/// | none, no domain | a timer rang with no desk to ring (`jatayu-server`) | other |
///
/// The router's own desktop notices (`notice:{id}`) are deliberately not
/// listed: they are a notice already in the log, delivered, and must not
/// be read back in as a new one.
pub fn source_for_key(key: Option<&str>, domain: Option<&str>) -> &'static str {
    let prefix = key_prefix(key);
    if let Some(found) = KEYS.iter().find(|(p, ..)| *p == prefix).and_then(|(_, source, _)| *source)
    {
        return found;
    }
    let domain = domain.unwrap_or("");
    DOMAINS.iter().find(|(d, ..)| *d == domain).map_or("other", |(_, source, _)| source)
}

/// The app a desktop notification is about, by its key and its domain as
/// [`source_for_key`] reads them -- an interface section id, as
/// [`crate::domain::Domain::app`] names apps -- or `None` for one about
/// no app in particular (a job, a routine, a backup, a sync failure, a
/// timer). A notification about an app the person switched off is not shown:
/// it would bring back what they put away.
pub fn app_for_key(key: Option<&str>, domain: Option<&str>) -> Option<&'static str> {
    let prefix = key_prefix(key);
    if let Some((_, _, app)) = KEYS.iter().find(|(p, ..)| *p == prefix) {
        return *app;
    }
    let domain = domain.unwrap_or("");
    DOMAINS.iter().find(|(d, ..)| *d == domain).and_then(|(_, _, app)| *app)
}

/// How much `source` matters now: the person's own choice, else the
/// source's default.
pub fn urgency_for(source_key: &str, settings: &NoticeSettings) -> Urgency {
    settings
        .pref(source_key)
        .and_then(|p| p.urgency)
        .or_else(|| source(source_key).map(|s| s.urgency))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::super::tests::pref;
    use super::*;

    use Channel::Push;
    use Urgency::{Critical, High, Low, Normal};

    #[test]
    fn a_notification_names_the_app_it_is_about_and_none_for_the_rest() {
        assert_eq!(app_for_key(Some("mail-new:abc"), Some("mail")), Some("mail"));
        assert_eq!(app_for_key(Some("reminder:1"), None), Some("todo"));
        assert_eq!(app_for_key(Some("event-soon:x"), None), Some("calendar"));
        assert_eq!(app_for_key(Some("meeting:x"), None), Some("notes"));
        assert_eq!(app_for_key(Some("dose:x"), Some("health")), Some("health"));
        assert_eq!(app_for_key(Some("practice:x"), None), Some("practice"));
        assert_eq!(app_for_key(Some("thread:9"), Some("mail")), Some("mail"), "by its domain");
        assert_eq!(app_for_key(None, Some("news")), Some("feed"));
        for none in
            ["job:1", "routine:2", "backup", "timer:3", "account:4", "notice:5", "mail-send:6"]
        {
            assert_eq!(app_for_key(Some(none), Some("mail")), None, "{none}");
        }
        assert_eq!(app_for_key(None, None), None);
    }

    // ── Sources ──

    #[test]
    fn every_key_set_today_is_read_as_its_source() {
        let cases: &[(Option<&str>, Option<&str>, &str)] = &[
            (Some("mail:0193a1b2-7c00-7000-8000-000000000001"), Some("mail"), "mail"),
            (Some("mail-new:0193-account:0193-message"), Some("mail"), "mail"),
            (Some("mail-send:0193-draft"), Some("mail"), "mail"),
            (Some("mail-ask:0193-draft"), Some("mail"), "questions"),
            (Some("mail-deadline:0193-task"), Some("tasks"), "reminders"),
            (Some("event-new:0193-calendar:uid-1@example.com"), Some("calendars"), "calendar"),
            (Some("calendar-new:0193-calendar"), Some("calendars"), "calendar"),
            (Some("event-soon:0193-calendar:uid-1@example.com"), Some("calendars"), "calendar"),
            (Some("event-soon:several"), Some("calendars"), "calendar"),
            (Some("reminder:0193-task"), Some("tasks"), "reminders"),
            (Some("deadline:0193-task"), Some("tasks"), "reminders"),
            (Some("dose:0193-medication:1764774000"), Some("health"), "health"),
            (Some("health-stale:0193-source:2026-11-15"), Some("health"), "sync"),
            (Some("health-stale:0193-source:1764774000"), Some("health"), "sync"),
            (Some("account:0193-account:sign-in"), Some("accounts"), "sync"),
            (Some("account:0193-account:mail"), Some("mail"), "sync"),
            (Some("feed:0193-calendar"), Some("calendars"), "sync"),
            (Some("calendars:0193-account"), Some("calendars"), "sync"),
            (Some("remote:unreachable"), None, "sync"),
            (Some("remote:restarted"), None, "sync"),
            (Some("remote:outdated"), None, "sync"),
            (Some("job:0193-job"), Some("agent"), "jobs"),
            (Some("update:0193-job"), Some("agent"), "jobs"),
            (Some("update:Watch: CI on PR 412"), Some("agent"), "jobs"),
            (Some("practice:0193-item"), Some("practice"), "practice"),
            (Some("routine:0193-routine"), Some("agent"), "routines"),
            (Some("routine:0193-routine:subject-1"), Some("agent"), "routines"),
            (Some("meeting:0193-recording"), Some("meetings"), "meetings"),
            (Some("meeting-expiry:0193-recording"), Some("meetings"), "meetings"),
            (Some("money:0193-link"), Some("money"), "money"),
            (Some("news:0193-source"), Some("news"), "feed"),
            (Some("backup"), None, "backup"),
            (Some("schedule:0193-run"), Some("tasks"), "schedule"),
            (Some("helpers:paseo:agent-1:request-1"), Some("agent"), "helpers"),
            (Some("helpers:paseo:down"), Some("agent"), "helpers"),
            (Some("timer:0193-timer"), None, "reminders"),
            (None, Some("files"), "app"),
            (None, Some("meetings"), "meetings"),
            (None, None, "other"),
        ];
        for (key, domain, want) in cases {
            assert_eq!(source_for_key(*key, *domain), *want, "{key:?} in {domain:?}");
            assert!(source(want).is_some(), "{want} is a source");
        }
    }

    #[test]
    fn a_key_nobody_knows_falls_back_to_its_domain() {
        assert_eq!(source_for_key(Some("brand-new:1"), Some("tasks")), "reminders");
        assert_eq!(source_for_key(Some("brand-new:1"), Some("accounts")), "sync");
        assert_eq!(source_for_key(Some("brand-new:1"), Some("screentime")), "other");
        assert_eq!(source_for_key(Some(""), Some("mail")), "mail");
        assert_eq!(source_for_key(Some("notice:0193"), None), "other");
    }

    #[test]
    fn every_source_is_listed_once_and_only_one_is_the_persons_own_action() {
        let mut keys: Vec<&str> = SOURCES.iter().map(|s| s.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SOURCES.len());
        let own: Vec<&str> = SOURCES.iter().filter(|s| s.own_action).map(|s| s.key).collect();
        assert_eq!(own, vec!["app"]);
        assert!(source("other").is_some());
        assert!(source("nobody").is_none());
    }

    #[test]
    fn a_source_matters_as_the_person_chose_else_by_its_default() {
        let mut s = NoticeSettings::default();
        assert_eq!(urgency_for("health", &s), Critical);
        assert_eq!(urgency_for("money", &s), Low);
        assert_eq!(urgency_for("nobody", &s), Normal);
        s.prefs.push(pref("money", Some(High), None));
        assert_eq!(urgency_for("money", &s), High);
        s.prefs.push(pref("health", None, Some(Push)));
        assert_eq!(
            urgency_for("health", &s),
            Critical,
            "a pref without an urgency keeps the default"
        );
    }

    /// A row naming a source that is not in [`SOURCES`] would be filed under
    /// nothing, and a prefix listed twice would be read only the first time.
    #[test]
    fn every_key_row_names_a_listed_source() {
        let mut seen = std::collections::HashSet::new();
        for (prefix, key_source, _) in KEYS {
            assert!(seen.insert(prefix), "{prefix} twice");
            if let Some(key_source) = key_source {
                assert!(source(key_source).is_some(), "{prefix} -> {key_source}");
            }
        }
        for (domain, domain_source, _) in DOMAINS {
            assert!(source(domain_source).is_some(), "{domain} -> {domain_source}");
        }
    }
}
