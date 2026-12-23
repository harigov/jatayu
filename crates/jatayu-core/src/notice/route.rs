//! Where the person is and what their day is, and the plan for reaching them.

use super::*;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

// ── The person, now ──────────────────────────────────────────────────────

/// Where the person is, as far as the router can tell. Built by the service
/// from the desk, the voice sessions and their phones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonNow {
    pub now: Timestamp,
    /// Using this computer: active lately, screen unlocked.
    pub at_desk: bool,
    /// A voice session is open, at the computer or on a call.
    pub voice_open: bool,
    /// A phone (or a browser) of theirs has the web app's notifications
    /// turned on: [`Channel::Push`] reaches it, and a call can ring it.
    #[serde(default)]
    pub phone: bool,
    /// One of those phones is the Jatayu app, which a push reaches with the
    /// app closed: the last stop for what needs them. See
    /// `docs/plans/phone-notifications.md`.
    #[serde(default)]
    pub app: bool,
    /// A mail account is chosen in [`NoticeSettings::email_from`], so
    /// [`Channel::Email`] can reach them.
    #[serde(default)]
    pub email: bool,
    /// They are using Jatayu on a phone or in a browser right now -- it was
    /// touched in the last couple of minutes -- so what reaches the desktop
    /// is already on the screen in their hand, and is not pushed as well.
    #[serde(default)]
    pub on_phone: bool,
    /// A card can be put on the panel: a desktop is there to ask its
    /// question. Without one -- a headless server, no desktop paired -- a
    /// notice with answers goes to the desktop or the phone instead.
    #[serde(default)]
    pub panel: bool,
    /// Inside their quiet hours (or night).
    pub quiet: bool,
    /// A call is allowed now.
    pub calls_allowed: bool,
    /// In a calendar event.
    pub in_event: bool,
    /// When their day ends: the start of tonight's night, as [`tonight`]
    /// reckons it -- the night they are in, or else the next one. An
    /// end-of-day request without its own [`StandingRequest::ends_at`]
    /// ends once `now` reaches it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_of_day: Option<Timestamp>,
}

impl PersonNow {
    /// Nobody anywhere: what a test or a headless server starts from.
    pub fn nowhere(now: Timestamp) -> Self {
        Self {
            now,
            at_desk: false,
            voice_open: false,
            phone: false,
            app: false,
            email: false,
            on_phone: false,
            panel: false,
            quiet: false,
            calls_allowed: false,
            in_event: false,
            end_of_day: None,
        }
    }

    /// Whether `channel` can reach them now. The panel only when there is
    /// one to put a card on; email only when a mail account is chosen to
    /// send it from.
    pub fn can_use(&self, channel: Channel) -> bool {
        match channel {
            Channel::Voice => self.voice_open,
            Channel::Push => self.phone || self.app,
            Channel::Call => (self.phone || self.app) && self.calls_allowed && !self.quiet,
            Channel::Panel => self.panel,
            Channel::Desktop | Channel::Thread | Channel::Brief => true,
            Channel::Email => self.email,
        }
    }
}

// ── The person's day ─────────────────────────────────────────────────────

/// When the person's day ends, for an "until the end of your day" made at
/// `now`: the start of their next night at or after `now`, in their zone.
/// Their night is [`crate::agent::AgentSettings::night`] -- quiet hours'
/// start, or 22:00 while those are off. Made inside a night (late, or
/// after midnight), it is the start of the *next* night: a request made at
/// 23:00 holds through tomorrow, not for no time at all.
///
/// Quiet hours whose start equals their end, or that cannot be read, are
/// no night at all; the day then ends at 22:00 as it does with them off.
/// `None` only when the moment cannot be put on the clock in their zone.
pub fn end_of_day(settings: &crate::agent::AgentSettings, now: Timestamp) -> Option<Timestamp> {
    let (night, start) = night_of(settings);
    let local = now.to_zoned(settings.zone());
    let from = night.ends_after(&local).unwrap_or(local);
    next_start(&from, start)
}

/// The start of the night that closes the person's present day: the night
/// they are in now (begun this evening, or last evening when it is after
/// midnight), or else the next one. What [`PersonNow::end_of_day`] holds,
/// so an end-of-day request with no [`StandingRequest::ends_at`] ends the
/// moment the night begins -- unlike [`end_of_day`], this does not move on
/// to tomorrow's night once tonight's has started.
pub fn tonight(settings: &crate::agent::AgentSettings, now: Timestamp) -> Option<Timestamp> {
    let (night, start) = night_of(settings);
    let local = now.to_zoned(settings.zone());
    if !night.contains(&local) {
        return next_start(&local, start);
    }
    let day = if local.time() >= start { local.date() } else { local.date().yesterday().ok()? };
    Some(day.to_datetime(start).to_zoned(local.time_zone().clone()).ok()?.timestamp())
}

/// The person's night as [`end_of_day`] and [`tonight`] reckon it, with its
/// start: their night when it is a real span, else 22:00 to 07:00.
fn night_of(
    settings: &crate::agent::AgentSettings,
) -> (crate::agent::QuietHours, jiff::civil::Time) {
    let night = settings.night();
    let start = crate::agent::parse_clock(&night.start);
    let end = crate::agent::parse_clock(&night.end);
    match (start, end) {
        (Some(start), Some(end)) if start != end => {
            (crate::agent::QuietHours { enabled: true, ..night }, start)
        }
        _ => {
            let fallback = crate::agent::QuietHours { enabled: true, ..Default::default() };
            let start = crate::agent::parse_clock(&fallback.start)
                .unwrap_or_else(|| jiff::civil::time(22, 0, 0, 0));
            (fallback, start)
        }
    }
}

/// The first `start` o'clock at or after `from`, in `from`'s zone.
fn next_start(from: &jiff::Zoned, start: jiff::civil::Time) -> Option<Timestamp> {
    let zone = from.time_zone().clone();
    let today = from.date().to_datetime(start).to_zoned(zone.clone()).ok()?;
    if today >= *from {
        return Some(today.timestamp());
    }
    let tomorrow = from.date().tomorrow().ok()?;
    Some(tomorrow.to_datetime(start).to_zoned(zone).ok()?.timestamp())
}

// ── The router's rules ───────────────────────────────────────────────────

/// What the router holds a notice for, when not now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hold {
    /// Not held.
    #[default]
    No,
    /// Sent with others as one, at the next [`BATCH_EVERY`].
    Batch,
    /// Kept for the brief and "while you were out".
    Brief,
    /// Said once quiet hours end. [`plan`] no longer holds anything this
    /// way -- in quiet hours what is not critical goes to the phone or the
    /// desktop at once, so a request that ends before morning loses
    /// nothing -- but the router may still use it for its own reasons.
    QuietEnds,
}

/// What the router does with one notice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// Channels to use now, besides any legacy path that already delivered
    /// it. Empty: nothing more now.
    pub channels: Vec<Channel>,
    pub hold: Hold,
    /// Try the next channel after [`ESCALATE_AFTER`] with no answer.
    pub escalate: bool,
    /// Why, in a few words, for the log.
    pub why: String,
}

/// The standing request that decides how a notice from `source` about
/// `about` reaches the person: an active one naming this source (or every
/// source), the more specific first, then the newest.
///
/// Specific means: one whose `about` is found, as whole words, in the
/// notice's `about` beats one with no `about`; and between two otherwise
/// alike, one naming this source beats one for every source (`*`). A
/// request's `about` of only punctuation counts as none. A request whose
/// `about` is not found does not match at all.
pub fn matching_request<'a>(
    settings: &'a NoticeSettings,
    source_key: &str,
    about: &str,
) -> Option<&'a StandingRequest> {
    best_request(settings, source_key, about, true)
}

/// [`matching_request`] among the requests that name `source_key` itself,
/// leaving out those for every source: what may override the person's
/// mute on that source.
pub fn matching_named_request<'a>(
    settings: &'a NoticeSettings,
    source_key: &str,
    about: &str,
) -> Option<&'a StandingRequest> {
    best_request(settings, source_key, about, false)
}

