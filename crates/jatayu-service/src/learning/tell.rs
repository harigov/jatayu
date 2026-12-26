//! Telling the person what changed: in the next brief as a rule, and in one
//! notification when a day has gone by without one. What is said is written by
//! code ([`jatayu_core::learning::told`]), and only once it has been said does
//! it take effect.

use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::brief::{Brief, BriefKind, BriefPart};
use jatayu_core::learning::Learnable;
use jatayu_core::learning::told::{self as words, TITLE, Telling};
use jatayu_core::notice::{Notice, Urgency};
use jiff::{SignedDuration, Timestamp};

use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};

/// How long a change waits for a brief before a notification says it instead.
const WAITS: SignedDuration = SignedDuration::from_hours(24);

/// The page that shows what was learned: Settings, Memory, Learned.
const PAGE: &str = "/?settings=memory&part=learned";

/// What every prompt has to tell.
fn tellings(vault: &Vault) -> Vec<Telling> {
    Learnable::ALL
        .into_iter()
        .filter_map(|prompt| words::telling(&vault.learned(prompt).ok()?))
        .collect()
}

/// Say in `brief` what changed, and answer what it said, for [`told`] once the
/// brief is saved. Not in a podcast, which is not about them.
pub(crate) async fn into_brief(vault: &Arc<Vault>, brief: &mut Brief) -> Vec<Telling> {
    if !matches!(brief.kind, BriefKind::Morning | BriefKind::Evening | BriefKind::Weekly) {
        return Vec::new();
    }
    let vault = vault.clone();
    let tellings = blocking(move || Ok(tellings(&vault))).await.unwrap_or_default();
    if tellings.is_empty() {
        return tellings;
    }
    let body: Vec<String> = tellings
        .iter()
        .flat_map(|t| t.heading.iter().chain(&t.lines))
        .map(|line| format!("- {line}"))
        .collect();
    brief.parts.push(BriefPart::new(None, TITLE, body.join("\n")));
    if !brief.spoken.trim().is_empty() {
        let lines: Vec<&str> = tellings.iter().flat_map(|t| &t.lines).map(String::as_str).collect();
        let things = match lines.len() {
            1 => "one thing".to_string(),
            n => format!("{} things", number(n)),
        };
        brief.spoken = format!(
            "{}\n\nI also changed {things} about how I work: {}",
            brief.spoken.trim_end(),
            lines.join(" ")
        );
    }
    tellings
}

/// A small number as it is said.
fn number(n: usize) -> String {
    const WORDS: [&str; 9] =
        ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    n.checked_sub(2).and_then(|i| WORDS.get(i)).map_or_else(|| n.to_string(), |w| (*w).into())
}

/// The person has been told, so what was waiting takes effect. Told already by
/// another device, or changed since, it does nothing.
pub(crate) async fn told(service: &Arc<Service>, vault: &Arc<Vault>, tellings: &[Telling]) {
    if tellings.is_empty() {
        return;
    }
    let now = service.now();
    let took = blocking({
        let (vault, tellings) = (vault.clone(), tellings.to_vec());
        move || {
            let mut took = Vec::new();
            for telling in &tellings {
                match vault.change_learned(telling.prompt, |l| Ok(l.told(telling, now))) {
                    Ok(true) => took.push(telling.prompt),
                    Ok(false) => {}
                    Err(e) => tracing::warn!(
                        prompt = telling.prompt.as_str(),
                        error = %e,
                        "could not put what was told in force"
                    ),
                }
            }
            Ok(took)
        }
    })
    .await
    .unwrap_or_default();
    if took.is_empty() {
        return;
    }
    service.events().changed(Change::new(Kind::Learned, Op::Updated));
    // Replies written ahead were written without the new lines.
    if took.contains(&Learnable::MailReplies) {
        crate::mail::ai::ready::forget_all(service, vault).await;
    }
}

/// What has waited [`WAITS`] for a brief; nothing at night. Blocking.
fn waited(vault: &Vault, now: Timestamp) -> Vec<Telling> {
    let settings = vault.agent_settings().unwrap_or_default();
    if settings.night().contains(&now.to_zoned(settings.zone())) {
        return Vec::new();
    }
    let long = |at: Timestamp| now.duration_since(at) >= WAITS;
    Learnable::ALL
        .into_iter()
        .filter_map(|prompt| {
            let learned = vault.learned(prompt).ok()?;
            let telling = words::telling(&learned)?;
            let rewrite = telling.made_at.is_some_and(long);
            let left_out =
                telling.left_out && learned.left_out.as_ref().is_some_and(|n| long(n.at));
            (rewrite || left_out).then_some(telling)
        })
        .collect()
}

/// One notification for everything that has waited a day, and then it is in
/// force.
pub(super) async fn overdue(service: &Arc<Service>, vault: &Arc<Vault>, now: Timestamp) {
    let tellings = blocking({
        let vault = vault.clone();
        move || Ok(waited(&vault, now))
    })
    .await
    .unwrap_or_default();
    if tellings.is_empty() {
        return;
    }
    let lines: Vec<&str> = tellings
        .iter()
        .flat_map(|t| t.heading.iter().chain(&t.lines))
        .map(String::as_str)
        .collect();
    // A notification's text is cut short; its detail holds every line.
    let detail: Vec<String> = lines.iter().map(|l| format!("- {l}")).collect();
    let notice = Notice::new("assistant", TITLE, lines.join(" "), Urgency::Normal, now)
        .with_detail(detail.join("\n"))
        .with_key(format!("learned:{}", now.as_millisecond()))
        // It may name a meeting, or say how they write mail.
        .with_domain(Some("all"))
        .with_opens(PAGE);
    service.notice(notice);
    told(service, vault, &tellings).await;
}
