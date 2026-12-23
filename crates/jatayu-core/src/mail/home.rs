//! The mail home's own record: suggestions the person dismissed, kept for
//! thirty days so a suggestion does not come straight back the next time the
//! read pane is opened.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// How long a dismissed recommendation stays hidden.
pub const DISMISS_DAYS: i64 = 30;
/// The most dismissals kept.
pub const MAX_DISMISSED: usize = 200;

/// One recommendation the person put away, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DismissedRecommendation {
    pub id: String,
    pub at: Timestamp,
}

/// The one sealed record of the mail home, per vault.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct HomeState {
    /// Suggestions put away, each until thirty days after it was dismissed.
    pub dismissed: Vec<DismissedRecommendation>,
}

impl HomeState {
    /// Has `id` been put away, and is that dismissal still in force at `now`?
    pub fn is_dismissed(&self, id: &str, now: Timestamp) -> bool {
        self.dismissed_at(id, now).is_some()
    }

    /// When `id` was put away, while that is still in force at `now`.
    pub fn dismissed_at(&self, id: &str, now: Timestamp) -> Option<Timestamp> {
        let cutoff = now - SignedDuration::from_hours(24 * DISMISS_DAYS);
        self.dismissed.iter().filter(|d| d.id == id && d.at >= cutoff).map(|d| d.at).max()
    }

    /// Put `id` away for thirty days from `now`, forgetting entries whose
    /// thirty days have already passed.
    pub fn dismiss(&mut self, id: &str, now: Timestamp) {
        let cutoff = now - SignedDuration::from_hours(24 * DISMISS_DAYS);
        self.dismissed.retain(|d| d.at >= cutoff && d.id != id);
        self.dismissed.push(DismissedRecommendation { id: id.to_string(), at: now });
        // The home shows a handful at a time; a list longer than this was
        // not made by hand, and the oldest go first.
        if self.dismissed.len() > MAX_DISMISSED {
            self.dismissed.sort_by_key(|d| std::cmp::Reverse(d.at));
            self.dismissed.truncate(MAX_DISMISSED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Timestamp {
        Timestamp::from_second(1_790_000_000).unwrap()
    }

    #[test]
    fn a_dismissal_lasts_thirty_days_and_then_comes_back() {
        let mut state = HomeState::default();
        state.dismiss("archiveInvites", now());
        assert!(state.is_dismissed("archiveInvites", now()));
        assert!(state.is_dismissed(
            "archiveInvites",
            now() + SignedDuration::from_hours(24 * (DISMISS_DAYS - 1))
        ));
        assert!(!state.is_dismissed(
            "archiveInvites",
            now() + SignedDuration::from_hours(24 * (DISMISS_DAYS + 1))
        ));
        assert!(!state.is_dismissed("other", now()));
    }

    #[test]
    fn dismissing_again_moves_the_day_forward_and_drops_expired_entries() {
        let mut state = HomeState::default();
        state.dismiss("a", now());
        let later = now() + SignedDuration::from_hours(24 * 10);
        state.dismiss("a", later);
        assert_eq!(state.dismissed.len(), 1);
        assert_eq!(state.dismissed[0].at, later);
        state.dismiss("b", later + SignedDuration::from_hours(24 * 31));
        assert_eq!(state.dismissed.len(), 1, "the first entry had expired");
        assert_eq!(state.dismissed[0].id, "b");
    }
}