/// The best active request for `source_key` and `about`, as
/// [`matching_request`] ranks them; `everything` says whether a request for
/// every source (`*`) may be among them.
fn best_request<'a>(
    settings: &'a NoticeSettings,
    source_key: &str,
    about: &str,
    everything: bool,
) -> Option<&'a StandingRequest> {
    let about_words = normalize_words(about);
    let mut best: Option<(&StandingRequest, u8)> = None;
    for r in settings.standing.iter().filter(|r| r.is_active()) {
        let named = r.source == source_key;
        if !named && !(everything && r.source == "*") {
            continue;
        }
        let wanted = normalize_words(&r.about);
        let about_score = if wanted.is_empty() {
            0
        } else if contains_words(&about_words, &wanted) {
            2
        } else {
            continue;
        };
        let specificity = about_score + u8::from(named);
        let better = match best {
            None => true,
            Some((b, s)) => specificity > s || (specificity == s && r.created_at > b.created_at),
        };
        if better {
            best = Some((r, specificity));
        }
    }
    best.map(|(r, _)| r)
}

/// Whether `request` has ended now, and why. `voice_was_open` says whether a
/// voice session was open when the request was made (a "until voice mode
/// ends" made with none open ends at once); `was_away` whether the person
/// was away from the desk since it was made.
///
/// An end-of-day request ends at its own [`StandingRequest::ends_at`] when
/// it has one; one saved without it ends when `now` reaches the person's
/// [`PersonNow::end_of_day`], provided it was made before that moment (one
/// made inside tonight's night waits for tomorrow's).
pub fn request_ends(
    request: &StandingRequest,
    person: &PersonNow,
    voice_was_open: bool,
    was_away: bool,
) -> Option<&'static str> {
    if !request.is_active() {
        return None;
    }
    match &request.until {
        Until::Stop => None,
        Until::EndOfDay => match request.ends_at {
            Some(end) => (person.now >= end).then_some("your day ended"),
            None => person
                .end_of_day
                .filter(|end| person.now >= *end && request.created_at < *end)
                .map(|_| "your day ended"),
        },
        Until::VoiceEnds => (!person.voice_open || !voice_was_open).then_some("voice mode ended"),
        Until::BackAtDesk => (was_away && person.at_desk).then_some("you're back at your desk"),
        Until::At { at } => (person.now >= *at).then_some("its time came"),
    }
}

/// The channel the router picks for a notice it delivers itself, with
/// nothing more specific asked for: a voice session when one is open (and
/// it is not quiet hours), the desk when they are at it, their phone when
/// it can be reached, the desktop otherwise. On the desk, a notice with
/// answers goes on the panel, where they are buttons -- when there is a
/// panel to put it on ([`PersonNow::panel`]); with none, the desktop.
///
/// "Their phone" is [`phone_channel`]: a notification on it when one can
/// take them, otherwise email when an account is chosen.
pub fn auto_channel(notice: &Notice, person: &PersonNow, away: bool) -> Channel {
    if person.voice_open && !person.quiet {
        return Channel::Voice;
    }
    let on_the_desk = if person.can_use(Channel::Panel) && Channel::Panel.carries(notice) {
        Channel::Panel
    } else {
        Channel::Desktop
    };
    if person.at_desk && !away {
        return on_the_desk;
    }
    phone_channel(notice, person).unwrap_or(on_the_desk)
}

/// The way to the person's phone for `notice`, if there is one: a push
/// notification when the app can take it, else one when a browser has the
/// web app's notifications turned on, else email when a mail account is
/// chosen. `None` when none of those can reach them.
pub fn phone_channel(notice: &Notice, person: &PersonNow) -> Option<Channel> {
    if person.app || person.phone {
        return Some(Channel::Push);
    }
    if person.email && Channel::Email.carries(notice) {
        return Some(Channel::Email);
    }
    None
}

/// The other way to the same phone, for a channel named that cannot reach
/// them now: "on my phone" asked for a push with no phone set up for one
/// lands by email when an account is chosen, and email asked for with no
/// account chosen lands as a push when a phone can take one. `None` when
/// neither can.
fn phone_stand_in(channel: Channel, person: &PersonNow) -> Option<Channel> {
    let pushable = person.phone || person.app;
    match channel {
        Channel::Push if !pushable && person.email => Some(Channel::Email),
        Channel::Email if !person.email && pushable => Some(Channel::Push),
        _ => None,
    }
}

/// Whether `channel` can reach the person now with `notice`, this urgent:
/// it is open to them, it can carry this notice ([`Channel::carries`]), and
/// in quiet hours it is not aloud (a voice session, a call) unless the
/// notice is critical.
fn usable(channel: Channel, notice: &Notice, person: &PersonNow, urgency: Urgency) -> bool {
    let aloud = matches!(channel, Channel::Voice | Channel::Call);
    person.can_use(channel)
        && channel.carries(notice)
        && !(person.quiet && aloud && urgency < Urgency::Critical)
}

/// The channel the router picks by itself: [`auto_channel`], except that a
/// critical notice is still said in an open voice session in quiet hours.
fn choose(notice: &Notice, person: &PersonNow, away: bool, urgency: Urgency) -> Channel {
    if urgency == Urgency::Critical && person.voice_open {
        return Channel::Voice;
    }
    auto_channel(notice, person, away)
}

/// The standing request that decides about `notice`, if one does.
///
/// Muting its source is the standing choice; a standing request naming that
/// source is a newer, explicit one ("keep me informed about Paseo agents by
/// voice"), so it wins. One for every source does not: "everything by voice"
/// was not said with a muted source in mind.
fn request_for<'a>(notice: &Notice, settings: &'a NoticeSettings) -> Option<&'a StandingRequest> {
    if settings.pref(&notice.source).is_some_and(|p| p.muted) {
        matching_named_request(settings, &notice.source, &notice.about)
    } else {
        matching_request(settings, &notice.source, &notice.about)
    }
}

/// How much `notice` matters to the person, as [`plan`] weighs it: what they
/// asked for, else their choice for its source, else its own.
pub fn urgency_of(notice: &Notice, settings: &NoticeSettings) -> Urgency {
    request_for(notice, settings)
        .and_then(|r| r.urgency)
        .or_else(|| settings.pref(&notice.source).and_then(|p| p.urgency))
        .unwrap_or(notice.urgency)
}

