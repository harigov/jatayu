//! Asking about a message another tool wants to send: one notice per draft,
//! whose tap opens that draft. It carries no answers, so a send is approved
//! only where its recipients and its words are on screen.

use jatayu_core::hidden::strip_hidden;
use jatayu_core::id::DraftId;
use jatayu_core::mail::Draft;
use jatayu_core::notice::{Notice, NoticeState, Urgency};
use jatayu_core::proposal::PROPOSAL_DAYS;
use jatayu_core::text::one_line_ellipsized;
use jiff::SignedDuration;

use crate::service::Service;

/// The key of the notice asking about `draft`. It names what a tap opens.
fn key(draft: DraftId) -> String {
    format!("mail-ask:{draft}")
}

/// Whom it goes to and what it is called, in one line.
fn words(draft: &Draft) -> String {
    let all: Vec<&str> =
        draft.to.iter().chain(&draft.cc).chain(&draft.bcc).map(|a| a.email.as_str()).collect();
    let mut to = all.iter().take(2).copied().collect::<Vec<_>>().join(", ");
    if all.len() > 2 {
        to.push_str(&format!(" and {} more", all.len() - 2));
    }
    let subject = one_line_ellipsized(&strip_hidden(&draft.subject), 80);
    let subject = if subject.is_empty() { "(no subject)" } else { subject.as_str() };
    format!(
        "\u{201c}{subject}\u{201d} to {}. Nothing is sent until you approve it.",
        one_line_ellipsized(&strip_hidden(&to), 160)
    )
}

impl Service {
    /// Ask about sending `draft`. Asked again with nothing new to say, the
    /// open notice stands and nobody is told twice.
    pub(crate) fn ask_about_send(&self, draft: &Draft) {
        let key = key(draft.id);
        let now = self.now();
        let mut notice = Notice::new(
            "questions",
            "Another tool wants to send mail",
            words(draft),
            Urgency::High,
            now,
        )
        .with_key(key.clone())
        .with_domain(Some("mail"));
        // As long as the suggestion it asks about.
        notice.expires_at = Some(now + SignedDuration::from_hours(24 * PROPOSAL_DAYS));
        let asked = self.notices_now().iter().any(|open| {
            open.state == NoticeState::Open
                && open.key.as_deref() == Some(key.as_str())
                && open.text == notice.text
        });
        if !asked {
            self.notice(notice);
        }
    }

    /// The send of `draft` is decided, one way or the other: what asked about
    /// it is over.
    pub(crate) fn settle_send_ask(&self, draft: DraftId, state: NoticeState) {
        self.settle_notice(&key(draft), state, "");
    }
}