/// What the router does with `notice`.
///
/// `legacy` is where today's own path already delivered it (empty for a
/// notice from a new source, which the router delivers itself).
/// `interruptions` is how many times the router interrupted the person in
/// the last hour.
///
/// How much it matters is the matching standing request's urgency, else the
/// person's choice for its source ([`SourcePref::urgency`]), else its own.
/// A channel "can be used" when it is open to them now, can carry this
/// notice (the panel only one with answers, and only when there is a panel;
/// email only when a mail account is chosen) and, in quiet hours, is not
/// aloud (voice, a call) unless the notice is critical.
///
/// The rules, in order:
/// 1. A source's own-action feedback gets nothing more, whatever was asked
///    for; a muted source gets nothing more unless a standing request naming
///    that very source matches -- one for every source (`*`) does not
///    reach a muted one.
/// 2. A standing request matches ([`matching_request`]): the channel it
///    names when that can be used; else the source's chosen channel
///    ([`SourcePref::channel`]) when that can; else the router's own pick.
///    Nothing more when the legacy path already used that channel. A
///    standing request comes before being away, and the hourly limit does
///    not apply: the person asked for it.
/// 3. Away: something that needs them (high or critical) is said in an
///    open voice session, else sent to their phone (or by email when no
///    phone can be reached), else to the desktop; normal news is batched;
///    low is kept for their return.
/// 4. A legacy notice with nothing asked for gets nothing more -- the
///    promise that keeps this safe. A source's chosen channel alone does
///    not count as asking: it says where the router reaches them when the
///    router chooses, and for a legacy notice it does not.
/// 5. A new source's notice: low is kept for the brief; otherwise the
///    source's chosen channel when it can be used, else the router's own
///    pick ([`auto_channel`], which in quiet hours goes to the desk or the
///    phone rather than a voice session); over the hourly limit, anything
///    below high that would interrupt is batched instead.
/// 6. Critical escalates until answered or seen, wherever it went first --
///    except a legacy notice, which escalates only when the person made it
///    critical (a standing request's urgency, or their choice for its
///    source), never on its own urgency alone: that is its source's default
///    (a medication reminder is critical by default), and its own path
///    decides how hard it tries.
pub fn plan(
    notice: &Notice,
    legacy: &[Channel],
    person: &PersonNow,
    settings: &NoticeSettings,
    interruptions: u32,
) -> Plan {
    if source(&notice.source).is_some_and(|i| i.own_action) {
        return Plan { why: "feedback on your own action".into(), ..Plan::default() };
    }
    let pref = settings.pref(&notice.source);
    let muted = pref.is_some_and(|p| p.muted);
    let request = request_for(notice, settings);
    if muted && request.is_none() {
        return Plan { why: "you muted this source".into(), ..Plan::default() };
    }
    let away = settings.is_away(person.now);
    let raised = request.and_then(|r| r.urgency).or_else(|| pref.and_then(|p| p.urgency));
    let urgency = raised.unwrap_or(notice.urgency);
    let delivered_before = !legacy.is_empty() || notice.legacy;
    let escalate = if delivered_before {
        raised == Some(Urgency::Critical)
    } else {
        urgency == Urgency::Critical
    };
    let preferred = pref.and_then(|p| p.channel).filter(|c| usable(*c, notice, person, urgency));
    let fresh = |c: Channel| if legacy.contains(&c) { Vec::new() } else { vec![c] };

    if let Some(request) = request {
        let asked = request
            .channel
            .map(|c| phone_stand_in(c, person).unwrap_or(c))
            .filter(|c| usable(*c, notice, person, urgency));
        let c = asked.or(preferred).unwrap_or_else(|| choose(notice, person, away, urgency));
        let mut why = format!("you asked for {}", request.in_words());
        if let Some(wanted) = request.channel
            && asked.is_none()
        {
            let reason = if person.can_use(wanted) && !wanted.carries(notice) {
                "can't carry this one"
            } else {
                "can't reach you now"
            };
            why.push_str(&format!("; {} {reason}", wanted.as_str()));
        }
        return Plan { channels: fresh(c), hold: Hold::No, escalate, why };
    }

    if away {
        return match urgency {
            Urgency::High | Urgency::Critical => {
                let c = if usable(Channel::Voice, notice, person, urgency) {
                    Channel::Voice
                } else {
                    phone_channel(notice, person).unwrap_or(Channel::Desktop)
                };
                Plan {
                    channels: fresh(c),
                    hold: Hold::No,
                    escalate,
                    why: "you're away and this needs you".into(),
                }
            }
            Urgency::Normal => {
                Plan { hold: Hold::Batch, why: "you're away: batched".into(), ..Plan::default() }
            }
            Urgency::Low => Plan {
                hold: Hold::Brief,
                why: "you're away: kept for your return".into(),
                ..Plan::default()
            },
        };
    }

    if !legacy.is_empty() || notice.legacy {
        // What went to the desktop goes to their phone as well while they are
        // away from the desk and not in the app on the phone itself: turning
        // a phone's notifications on is asking for that. Not what is only
        // good to know, nor in quiet hours unless it must reach them -- or
        // the app can take it quietly, without a sound -- nor
        // when it reached them some other way already -- said in a voice
        // session, rung, emailed. (Feedback on their own action and a muted
        // source never get this far.)
        let told_otherwise = person.voice_open
            || legacy.iter().any(|c| matches!(c, Channel::Call | Channel::Voice | Channel::Email));
        if legacy.contains(&Channel::Desktop)
            && !legacy.contains(&Channel::Push)
            && (person.phone || person.app)
            && !person.at_desk
            && !person.on_phone
            && urgency >= Urgency::Normal
            && !(person.quiet && !person.app && urgency < Urgency::Critical)
            && !told_otherwise
        {
            return Plan {
                channels: vec![Channel::Push],
                hold: Hold::No,
                escalate,
                why: "on the desktop as before, and on your phone: you're away from the desk"
                    .into(),
            };
        }
        return Plan { why: "delivered as before".into(), ..Plan::default() };
    }

    if urgency == Urgency::Low {
        return Plan {
            hold: Hold::Brief,
            why: "good to know: kept for the brief".into(),
            ..Plan::default()
        };
    }
    let c = preferred.unwrap_or_else(|| choose(notice, person, away, urgency));
    let limited = settings.limit_per_hour > 0 && interruptions >= settings.limit_per_hour;
    if limited && urgency < Urgency::High && c.interrupts() {
        return Plan {
            hold: Hold::Batch,
            why: "over your hourly limit: batched".into(),
            ..Plan::default()
        };
    }
    let why = if preferred.is_none() && person.quiet && person.voice_open && c != Channel::Voice {
        "quiet hours: not said aloud"
    } else if preferred.is_some() {
        "where you chose for this source"
    } else {
        "the best place to reach you now"
    };
    Plan { channels: vec![c], hold: Hold::No, escalate, why: why.into() }
}

/// The next channel to try for a must-reach notice that has gone
/// [`ESCALATE_AFTER`] unanswered on the ones it already used: the desktop,
/// then a notification on their phone, then email when no app is reached or a
/// push has failed for this notice, then a call when calls are allowed. A
/// channel that did not take it is tried again, up to [`ESCALATION_TRIES`]
/// times in all, and then passed over: a call nobody picks up is not rung
/// forever. `None` when there is nowhere further to go.
pub fn next_escalation(notice: &Notice, person: &PersonNow) -> Option<Channel> {
    let took = |c: Channel| notice.deliveries.iter().any(|d| d.channel == c && d.ok);
    let failed = |c: Channel| notice.deliveries.iter().filter(|d| d.channel == c && !d.ok).count();
    let email_is_a_rung = !person.app || failed(Channel::Push) > 0;
    [Channel::Desktop, Channel::Push, Channel::Email, Channel::Call]
        .into_iter()
        .filter(|c| *c != Channel::Email || email_is_a_rung)
        .find(|c| {
            !took(*c) && failed(*c) < ESCALATION_TRIES && person.can_use(*c) && c.carries(notice)
        })
}

#[cfg(test)]
mod tests {
    use super::super::tests::asking;
    use super::super::tests::at;
    use super::super::tests::away_settings;
    use super::super::tests::in_kolkata;
    use super::super::tests::kolkata;
    use super::super::tests::mins;
    use super::super::tests::notice;
    use super::super::tests::now;
    use super::super::tests::nowhere;
    use super::super::tests::phone_ready;
    use super::super::tests::pref;
    use super::super::tests::request;
    use super::super::tests::settings_with;
    use super::super::tests::with;
    use super::*;
    use crate::agent::AgentSettings;
    use Channel::{Call, Desktop, Email, Panel, Push, Thread, Voice};
    use Urgency::{Critical, High, Low, Normal};

    #[test]
    fn a_legacy_notice_with_nothing_asked_for_gets_nothing_more() {
        let n = Notice::new("mail", "Sam", "Lunch?", Urgency::Normal, now());
        let p = plan(
            &n,
            &[Channel::Desktop],
            &PersonNow::nowhere(now()),
            &NoticeSettings::default(),
            0,
        );
        assert!(p.channels.is_empty());
        assert_eq!(p.hold, Hold::No);
    }

    #[test]
    fn a_standing_request_for_voice_adds_voice_while_a_session_is_open() {
        let mut settings = NoticeSettings::default();
        settings.add(StandingRequest::new(
            "helpers",
            "",
            Some(Channel::Voice),
            None,
            Until::VoiceEnds,
            "keep me posted by voice",
            now(),
        ));
        let mut person = PersonNow::nowhere(now());
        person.voice_open = true;
        let n = Notice::new(
            "helpers",
            "Paseo · brave chipmunk",
            "Finished saved filters.",
            Urgency::Normal,
            now(),
        );
        let p = plan(&n, &[], &person, &settings, 0);
        assert_eq!(p.channels, vec![Channel::Voice]);
    }

    #[test]
    fn the_day_ends_when_quiet_hours_start() {
        let s = in_kolkata(Some(("23:00", "06:30")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T15:00")), Some(kolkata("2026-12-03T23:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T22:59")), Some(kolkata("2026-12-03T23:00")));
    }

    #[test]
    fn a_request_made_inside_the_night_ends_at_the_next_one() {
        let s = in_kolkata(Some(("23:00", "06:30")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T23:00")), Some(kolkata("2026-12-04T23:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T23:30")), Some(kolkata("2026-12-04T23:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-04T03:00")), Some(kolkata("2026-12-04T23:00")));
        // Once the night is over, the day that began ends tonight.
        assert_eq!(end_of_day(&s, kolkata("2026-12-04T06:30")), Some(kolkata("2026-12-04T23:00")));
    }

    #[test]
    fn with_quiet_hours_off_the_day_ends_at_ten() {
        let s = in_kolkata(None);
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T10:00")), Some(kolkata("2026-12-03T22:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T21:59")), Some(kolkata("2026-12-03T22:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T22:00")), Some(kolkata("2026-12-04T22:00")));
        // Quiet hours that start as they end are no night at all.
        let none = in_kolkata(Some(("08:00", "08:00")));
        assert_eq!(
            end_of_day(&none, kolkata("2026-12-03T10:00")),
            Some(kolkata("2026-12-03T22:00"))
        );
        // Nor are ones that cannot be read.
        let unreadable = in_kolkata(Some(("late", "early")));
        assert_eq!(
            end_of_day(&unreadable, kolkata("2026-12-03T10:00")),
            Some(kolkata("2026-12-03T22:00"))
        );
    }

    #[test]
    fn a_night_that_starts_after_midnight_ends_the_day_after_midnight() {
        let s = in_kolkata(Some(("01:00", "06:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-03T12:00")), Some(kolkata("2026-12-04T01:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-04T00:30")), Some(kolkata("2026-12-04T01:00")));
        assert_eq!(end_of_day(&s, kolkata("2026-12-04T02:00")), Some(kolkata("2026-12-05T01:00")));
    }

    #[test]
    fn the_day_is_reckoned_in_the_persons_zone() {
        let s = AgentSettings {
            timezone: Some("America/Los_Angeles".into()),
            ..AgentSettings::default()
        };
        // 15:00 UTC is 07:00 in Los Angeles; its 22:00 is 06:00 UTC the next day.
        assert_eq!(end_of_day(&s, now()), Some(at("2026-12-04T06:00:00Z")));
        assert_eq!(tonight(&s, now()), Some(at("2026-12-04T06:00:00Z")));
    }

    #[test]
    fn tonight_is_the_night_they_are_in_or_else_the_next() {
        let s = in_kolkata(Some(("23:00", "06:30")));
        assert_eq!(tonight(&s, kolkata("2026-12-03T15:00")), Some(kolkata("2026-12-03T23:00")));
        assert_eq!(tonight(&s, kolkata("2026-12-03T23:30")), Some(kolkata("2026-12-03T23:00")));
        assert_eq!(tonight(&s, kolkata("2026-12-04T03:00")), Some(kolkata("2026-12-03T23:00")));
        assert_eq!(tonight(&s, kolkata("2026-12-04T07:00")), Some(kolkata("2026-12-04T23:00")));
    }

    #[test]
    fn an_end_of_day_request_ends_at_its_own_moment() {
        let mut r =
            StandingRequest::new("helpers", "", Some(Voice), None, Until::EndOfDay, "", now());
        r.ends_at = Some(now() + mins(420));
        // What the person's day looks like now does not move it.
        let mut person = with(|p| p.end_of_day = Some(now() + mins(60)));
        person.now = now() + mins(61);
        assert_eq!(request_ends(&r, &person, true, false), None);
        person.now = now() + mins(420);
        assert_eq!(request_ends(&r, &person, true, false), Some("your day ended"));
    }

    #[test]
    fn an_end_of_day_request_saved_without_its_moment_ends_with_the_persons_day() {
        let r = StandingRequest::new("helpers", "", None, None, Until::EndOfDay, "", now());
        let mut person = nowhere();
        assert_eq!(request_ends(&r, &person, false, false), None, "no end of day known");
        person.end_of_day = Some(now() + mins(60));
        assert_eq!(request_ends(&r, &person, false, false), None);
        person.now = now() + mins(60);
        assert_eq!(request_ends(&r, &person, false, false), Some("your day ended"));
        // One made inside tonight's night waits for tomorrow's.
        let late =
            StandingRequest::new("helpers", "", None, None, Until::EndOfDay, "", now() + mins(90));
        person.now = now() + mins(120);
        assert_eq!(request_ends(&late, &person, false, false), None);
    }

    #[test]
    fn requests_end_when_their_condition_comes() {
        let made = |until| StandingRequest::new("helpers", "", None, None, until, "", now());
        let mut person = nowhere();
        assert_eq!(request_ends(&made(Until::Stop), &person, true, true), None);
        // Voice mode: ends when the session closes, or at once if none was open.
        person.voice_open = true;
        assert_eq!(request_ends(&made(Until::VoiceEnds), &person, true, false), None);
        assert_eq!(
            request_ends(&made(Until::VoiceEnds), &person, false, false),
            Some("voice mode ended")
        );
        person.voice_open = false;
        assert_eq!(
            request_ends(&made(Until::VoiceEnds), &person, true, false),
            Some("voice mode ended")
        );
        // Back at the desk: only after being away from it.
        person.at_desk = true;
        assert_eq!(request_ends(&made(Until::BackAtDesk), &person, false, false), None);
        assert_eq!(
            request_ends(&made(Until::BackAtDesk), &person, false, true),
            Some("you're back at your desk")
        );
        // A time.
        let at_four = made(Until::At { at: now() + mins(60) });
        assert_eq!(request_ends(&at_four, &person, false, false), None);
        person.now = now() + mins(60);
        assert_eq!(request_ends(&at_four, &person, false, false), Some("its time came"));
        // One already ended does not end again.
        let mut ended = made(Until::At { at: now() });
        ended.end("you asked me to stop", now());
        assert_eq!(request_ends(&ended, &person, false, false), None);
    }

    // ── Which request ──

    #[test]
    fn the_more_specific_request_wins_then_the_newest() {
        let everything = request("*", "", Some(Voice), now() + mins(3));
        let helpers = request("helpers", "", Some(Push), now() + mins(1));
        let chipmunk = request("helpers", "brave chipmunk", Some(Call), now());
        let s = settings_with(vec![everything.clone(), helpers.clone(), chipmunk.clone()]);
        let id =
            |source: &str, about: &str| matching_request(&s, source, about).map(|r| r.id.clone());
        assert_eq!(id("helpers", "brave chipmunk"), Some(chipmunk.id.clone()));
        assert_eq!(id("helpers", "sordid pony"), Some(helpers.id.clone()));
        assert_eq!(id("mail", "Sam"), Some(everything.id.clone()));
        // Alike: the newest.
        let newer = request("helpers", "", Some(Voice), now() + mins(2));
        let s = settings_with(vec![helpers.clone(), newer.clone()]);
        assert_eq!(
            matching_request(&s, "helpers", "").map(|r| r.id.clone()),
            Some(newer.id.clone())
        );
        // An ended one never matches.
        let mut ended = newer;
        ended.end("you asked me to stop", now());
        let s = settings_with(vec![helpers.clone(), ended]);
        assert_eq!(matching_request(&s, "helpers", "").map(|r| r.id.clone()), Some(helpers.id));
    }

    #[test]
    fn a_requests_about_is_matched_as_whole_words() {
        let s = settings_with(vec![request("helpers", "Pony", Some(Voice), now())]);
        assert!(matching_request(&s, "helpers", "sordid pony").is_some());
        assert!(matching_request(&s, "helpers", "Sordid-Pony!").is_some());
        assert!(matching_request(&s, "helpers", "ponytail").is_none());
        assert!(matching_request(&s, "helpers", "").is_none());
        assert!(matching_request(&s, "mail", "pony").is_none());
        // An about of nothing but punctuation is no about at all.
        let s = settings_with(vec![request("helpers", "?!", Some(Voice), now())]);
        assert!(matching_request(&s, "helpers", "anything").is_some());
    }

    #[test]
    fn a_request_for_one_source_beats_one_for_every_source_about_the_same() {
        let everything = request("*", "Sam", Some(Voice), now() + mins(1));
        let mail = request("mail", "Sam", Some(Push), now());
        let s = settings_with(vec![everything, mail.clone()]);
        assert_eq!(matching_request(&s, "mail", "Sam Jones").map(|r| r.id.clone()), Some(mail.id));
    }

    // ── Where it goes ──

    #[test]
    fn a_channel_can_be_used_only_when_it_is_there() {
        let p = nowhere();
        assert!(!p.can_use(Voice) && !p.can_use(Push) && !p.can_use(Call) && !p.can_use(Email));
        for c in [Desktop, Thread, Channel::Brief] {
            assert!(p.can_use(c), "{c:?}");
        }
        assert!(!p.can_use(Panel), "no panel to put a card on");
        assert!(with(|p| p.panel = true).can_use(Panel));
        assert!(
            with(|p| p.email = true).can_use(Email),
            "a chosen mail account lets notices go by mail"
        );
        assert!(!with(|p| p.panel = true).can_use(Email), "no mail account chosen");
        assert!(
            with(|p| {
                p.phone = true;
                p.calls_allowed = true;
            })
            .can_use(Call)
        );
        assert!(
            with(|p| {
                p.app = true;
                p.calls_allowed = true;
            })
            .can_use(Call)
        );
        let quiet = with(|p| {
            p.phone = true;
            p.calls_allowed = true;
            p.quiet = true;
        });
        assert!(!quiet.can_use(Call), "never a call in quiet hours");
        assert!(!with(|p| p.calls_allowed = true).can_use(Call), "a call needs a phone to ring");
    }

    #[test]
    fn the_router_picks_voice_then_the_desk_then_the_phone_then_the_desktop() {
        let news = notice("helpers", Normal);
        let ask = asking("helpers", Normal);
        let everywhere = with(|p| {
            p.voice_open = true;
            p.at_desk = true;
            p.phone = true;
        });
        assert_eq!(auto_channel(&news, &everywhere, false), Voice);
        let desk = with(|p| {
            p.at_desk = true;
            p.panel = true;
            p.phone = true;
        });
        assert_eq!(auto_channel(&news, &desk, false), Desktop);
        assert_eq!(auto_channel(&ask, &desk, false), Panel);
        assert_eq!(auto_channel(&news, &desk, true), Push, "away: not the desk");
        let quiet = with(|p| {
            p.voice_open = true;
            p.quiet = true;
            p.phone = true;
        });
        assert_eq!(auto_channel(&news, &quiet, false), Push);
        assert_eq!(auto_channel(&news, &nowhere(), false), Desktop);
        assert_eq!(auto_channel(&ask, &with(|p| p.panel = true), false), Panel);
    }

    #[test]
    fn feedback_on_the_persons_own_action_gets_nothing_whatever_was_asked() {
        let s = settings_with(vec![request("*", "", Some(Voice), now())]);
        let p = plan(&notice("app", High), &[], &with(|p| p.voice_open = true), &s, 0);
        assert_eq!(p, Plan { why: "feedback on your own action".into(), ..Plan::default() });
    }

    #[test]
    fn a_muted_source_gets_nothing_more_unless_a_request_asks_for_it() {
        let muted =
            SourcePref { source: "helpers".into(), urgency: None, channel: None, muted: true };
        let mut s = settings_with(Vec::new());
        s.prefs.push(muted.clone());
        let p = plan(&notice("helpers", Critical), &[], &with(|p| p.voice_open = true), &s, 0);
        assert_eq!(p, Plan { why: "you muted this source".into(), ..Plan::default() });

        let mut s = settings_with(vec![request("helpers", "", Some(Voice), now())]);
        s.prefs.push(muted);
        let p = plan(&notice("helpers", Critical), &[], &with(|p| p.voice_open = true), &s, 0);
        assert_eq!(p.channels, vec![Voice], "the explicit request wins: {p:?}");
    }

    #[test]
    fn a_request_for_every_source_does_not_unmute_a_muted_one() {
        let muted =
            SourcePref { source: "helpers".into(), urgency: None, channel: None, muted: true };
        let voice = with(|p| p.voice_open = true);
        let mut s = settings_with(vec![request("*", "", Some(Voice), now())]);
        s.prefs.push(muted.clone());
        let p = plan(&notice("helpers", Critical), &[], &voice, &s, 0);
        assert_eq!(p, Plan { why: "you muted this source".into(), ..Plan::default() });
        // Nor one for every source about this very thing.
        let mut s = settings_with(vec![request("*", "brave chipmunk", Some(Voice), now())]);
        s.prefs.push(muted.clone());
        let chipmunk = notice("helpers", Normal).with_about("brave chipmunk");
        assert!(plan(&chipmunk, &[], &voice, &s, 0).channels.is_empty());
        // A request naming the source still does, even beside a more
        // specific one for every source, which is passed over.
        let mut s = settings_with(vec![
            request("*", "brave chipmunk", Some(Voice), now() + mins(1)),
            request("helpers", "", Some(Push), now()),
        ]);
        s.prefs.push(muted);
        let person = with(|p| {
            p.voice_open = true;
            p.phone = true;
        });
        assert_eq!(plan(&chipmunk, &[], &person, &s, 0).channels, vec![Push]);
        // The other sources still hear the request for every source.
        assert_eq!(plan(&notice("mail", Normal), &[], &person, &s, 0).channels, vec![Voice]);
    }

    #[test]
    fn only_a_request_naming_the_source_is_matched_as_named() {
        let everything = request("*", "", Some(Voice), now() + mins(1));
        let helpers = request("helpers", "", Some(Push), now());
        let s = settings_with(vec![everything.clone(), helpers.clone()]);
        assert_eq!(
            matching_named_request(&s, "helpers", "").map(|r| r.id.clone()),
            Some(helpers.id)
        );
        assert_eq!(matching_named_request(&s, "mail", "").map(|r| r.id.clone()), None);
        assert_eq!(matching_request(&s, "mail", "").map(|r| r.id.clone()), Some(everything.id));
    }

    #[test]
    fn a_standing_request_adds_nothing_its_legacy_path_already_did() {
        let s = settings_with(vec![request("jobs", "", Some(Push), now())]);
        let p = plan(&notice("jobs", Normal), &[Push], &phone_ready(), &s, 0);
        assert!(p.channels.is_empty());
        assert_eq!(p.hold, Hold::No);
        let p = plan(&notice("jobs", Normal), &[Desktop], &phone_ready(), &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert!(p.why.starts_with("you asked for"));
    }

    #[test]
    fn a_requested_channel_that_cannot_reach_them_falls_back_to_the_routers_pick() {
        let mut s = settings_with(vec![request("helpers", "", Some(Voice), now())]);
        let n = notice("helpers", Normal);
        assert_eq!(plan(&n, &[], &with(|p| p.at_desk = true), &s, 0).channels, vec![Desktop]);
        assert_eq!(plan(&n, &[], &phone_ready(), &s, 0).channels, vec![Push]);
        let p = plan(&n, &[], &nowhere(), &s, 0);
        assert_eq!(p.channels, vec![Desktop]);
        assert!(p.why.ends_with("voice can't reach you now"), "{}", p.why);
        let ask = asking("helpers", Normal);
        let desk = with(|p| {
            p.at_desk = true;
            p.panel = true;
        });
        assert_eq!(plan(&ask, &[], &desk, &s, 0).channels, vec![Panel]);
        // ...or to the channel chosen for the source, when that can.
        s.prefs.push(pref("helpers", None, Some(Push)));
        let desk_and_phone = with(|p| {
            p.at_desk = true;
            p.phone = true;
        });
        assert_eq!(plan(&n, &[], &desk_and_phone, &s, 0).channels, vec![Push]);
    }

    #[test]
    fn a_request_without_a_channel_uses_the_sources_chosen_one() {
        let mut s = settings_with(vec![request("helpers", "", None, now())]);
        s.prefs.push(pref("helpers", None, Some(Push)));
        let person = with(|p| {
            p.at_desk = true;
            p.phone = true;
        });
        assert_eq!(plan(&notice("helpers", Normal), &[], &person, &s, 0).channels, vec![Push]);
        // With none chosen either, the router's own pick.
        let s = settings_with(vec![request("helpers", "", None, now())]);
        assert_eq!(plan(&notice("helpers", Normal), &[], &person, &s, 0).channels, vec![Desktop]);
    }

    #[test]
    fn with_no_panel_a_notice_with_answers_goes_to_the_desktop_or_the_phone() {
        let ask = asking("helpers", High);
        let s = NoticeSettings::default();
        assert_eq!(auto_channel(&ask, &nowhere(), false), Desktop);
        assert_eq!(plan(&ask, &[], &nowhere(), &s, 0).channels, vec![Desktop]);
        assert_eq!(plan(&ask, &[], &phone_ready(), &s, 0).channels, vec![Push]);
        // At a desk with no panel (the service never says so: at the desk
        // means a desk is there to ask), still not a card nobody can show.
        assert_eq!(auto_channel(&ask, &with(|p| p.at_desk = true), false), Desktop);
        // With one, the card.
        let desk = with(|p| {
            p.at_desk = true;
            p.panel = true;
        });
        assert_eq!(plan(&ask, &[], &desk, &s, 0).channels, vec![Panel]);
    }

    #[test]
    fn a_requested_panel_or_email_that_cannot_carry_the_notice_falls_back_to_the_routers_pick() {
        let desk = with(|p| {
            p.at_desk = true;
            p.panel = true;
        });
        let news = notice("helpers", Normal);
        let ask = asking("helpers", Normal);
        // The panel for news: a card with nothing to press is not made.
        let s = settings_with(vec![request("helpers", "", Some(Panel), now())]);
        let p = plan(&news, &[], &desk, &s, 0);
        assert_eq!(p.channels, vec![Desktop]);
        assert!(p.why.ends_with("panel can't carry this one"), "{}", p.why);
        assert_eq!(plan(&news, &[], &phone_ready(), &s, 0).channels, vec![Push]);
        // ...but a question goes on it, when there is a panel.
        assert_eq!(plan(&ask, &[], &desk, &s, 0).channels, vec![Panel]);
        let p = plan(&ask, &[], &phone_ready(), &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert!(p.why.ends_with("panel can't reach you now"), "{}", p.why);
        // Email needs a chosen mail account; without one a push stands in
        // when the phone can take it, else the desktop.
        let s = settings_with(vec![request("helpers", "", Some(Email), now())]);
        assert_eq!(plan(&news, &[], &phone_ready(), &s, 0).channels, vec![Push]);
        assert_eq!(plan(&news, &[], &with(|p| p.email = true), &s, 0).channels, vec![Email]);
        assert_eq!(plan(&news, &[], &nowhere(), &s, 0).channels, vec![Desktop]);
        // The same for a source's chosen channel.
        let mut s = NoticeSettings::default();
        s.prefs.push(pref("helpers", None, Some(Panel)));
        let p = plan(&news, &[], &phone_ready(), &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert_eq!(p.why, "the best place to reach you now");
        assert_eq!(plan(&ask, &[], &with(|p| p.panel = true), &s, 0).channels, vec![Panel]);
        s.prefs[0].channel = Some(Email);
        assert_eq!(plan(&news, &[], &with(|p| p.email = true), &s, 0).channels, vec![Email]);
        assert_eq!(plan(&news, &[], &nowhere(), &s, 0).channels, vec![Desktop]);
        // Away, with a request for the panel, a notice that needs them is
        // not left on a card nobody can show.
        let mut s = away_settings();
        s.add(request("helpers", "", Some(Panel), now()));
        assert_eq!(plan(&asking("helpers", High), &[], &phone_ready(), &s, 0).channels, vec![Push]);
    }

    #[test]
    fn quiet_hours_keep_voice_for_what_is_critical() {
        let s = settings_with(vec![request("helpers", "", Some(Voice), now())]);
        let quiet = with(|p| {
            p.voice_open = true;
            p.quiet = true;
            p.phone = true;
        });
        for urgency in [Low, Normal, High] {
            let p = plan(&notice("helpers", urgency), &[], &quiet, &s, 0);
            assert_eq!(p.channels, vec![Push], "{urgency:?} is not said aloud: to the phone");
            assert_eq!(p.hold, Hold::No);
        }
        let p = plan(&notice("helpers", Critical), &[], &quiet, &s, 0);
        assert_eq!(p.channels, vec![Voice], "critical is still said");
        assert!(p.escalate);
    }

    #[test]
    fn a_request_for_every_source_covers_each_one() {
        let s = settings_with(vec![request("*", "", Some(Push), now())]);
        for source in ["mail", "calendar", "helpers", "other"] {
            let p = plan(&notice(source, Normal), &[Desktop], &phone_ready(), &s, 0);
            assert_eq!(p.channels, vec![Push], "{source}");
        }
    }

    #[test]
    fn the_most_specific_request_decides_the_channel() {
        let s = settings_with(vec![
            request("*", "", Some(Desktop), now() + mins(2)),
            request("helpers", "", Some(Push), now() + mins(1)),
            request("helpers", "brave chipmunk", Some(Voice), now()),
        ]);
        let person = with(|p| {
            p.voice_open = true;
            p.phone = true;
        });
        let chipmunk = notice("helpers", Normal).with_about("brave chipmunk");
        assert_eq!(plan(&chipmunk, &[], &person, &s, 0).channels, vec![Voice]);
        let pony = notice("helpers", Normal).with_about("sordid pony");
        assert_eq!(plan(&pony, &[], &person, &s, 0).channels, vec![Push]);
        assert_eq!(plan(&notice("mail", Normal), &[], &person, &s, 0).channels, vec![Desktop]);
    }

    #[test]
    fn a_requests_urgency_beats_the_sources_and_the_notices_own() {
        let mut r = request("helpers", "", Some(Push), now());
        r.urgency = Some(Critical);
        let mut s = settings_with(vec![r]);
        s.prefs.push(pref("helpers", Some(Low), None));
        assert!(plan(&notice("helpers", Normal), &[], &phone_ready(), &s, 0).escalate);
    }

    #[test]
    fn away_sends_what_needs_them_to_voice_then_phone_then_desktop() {
        let s = away_settings();
        let voice_and_phone = with(|p| {
            p.voice_open = true;
            p.phone = true;
        });
        for urgency in [High, Critical] {
            let n = notice("calendar", urgency);
            assert_eq!(plan(&n, &[Desktop], &voice_and_phone, &s, 0).channels, vec![Voice]);
            assert_eq!(plan(&n, &[Desktop], &phone_ready(), &s, 0).channels, vec![Push]);
            assert_eq!(plan(&n, &[], &nowhere(), &s, 0).channels, vec![Desktop]);
            assert!(
                plan(&n, &[Desktop], &nowhere(), &s, 0).channels.is_empty(),
                "the desktop had it"
            );
            assert_eq!(plan(&n, &[], &nowhere(), &s, 0).escalate, urgency == Critical);
        }
        // In quiet hours only what is critical is said aloud.
        let quiet = with(|p| {
            p.voice_open = true;
            p.phone = true;
            p.quiet = true;
        });
        assert_eq!(plan(&notice("calendar", High), &[], &quiet, &s, 0).channels, vec![Push]);
        assert_eq!(plan(&notice("health", Critical), &[], &quiet, &s, 0).channels, vec![Voice]);
    }

    #[test]
    fn away_batches_news_and_keeps_the_rest_for_their_return() {
        let mut s = away_settings();
        let p = plan(&notice("mail", Normal), &[Desktop], &phone_ready(), &s, 0);
        assert_eq!((p.channels.is_empty(), p.hold), (true, Hold::Batch));
        let p = plan(&notice("feed", Low), &[Desktop], &phone_ready(), &s, 0);
        assert_eq!((p.channels.is_empty(), p.hold), (true, Hold::Brief));
        // Away that has run out is not away: the plan is the one without it
        // (here the desktop's notice mirrored to the phone).
        s.away.as_mut().unwrap().until = Some(now());
        let n = notice("mail", Normal);
        let p = plan(&n, &[Desktop], &phone_ready(), &s, 0);
        assert_eq!(p, plan(&n, &[Desktop], &phone_ready(), &NoticeSettings::default(), 0));
        assert_eq!((p.channels, p.hold), (vec![Push], Hold::No));
    }

    #[test]
    fn a_standing_request_beats_being_away() {
        let mut s = away_settings();
        s.add(request("mail", "", Some(Push), now()));
        let p = plan(&notice("mail", Normal), &[Desktop], &phone_ready(), &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert_eq!(p.hold, Hold::No);
    }

    #[test]
    fn the_sources_chosen_urgency_counts_while_away() {
        let mut s = away_settings();
        s.prefs.push(pref("mail", Some(High), None));
        assert_eq!(
            plan(&notice("mail", Normal), &[Desktop], &phone_ready(), &s, 0).channels,
            vec![Push]
        );
        s.prefs[0].urgency = Some(Low);
        assert_eq!(
            plan(&notice("mail", Normal), &[Desktop], &phone_ready(), &s, 0).hold,
            Hold::Brief
        );
    }

    #[test]
    fn a_legacy_notice_stays_as_it_was_whatever_the_source_prefers() {
        let mut s = NoticeSettings::default();
        s.prefs.push(pref("mail", Some(Critical), Some(Voice)));
        let everywhere = with(|p| {
            p.voice_open = true;
            p.phone = true;
            p.at_desk = true;
        });
        let p = plan(&notice("mail", Normal), &[Desktop], &everywhere, &s, 0);
        assert_eq!(p, Plan { why: "delivered as before".into(), ..Plan::default() });
        // Marked legacy with no channel named is the same.
        let mut n = notice("calendar", Critical);
        n.legacy = true;
        let p = plan(&n, &[], &everywhere, &NoticeSettings::default(), 0);
        assert!(p.channels.is_empty() && !p.escalate);
    }

    #[test]
    fn a_legacy_notice_escalates_only_when_the_person_made_it_critical() {
        // A medication reminder is critical by its source's default.
        let dose = || {
            let mut n = notice("health", Critical).with_key("dose:med-1:1764774000");
            n.legacy = true;
            n
        };
        // Away: sent to the phone as something that needs them, but not
        // escalated to a call on the source's default alone.
        let s = away_settings();
        let p = plan(&dose(), &[Desktop], &phone_ready(), &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert!(!p.escalate, "{p:?}");
        // Nor under a standing request that leaves its urgency alone.
        let asked = settings_with(vec![request("health", "", Some(Push), now())]);
        let p = plan(&dose(), &[Desktop], &phone_ready(), &asked, 0);
        assert_eq!(p.channels, vec![Push]);
        assert!(!p.escalate, "{p:?}");
        // The person's own choice of critical does.
        let mut s = away_settings();
        s.prefs.push(pref("health", Some(Critical), None));
        assert!(plan(&dose(), &[Desktop], &phone_ready(), &s, 0).escalate);
        let mut r = request("health", "", Some(Push), now());
        r.urgency = Some(Critical);
        assert!(plan(&dose(), &[Desktop], &phone_ready(), &settings_with(vec![r]), 0).escalate);
        // A request that lowers it beats the source's choice.
        let mut r = request("health", "", Some(Push), now());
        r.urgency = Some(High);
        let mut s = settings_with(vec![r]);
        s.prefs.push(pref("health", Some(Critical), None));
        assert!(!plan(&dose(), &[Desktop], &phone_ready(), &s, 0).escalate);
        // Delivered by today's path with only the channels said is the same.
        let fresh = notice("health", Critical);
        assert!(!plan(&fresh, &[Desktop], &phone_ready(), &away_settings(), 0).escalate);
        // A new source's own critical notice still escalates.
        assert!(plan(&fresh, &[], &phone_ready(), &away_settings(), 0).escalate);
    }

    #[test]
    fn a_new_sources_low_notice_waits_for_the_brief() {
        let p = plan(
            &notice("helpers", Low),
            &[],
            &with(|p| p.voice_open = true),
            &NoticeSettings::default(),
            0,
        );
        assert_eq!((p.channels.is_empty(), p.hold), (true, Hold::Brief));
    }

    #[test]
    fn a_new_sources_notice_goes_where_the_router_picks() {
        let s = NoticeSettings::default();
        let n = notice("helpers", Normal);
        let voice_at_desk = with(|p| {
            p.voice_open = true;
            p.at_desk = true;
        });
        assert_eq!(plan(&n, &[], &voice_at_desk, &s, 0).channels, vec![Voice]);
        assert_eq!(plan(&n, &[], &with(|p| p.at_desk = true), &s, 0).channels, vec![Desktop]);
        assert_eq!(plan(&n, &[], &phone_ready(), &s, 0).channels, vec![Push]);
        let p = plan(&n, &[], &nowhere(), &s, 0);
        assert_eq!(p.channels, vec![Desktop]);
        assert!(!p.escalate);
        assert_eq!(p.why, "the best place to reach you now");
    }

    #[test]
    fn a_new_sources_notice_goes_to_the_phone_or_the_desk_in_quiet_hours() {
        let s = NoticeSettings::default();
        let n = notice("helpers", High);
        let quiet_phone = with(|p| {
            p.voice_open = true;
            p.quiet = true;
            p.phone = true;
        });
        let p = plan(&n, &[], &quiet_phone, &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert_eq!(p.why, "quiet hours: not said aloud");
        let quiet_alone = with(|p| {
            p.voice_open = true;
            p.quiet = true;
        });
        assert_eq!(plan(&n, &[], &quiet_alone, &s, 0).channels, vec![Desktop]);
        let quiet_at_desk = with(|p| {
            p.voice_open = true;
            p.quiet = true;
            p.at_desk = true;
            p.phone = true;
        });
        assert_eq!(
            plan(&n, &[], &quiet_at_desk, &s, 0).channels,
            vec![Desktop],
            "at the desk, the desk"
        );
        let p = plan(&notice("helpers", Critical), &[], &quiet_alone, &s, 0);
        assert_eq!(p.channels, vec![Voice]);
        assert!(p.escalate);
    }

    #[test]
    fn over_the_hourly_limit_what_would_interrupt_is_batched() {
        let s = NoticeSettings::default();
        let limit = s.limit_per_hour;
        let n = notice("helpers", Normal);
        let p = plan(&n, &[], &phone_ready(), &s, limit);
        assert_eq!((p.channels.is_empty(), p.hold), (true, Hold::Batch));
        assert_eq!(plan(&n, &[], &phone_ready(), &s, limit - 1).channels, vec![Push]);
        // The desktop does not interrupt, so it is not held back.
        assert_eq!(plan(&n, &[], &nowhere(), &s, limit).channels, vec![Desktop]);
        // The panel does.
        let ask = asking("helpers", Normal);
        let desk = with(|p| {
            p.at_desk = true;
            p.panel = true;
        });
        assert_eq!(plan(&ask, &[], &desk, &s, limit).hold, Hold::Batch);
        // What needs them is never held back.
        assert_eq!(
            plan(&notice("helpers", High), &[], &phone_ready(), &s, limit).channels,
            vec![Push]
        );
        // A limit of zero is none.
        let unlimited = NoticeSettings { limit_per_hour: 0, ..NoticeSettings::default() };
        assert_eq!(plan(&n, &[], &phone_ready(), &unlimited, 1000).channels, vec![Push]);
        // Nor does it apply to what the person asked for.
        let asked = settings_with(vec![request("helpers", "", Some(Push), now())]);
        assert_eq!(plan(&n, &[], &phone_ready(), &asked, 1000).channels, vec![Push]);
    }

    #[test]
    fn a_new_source_uses_the_channel_chosen_for_it_when_it_can() {
        let mut s = NoticeSettings::default();
        s.prefs.push(pref("helpers", None, Some(Push)));
        let desk_and_phone = with(|p| {
            p.at_desk = true;
            p.phone = true;
        });
        let p = plan(&notice("helpers", Normal), &[], &desk_and_phone, &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert_eq!(p.why, "where you chose for this source");
        // Not when it cannot reach them.
        assert_eq!(
            plan(&notice("helpers", Normal), &[], &with(|p| p.at_desk = true), &s, 0).channels,
            vec![Desktop]
        );
        // Nor voice in quiet hours.
        s.prefs[0].channel = Some(Voice);
        let quiet = with(|p| {
            p.voice_open = true;
            p.quiet = true;
            p.phone = true;
        });
        assert_eq!(plan(&notice("helpers", Normal), &[], &quiet, &s, 0).channels, vec![Push]);
    }

    #[test]
    fn critical_escalates_wherever_it_went_first() {
        let s = NoticeSettings::default();
        assert!(plan(&notice("helpers", Critical), &[], &nowhere(), &s, 0).escalate);
        assert!(!plan(&notice("helpers", High), &[], &nowhere(), &s, 0).escalate);
        let asked = settings_with(vec![request("helpers", "", Some(Push), now())]);
        assert!(plan(&notice("helpers", Critical), &[], &phone_ready(), &asked, 0).escalate);
        assert!(plan(&notice("helpers", Critical), &[], &nowhere(), &away_settings(), 0).escalate);
    }

    #[test]
    fn a_must_reach_notice_escalates_desktop_then_push_then_email_then_call() {
        let mut n = notice("health", Critical);
        let person = with(|p| {
            p.phone = true;
            p.email = true;
            p.calls_allowed = true;
        });
        assert_eq!(next_escalation(&n, &person), Some(Desktop));
        n.delivered(Desktop, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Push));
        n.delivered(Push, false, "no phone", now());
        assert_eq!(next_escalation(&n, &person), Some(Push), "a failed try is tried again");
        n.delivered(Push, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Email));
        n.delivered(Email, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Call));
        n.delivered(Call, true, "", now());
        assert_eq!(next_escalation(&n, &person), None);
        // Without a phone or a mail account there is nowhere past the desktop.
        let mut n = notice("health", Critical);
        n.delivered(Desktop, true, "", now());
        assert_eq!(next_escalation(&n, &nowhere()), None);
    }

    #[test]
    fn a_phone_with_notifications_comes_after_the_desktop_and_before_email() {
        let mut n = notice("health", Critical);
        let person = with(|p| {
            p.phone = true;
            p.email = true;
            p.calls_allowed = true;
        });
        n.delivered(Desktop, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Push));
        n.delivered(Push, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Email));
        // A phone alone can still be rung.
        let phone_only = with(|p| {
            p.phone = true;
            p.calls_allowed = true;
        });
        let mut n = notice("health", Critical);
        n.delivered(Desktop, true, "", now());
        n.delivered(Push, true, "", now());
        assert_eq!(next_escalation(&n, &phone_only), Some(Call));
    }

    #[test]
    fn the_router_reaches_a_phone_by_its_notifications_when_it_has_them() {
        let news = notice("helpers", Normal);
        let ask = asking("helpers", Normal);
        let phone = with(|p| p.phone = true);
        assert_eq!(auto_channel(&news, &phone, false), Push);
        assert_eq!(auto_channel(&ask, &phone, false), Push, "the app opens on the question");
        let email_only = with(|p| p.email = true);
        assert_eq!(auto_channel(&news, &email_only, false), Email);
        assert_eq!(phone_channel(&news, &email_only), Some(Email));
        assert_eq!(phone_channel(&ask, &email_only), Some(Email));
        let at_desk = with(|p| {
            p.phone = true;
            p.at_desk = true;
        });
        assert_eq!(auto_channel(&news, &at_desk, false), Desktop, "at the desk: the desk");
    }

    #[test]
    fn what_reaches_the_desktop_reaches_the_phone_while_they_are_away_from_the_desk() {
        let s = NoticeSettings::default();
        let n = notice("mail", Normal);
        let phone = with(|p| p.phone = true);
        let p = plan(&n, &[Desktop], &phone, &s, 0);
        assert_eq!(p.channels, vec![Push]);
        assert_eq!(p.hold, Hold::No);
        // At the desk, or with the app open on the phone in their hand, the
        // desktop is the whole of it, as before.
        let at_desk = with(|p| {
            p.phone = true;
            p.at_desk = true;
        });
        assert!(plan(&n, &[Desktop], &at_desk, &s, 0).channels.is_empty());
        let in_hand = with(|p| {
            p.phone = true;
            p.on_phone = true;
        });
        assert!(plan(&n, &[Desktop], &in_hand, &s, 0).channels.is_empty());
        // No phone set up: exactly as before.
        assert_eq!(
            plan(&n, &[Desktop], &nowhere(), &s, 0),
            Plan { why: "delivered as before".into(), ..Plan::default() }
        );
        // Pushed already, it is not pushed twice.
        assert!(plan(&n, &[Desktop, Push], &phone, &s, 0).channels.is_empty());
        // Only good to know: the desktop has it.
        assert!(plan(&notice("mail", Low), &[Desktop], &phone, &s, 0).channels.is_empty());
        // Quiet hours: not unless it must reach them.
        let night = with(|p| {
            p.phone = true;
            p.quiet = true;
        });
        assert!(plan(&n, &[Desktop], &night, &s, 0).channels.is_empty());
        assert_eq!(plan(&notice("mail", Critical), &[Desktop], &night, &s, 0).channels, vec![Push]);
        // Said in a voice session, or pushed already: enough.
        let talking = with(|p| {
            p.phone = true;
            p.voice_open = true;
        });
        assert!(plan(&n, &[Desktop], &talking, &s, 0).channels.is_empty());
        assert!(plan(&n, &[Desktop, Push], &phone, &s, 0).channels.is_empty());
        // A muted source is not pushed either.
        let mut muted = NoticeSettings::default();
        muted.prefs.push(SourcePref {
            source: "mail".into(),
            urgency: None,
            channel: None,
            muted: true,
        });
        assert!(plan(&n, &[Desktop], &phone, &muted, 0).channels.is_empty());
    }

    #[test]
    fn asking_for_the_phone_lands_wherever_the_phone_is_reached() {
        let n = notice("helpers", Normal);
        let push = settings_with(vec![request("helpers", "", Some(Push), now())]);
        assert_eq!(plan(&n, &[], &phone_ready(), &push, 0).channels, vec![Push]);
        assert_eq!(plan(&n, &[], &with(|p| p.app = true), &push, 0).channels, vec![Push]);
        assert_eq!(plan(&n, &[], &with(|p| p.email = true), &push, 0).channels, vec![Email]);
        let email = settings_with(vec![request("helpers", "", Some(Email), now())]);
        assert_eq!(plan(&n, &[], &phone_ready(), &email, 0).channels, vec![Push]);
        assert_eq!(plan(&n, &[], &with(|p| p.email = true), &email, 0).channels, vec![Email]);
    }

    #[test]
    fn the_app_is_the_phone_and_a_push_opens_its_question() {
        let news = notice("helpers", Normal);
        let ask = asking("helpers", Normal);
        let app = with(|p| {
            p.phone = true;
            p.app = true;
        });
        assert_eq!(auto_channel(&news, &app, false), Push);
        assert_eq!(auto_channel(&ask, &app, false), Push, "a tap opens the question");
        assert_eq!(phone_channel(&ask, &app), Some(Push));
        // With a web phone but no app, as before.
        let web = with(|p| p.phone = true);
        assert_eq!(phone_channel(&ask, &web), Some(Push));
        // The app is reached by push even when a mail account is chosen.
        let email = with(|p| {
            p.app = true;
            p.email = true;
        });
        assert_eq!(phone_channel(&ask, &email), Some(Push));
        let push = settings_with(vec![request("helpers", "", Some(Push), now())]);
        assert_eq!(plan(&news, &[], &email, &push, 0).channels, vec![Push]);
    }

    #[test]
    fn with_the_app_the_email_rung_waits_for_a_failed_push() {
        let person = with(|p| {
            p.phone = true;
            p.app = true;
            p.email = true;
            p.calls_allowed = true;
        });
        let mut n = notice("health", Critical);
        n.delivered(Desktop, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Push));
        n.delivered(Push, true, "", now());
        assert_eq!(next_escalation(&n, &person), Some(Call), "not email");
        // A push that failed (all its tries) opens email.
        let mut n = notice("health", Critical);
        n.delivered(Desktop, true, "", now());
        n.delivered(Push, false, "refused", now());
        assert_eq!(next_escalation(&n, &person), Some(Push), "tried again first");
        n.delivered(Push, false, "refused", now());
        n.delivered(Push, false, "refused", now());
        assert_eq!(next_escalation(&n, &person), Some(Email));
    }

    #[test]
    fn a_mail_that_could_not_be_sent_is_never_told_by_email() {
        let email_only = with(|p| p.email = true);
        let failed = notice("mail", High).with_key("mail-send:0193-draft");
        assert!(!Email.carries(&failed));
        assert_eq!(phone_channel(&failed, &email_only), None);
        let mut failed = failed;
        failed.delivered(Desktop, true, "", now());
        assert_eq!(next_escalation(&failed, &email_only), None, "nowhere but the desktop");
        // Anything else still goes by email.
        let other = notice("calendar", High);
        assert_eq!(phone_channel(&other, &email_only), Some(Email));
    }

    #[test]
    fn in_quiet_hours_the_app_still_gets_what_the_desktop_got_but_a_web_phone_does_not() {
        let s = NoticeSettings::default();
        let n = notice("mail", Normal);
        let night_app = with(|p| {
            p.phone = true;
            p.app = true;
            p.quiet = true;
        });
        assert_eq!(plan(&n, &[Desktop], &night_app, &s, 0).channels, vec![Push]);
        assert!(plan(&notice("mail", Low), &[Desktop], &night_app, &s, 0).channels.is_empty());
        let night_web = with(|p| {
            p.phone = true;
            p.quiet = true;
        });
        assert!(plan(&n, &[Desktop], &night_web, &s, 0).channels.is_empty());
    }

    #[test]
    fn a_call_nobody_picks_up_is_not_rung_forever() {
        let person = with(|p| {
            p.phone = true;
            p.calls_allowed = true;
        });
        let mut n = notice("helpers", Critical);
        n.delivered(Desktop, true, "", now());
        n.delivered(Push, true, "", now());
        n.delivered(Call, false, "left on your phone: no answer", now());
        assert_eq!(next_escalation(&n, &person), Some(Call), "rung once more");
        n.delivered(Call, false, "left on your phone: no answer", now() + mins(10));
        assert_eq!(next_escalation(&n, &person), None, "then left alone");
        // A push that would not take it is passed over for a call.
        let mut n = notice("helpers", Critical);
        n.delivered(Desktop, true, "", now());
        for _ in 0..ESCALATION_TRIES {
            n.delivered(Push, false, "the push failed", now());
        }
        assert_eq!(next_escalation(&n, &person), Some(Call));
    }
}
