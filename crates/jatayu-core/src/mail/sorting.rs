//! The categories mail is sorted into by a decision model, as somebody
//! wrote them -- Settings → Mail.
//!
//! Each [`SortCategory`] is a name, a description of what belongs in it, and
//! the inbox tab it files under ([`SortCategory::treat_as`]). Every choice
//! the app makes about a message -- which tab shows it, whether it is
//! Priority -- reads the [`Category`] its sorted category files under, so a
//! category of somebody's own is a finer-grained name for one of the six
//! the app already understands, never a seventh thing nothing else knows how
//! to treat. The name and description are what the model is shown: they
//! are the choice's label and its criteria, and the description is where
//! the person says what should and should not count.
//!
//! Vault-wide rather than per account. Somebody's idea of a receipt does
//! not change from their work inbox to their personal one, and one list is
//! one place to say it.
//!
//! # Which mail
//!
//! Only recent mail is sorted unasked: whatever arrives, and anything still
//! within [`MailSorting::window_days`] of now when sorting starts. Older
//! mail is sorted only when somebody asks (`sort_older_mail`): sorting a
//! decade of somebody's archive because they switched a setting on is a
//! bill, and a reshuffle, nobody agreed to.

use serde::{Deserialize, Serialize};

use super::Category;
use crate::error::{Error, Result};

/// The most categories a list may hold. TypeSafe's own limit on a choice is
/// 255 options; this is far below it because every category is shown to
/// the model with every message, and a list nobody can read through in the
/// settings pane is not one anybody is maintaining.
pub const MAX_CATEGORIES: usize = 40;
/// Longest a category's name may be.
pub const MAX_NAME_CHARS: usize = 60;
/// Longest a category's description may be.
pub const MAX_DESCRIPTION_CHARS: usize = 1_000;
/// What [`MailSorting::window_days`] starts as.
pub const DEFAULT_WINDOW_DAYS: u32 = 30;
/// The longest window that runs unasked. Anything older is `sort_older_mail`'s.
pub const MAX_WINDOW_DAYS: u32 = 90;

/// What a category's notifications setting asks for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CategoryNotify {
    /// The account's own notification rule.
    #[default]
    Account,
    /// Announce mail in this category unless the account turns notifications
    /// off.
    Always,
    /// Never announce mail in this category.
    Never,
}

/// What a category does when mail is filed into it or grows old in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct CategorySettings {
    /// Shown as a tab over the mail list. `None`: shown when this is the
    /// category its kind of mail falls back to (see
    /// [`MailSorting::fallback_for`]), which gives exactly the six tabs of
    /// before.
    pub tab: Option<bool>,
    /// Mail filed here is archived as soon as it is filed.
    pub skip_inbox: bool,
    /// Whether mail in this category is announced.
    pub notify: CategoryNotify,
    /// `None`: on, except for categories that work like Notification
    /// (receipts, codes and alerts are machine mail, often from somebody
    /// new).
    pub screen_new_senders: Option<bool>,
    /// Inbox threads here whose newest message is older than this are
    /// archived, 1..=3650 days.
    pub archive_after_days: Option<u16>,
    /// Threads here, in any folder but Trash and Spam, whose newest message
    /// is older than this are moved to Trash, 1..=3650 days.
    pub trash_after_days: Option<u16>,
    /// In the Inbox, only the newest N threads from each sender stay; older
    /// ones are archived, 1..=50.
    pub keep_newest: Option<u16>,
}

impl CategorySettings {
    /// Longest a day setting may reach.
    pub const MAX_DAYS: u16 = 3650;
    /// Most threads kept per sender.
    pub const MAX_KEEP_NEWEST: u16 = 50;

    /// Whether mail from a sender the person does not know is held for
    /// review: explicit when set, otherwise on except for machine mail.
    pub fn screens_new_senders(&self, treat_as: Category) -> bool {
        self.screen_new_senders.unwrap_or(treat_as != Category::Notification)
    }
}

/// One category somebody sorts their mail into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SortCategory {
    /// Stable across renames: what a sorted thread points at
    /// ([`SortedAs::category`]), so renaming "Bills" to "Receipts" renames
    /// every thread already sorted into it.
    pub id: String,
    /// What it is called -- and the option's name as the model sees it.
    pub name: String,
    /// What belongs here and what does not, in the person's own words. The
    /// option's criteria, as the model sees them.
    #[serde(default)]
    pub description: String,
    /// The inbox tab mail sorted here files under.
    pub treat_as: Category,
    /// What the category does to mail filed into it.
    #[serde(default)]
    pub settings: CategorySettings,
}

/// Every category, and how far back sorting reaches unasked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MailSorting {
    pub categories: Vec<SortCategory>,
    /// How many days back the background pass reaches. Mail older than
    /// this is sorted only when somebody asks.
    #[serde(default = "default_window_days")]
    pub window_days: u32,
    /// Mail waiting on the person, and mail they are waiting on, at the top
    /// of the Inbox -- see [`super::follow_up`].
    #[serde(default)]
    pub follow_up: super::FollowUpSettings,
    /// How invitations are treated in the Inbox.
    #[serde(default)]
    pub invites: InviteSettings,
    /// Starting categories already offered to this list, so a deleted one is
    /// never put back.
    #[serde(default)]
    pub offered: Vec<String>,
}

/// Settings for calendar invitations in the Inbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct InviteSettings {
    /// Archive an invite once the person has answered it here.
    #[serde(default = "yes")]
    pub archive_answered: bool,
}

fn yes() -> bool {
    true
}

impl Default for InviteSettings {
    fn default() -> Self {
        Self { archive_answered: true }
    }
}

fn default_window_days() -> u32 {
    DEFAULT_WINDOW_DAYS
}

impl Default for MailSorting {
    /// The six tabs, described the way the small model's sorting prompt
    /// describes them, plus the two sorts of notification people most
    /// often want apart, and a place for the pitches of people one has never
    /// written to. A starting point to be edited, not a taxonomy.
    fn default() -> Self {
        Self {
            categories: starting_categories(),
            window_days: DEFAULT_WINDOW_DAYS,
            follow_up: super::FollowUpSettings::default(),
            invites: InviteSettings::default(),
            offered: Vec::new(),
        }
    }
}

fn category(id: &str, name: &str, description: &str, treat_as: Category) -> SortCategory {
    SortCategory {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        treat_as,
        settings: CategorySettings::default(),
    }
}

/// What a list starts as.
///
/// Pitches have a category of their own, and "Needs you" and "People" say
/// what they are not, because a stranger's "could we find fifteen minutes next
/// week?" otherwise reads as a real person asking you "to ... decide
/// something", word for word, and files under Priority -- where the Accounts
/// pane promises a notification rule that is "never a pitch".
///
/// Promotions have one too, apart from Newsletters: the two were one, and a
/// shop's sale was sorted as something to read in the Feed.
pub fn starting_categories() -> Vec<SortCategory> {
    vec![
        category(
            "needs-you",
            "Needs you",
            "A real person directly asks you to do, answer or decide something; a deadline or a \
             time-sensitive matter involves you; or someone is waiting on you. Not: FYI updates, \
             anything automated even when it asks you to act, threads you are only cc'd on, or a \
             pitch from somebody you have never written to, however personal or urgent it sounds.",
            Category::Priority,
        ),
        category(
            "people",
            "People",
            "Written by a real person you know, work with or have dealings with: conversations, \
             replies, plans, news and updates, and somebody writing to arrange a time. Not: a \
             stranger's sales, recruiting, partnership, press or event pitch, however friendly; \
             that is Pitches.",
            Category::Important,
        ),
        newsletters(),
        promotions(),
        category(
            "receipts",
            "Receipts",
            "Orders, receipts, invoices, payment confirmations, bills, bookings and tickets, \
             subscription renewals and shipping or delivery updates.",
            Category::Notification,
        ),
        category(
            "notifications",
            "Notifications",
            "Automated messages sent by a system and not typed by a person: alerts, reminders, \
             reports, statements and documents ready to view, status changes, account and \
             security notices, filings, forms and deadlines from a school, employer, bank, court, \
             clinic or landlord's system, comments and mentions.",
            Category::Notification,
        ),
        category(
            "calendar",
            "Calendar",
            "Sent by a calendar app: an invitation to an event, its update or cancellation, or \
             somebody's yes or no to it. Not: a person writing in their own words about when to \
             meet.",
            Category::Notification,
        ),
        category(
            "codes",
            "Sign-in codes",
            "Verification, sign-in and one-time codes, password resets and two-step login \
             messages.",
            Category::Notification,
        ),
        category(
            "pitches",
            "Pitches",
            "A stranger you have never written to who wants something from you: sales, \
             partnerships, investment or advertising offers, recruiting, link building, PR, \
             podcast or event pitches, a demo or a quick call, and their \"just following up\" \
             emails. It often opens with something about you or your work.",
            Category::Other,
        ),
        category(
            "other",
            "Other",
            "Only when none of the others fits. Mail sent by a system is Notifications, and mail \
             from a person is People.",
            Category::Other,
        ),
    ]
}

/// What Newsletters says now: reading, and not a shop's marketing.
const NEWSLETTERS: &str = "Writing you subscribed to read: newsletters, digests, blog posts, \
     columns, and updates from publications, writers, communities and organisations you follow. \
     Not: a shop's or a brand's sales, offers and product announcements, which are Promotions.";

fn newsletters() -> SortCategory {
    category("newsletters", "Newsletters", NEWSLETTERS, Category::Newsletter)
}

pub fn promotions() -> SortCategory {
    category(
        "promotions",
        "Promotions",
        "Marketing from shops, brands and services: sales, offers, discounts, coupons and deals, \
         product launches and new arrivals, loyalty and reward programmes, and invitations to \
         buy, book, upgrade or come back.",
        Category::Promotion,
    )
}

impl MailSorting {
    /// Refuse a list that takes away the last category of a kind of mail
    /// `previous` had one for: every kind needs a category to fall back to.
    /// Only a removal is refused, so a list saved before the rule, missing
    /// a kind, can still be saved with other changes.
    pub fn keeps_every_kind_of(&self, previous: &MailSorting) -> Result<()> {
        for kind in Category::ALL {
            let had = previous.categories.iter().any(|c| c.treat_as == kind);
            if had && !self.categories.iter().any(|c| c.treat_as == kind) {
                return Err(Error::Invalid(format!(
                    "Every kind of mail needs a category: add one that works like {} before \
                     removing this one",
                    kind_label(kind)
                )));
            }
        }
        Ok(())
    }

    /// Reject a list the model could not be asked about, saying which
    /// category is wrong.
    pub fn validate(&self) -> Result<()> {
        if self.categories.is_empty() {
            return Err(Error::Invalid("mail sorting needs at least one category".into()));
        }
        if self.categories.len() > MAX_CATEGORIES {
            return Err(Error::Invalid(format!(
                "mail sorting takes at most {MAX_CATEGORIES} categories"
            )));
        }
        if !(1..=MAX_WINDOW_DAYS).contains(&self.window_days) {
            return Err(Error::Invalid(format!(
                "mail is sorted unasked for between 1 and {MAX_WINDOW_DAYS} days back"
            )));
        }
        self.follow_up.validate()?;
        let mut names = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        for (i, category) in self.categories.iter().enumerate() {
            let name = category.name.trim();
            let which = if name.is_empty() { format!("category {}", i + 1) } else { name.into() };
            if category.id.trim().is_empty() || !ids.insert(category.id.as_str()) {
                return Err(Error::Invalid(format!("{which}: every category needs its own id")));
            }
            if name.is_empty() {
                return Err(Error::Invalid(format!("{which} needs a name")));
            }
            if name.chars().count() > MAX_NAME_CHARS {
                return Err(Error::Invalid(format!(
                    "{which}: a name is at most {MAX_NAME_CHARS} characters"
                )));
            }
            // The name is the option the model picks, and its answer is
            // matched back by name, so two the same would be one option.
            if !names.insert(name.to_lowercase()) {
                return Err(Error::Invalid(format!("there are two categories called {name}")));
            }
            if category.description.chars().count() > MAX_DESCRIPTION_CHARS {
                return Err(Error::Invalid(format!(
                    "{which}: a description is at most {MAX_DESCRIPTION_CHARS} characters"
                )));
            }
        }
        for (i, category) in self.categories.iter().enumerate() {
            let name = category.name.trim();
            let which = if name.is_empty() { format!("category {}", i + 1) } else { name.into() };
            let settings = &category.settings;
            if let Some(days) = settings.archive_after_days
                && !(1..=CategorySettings::MAX_DAYS).contains(&days)
            {
                return Err(Error::Invalid(format!(
                    "{which}: archive after must be between 1 and {} days",
                    CategorySettings::MAX_DAYS
                )));
            }
            if let Some(days) = settings.trash_after_days
                && !(1..=CategorySettings::MAX_DAYS).contains(&days)
            {
                return Err(Error::Invalid(format!(
                    "{which}: move to Trash after must be between 1 and {} days",
                    CategorySettings::MAX_DAYS
                )));
            }
            if let (Some(archive), Some(trash)) =
                (settings.archive_after_days, settings.trash_after_days)
                && archive >= trash
            {
                return Err(Error::Invalid(format!(
                    "{which}: archive after {archive} days must be less than moving to Trash \
                     after {trash} days"
                )));
            }
            if let Some(keep) = settings.keep_newest
                && !(1..=CategorySettings::MAX_KEEP_NEWEST).contains(&keep)
            {
                return Err(Error::Invalid(format!(
                    "{which}: keep newest must be between 1 and {} threads",
                    CategorySettings::MAX_KEEP_NEWEST
                )));
            }
        }
        Ok(())
    }

    /// The category a kind of mail falls back to: its starting category when
    /// it is still in the list and still works like that kind, else the
    /// first category that works like it. `None` only for a list validation
    /// would refuse.
    pub fn fallback_for(&self, kind: Category) -> Option<&SortCategory> {
        let id = starting_id(kind);
        self.categories
            .iter()
            .find(|c| c.id == id && c.treat_as == kind)
            .or_else(|| self.categories.iter().find(|c| c.treat_as == kind))
    }

    /// Add any of the new starting categories the list has never been
    /// offered, marking them offered so a deleted one is not put back.
    pub fn offer_starting(&mut self) {
        for id in ["calendar", "codes"] {
            let offered = self.offered.iter().any(|o| o == id);
            let present = self.categories.iter().any(|c| c.id == id);
            if present {
                if !offered {
                    self.offered.push(id.to_string());
                }
                continue;
            }
            if offered || self.categories.len() >= MAX_CATEGORIES {
                continue;
            }
            if let Some(category) = starting_categories().into_iter().find(|c| c.id == id) {
                self.categories.push(category);
                self.offered.push(id.to_string());
            }
        }
    }

    /// The category a model's answer names, matched as the options were
    /// written: by name, trimmed, ignoring case.
    pub fn by_name(&self, name: &str) -> Option<&SortCategory> {
        let name = name.trim();
        self.categories.iter().find(|c| c.name.trim().eq_ignore_ascii_case(name))
    }

    pub fn by_id(&self, id: &str) -> Option<&SortCategory> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// Whether mail filed in `category` / sorted into `sorted_as` should be
    /// announced under `account`: the category's own notification setting
    /// on top of the account's rule.
    pub fn wants_notified(
        &self,
        account: &crate::account::MailNotify,
        category: Option<Category>,
        sorted_as: Option<&str>,
    ) -> bool {
        let sort = sorted_as
            .and_then(|id| self.by_id(id))
            .or_else(|| category.and_then(|kind| self.fallback_for(kind)));
        let setting = sort.map(|c| c.settings.notify).unwrap_or(CategoryNotify::Account);
        match setting {
            CategoryNotify::Never => false,
            CategoryNotify::Always => !matches!(account, crate::account::MailNotify::Off),
            CategoryNotify::Account => account.wants_filed(category, sorted_as),
        }
    }
}

fn starting_id(kind: Category) -> &'static str {
    match kind {
        Category::Priority => "needs-you",
        Category::Important => "people",
        Category::Newsletter => "newsletters",
        Category::Promotion => "promotions",
        Category::Notification => "notifications",
        Category::Other => "other",
    }
}

fn kind_label(kind: Category) -> &'static str {
    match kind {
        Category::Priority => "Needs you",
        Category::Important => "People",
        Category::Newsletter => "Newsletters",
        Category::Promotion => "Promotions",
        Category::Notification => "Notifications",
        Category::Other => "Other",
    }
}

/// When a decision model was last asked about a thread, and how many
/// messages it had then -- [`super::Thread::ai_sorted`].
///
/// Its own marker rather than the small model's
/// `ai_categorize_asked_at_count`: that one says a thread was asked about
/// the *five tabs*, which is not an answer to the person's own categories,
/// and sharing it would leave every thread Small had already looked at
/// unsorted the day a decision model is switched on. The time is what lets
/// an asked-for re-sort tell a thread it has reached from one sorted before
/// it began, without remembering every thread it has been through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SortMark {
    pub message_count: u32,
    pub at: jiff::Timestamp,
}

/// Who settled which of the person's categories a thread is in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SortedBy {
    /// The decision model's answer.
    #[default]
    Model,
    /// The rules' own starting category (an invitation, a sign-in code).
    Rules,
    /// The person, by moving the thread or a sender rule.
    Person,
}

/// Which of somebody's categories a decision model sorted a thread into,
/// and for which message.
///
/// On the [`super::Thread`] rather than on each message: it is what a
/// thread row shows, and a thread's category is its newest message's. The
/// message it was decided for is kept so that the moment a newer message
/// arrives -- or a person moves the thread themselves -- the label stops
/// being shown, rather than naming a sorting nobody made of what the thread
/// now is. `jatayu_store_sql::mail::write::recompute_thread` does that.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SortedAs {
    /// [`SortCategory::id`]. Deleting the category takes the label off (see
    /// `MailStore::put_mail_sorting`).
    pub category: String,
    /// The message it was decided for: the thread's newest at the time.
    pub message: crate::id::MailMessageId,
    /// Who settled it.
    #[serde(default)]
    pub by: SortedBy,
    /// How sure the model was, when it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probability: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitches_have_a_category_of_their_own_and_the_two_that_asked_say_they_are_not() {
        let s = MailSorting::default();
        let pitches = s.by_id("pitches").expect("a category for pitches");
        assert_eq!(pitches.treat_as, Category::Other, "a pitch is never Priority or Important");
        assert!(pitches.description.contains("never written to"), "{}", pitches.description);
        let ids: Vec<&str> = s.categories.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.last(), Some(&"other"), "Other stays the catch-all, last");
        assert_eq!(ids[ids.len() - 2], "pitches", "and Pitches is just before it");
        let asks = &s.by_id("needs-you").unwrap().description;
        assert!(asks.contains("never written to"), "says what it is not: {asks}");
        let people = &s.by_id("people").unwrap().description;
        assert!(people.contains("that is Pitches"), "says where a stranger's goes: {people}");
    }

    /// A model sorting by these words alone put a school's reminder under
    /// Calendar, a friend's "are you free on Friday" with it, and a bank's
    /// notice under Other: each says now what it is and where the rest goes.
    #[test]
    fn machines_mail_and_a_persons_are_told_apart_in_so_many_words() {
        let s = MailSorting::default();
        let said = |id: &str| s.by_id(id).unwrap().description.clone();
        assert!(said("notifications").contains("not typed by a person"));
        assert!(said("calendar").contains("Not: a person writing"));
        assert!(said("other").contains("Notifications") && said("other").contains("People"));
    }

    #[test]
    fn promotions_are_apart_from_newsletters_and_stay_gone_once_deleted() {
        let s = MailSorting::default();
        let newsletters = s.by_id("newsletters").unwrap();
        let promotions = s.by_id("promotions").expect("a category for promotions");
        assert_eq!(newsletters.treat_as, Category::Newsletter);
        assert_eq!(promotions.treat_as, Category::Promotion);
        assert!(!newsletters.description.contains("marketing and promotions"));
        assert!(newsletters.description.contains("Promotions"), "{}", newsletters.description);
        for word in ["sales", "offers", "discounts"] {
            assert!(promotions.description.contains(word), "{word}: {}", promotions.description);
        }
        let ids: Vec<&str> = s.categories.iter().map(|c| c.id.as_str()).collect();
        let at = ids.iter().position(|id| *id == "newsletters").unwrap();
        assert_eq!(ids[at + 1], "promotions", "right after Newsletters");
    }

    #[test]
    fn the_starting_list_is_valid_and_covers_every_tab_but_none() {
        let s = MailSorting::default();
        s.validate().unwrap();
        for tab in Category::ALL {
            assert!(
                s.categories.iter().any(|c| c.treat_as == tab),
                "{tab:?} has a category to land in"
            );
        }
    }

    #[test]
    fn names_must_differ_and_be_present() {
        let mut s = MailSorting::default();
        s.categories[1].name = " needs YOU ".into();
        let err = s.validate().unwrap_err().to_string();
        assert!(err.contains("two categories"), "{err}");

        let mut s = MailSorting::default();
        s.categories[0].name = "  ".into();
        assert!(s.validate().unwrap_err().to_string().contains("category 1 needs a name"));

        let mut s = MailSorting::default();
        s.categories[2].id = s.categories[0].id.clone();
        assert!(s.validate().unwrap_err().to_string().contains("own id"));

        let s = MailSorting { categories: vec![], ..MailSorting::default() };
        assert!(s.validate().is_err());

        let s = MailSorting { window_days: 0, ..MailSorting::default() };
        assert!(s.validate().is_err());
        let s = MailSorting { window_days: 365, ..MailSorting::default() };
        assert!(s.validate().is_err(), "a year back is sort_older_mail's to do");
    }

    #[test]
    fn an_answer_is_matched_by_name_as_written() {
        let s = MailSorting::default();
        assert_eq!(s.by_name("receipts").unwrap().id, "receipts");
        assert_eq!(s.by_name(" Needs you ").unwrap().treat_as, Category::Priority);
        assert!(s.by_name("Spam").is_none());
    }

    #[test]
    fn settings_ranges_and_every_kind_needing_a_category_are_checked() {
        let mut s = MailSorting::default();
        s.categories[0].settings.archive_after_days = Some(0);
        assert!(s.validate().unwrap_err().to_string().contains("archive after"));
        let mut s = MailSorting::default();
        s.categories[0].settings.trash_after_days = Some(3651);
        assert!(s.validate().unwrap_err().to_string().contains("Trash after"));
        let mut s = MailSorting::default();
        s.categories[0].settings.keep_newest = Some(51);
        assert!(s.validate().unwrap_err().to_string().contains("keep newest"));
        let mut s = MailSorting::default();
        s.categories[0].settings.archive_after_days = Some(30);
        s.categories[0].settings.trash_after_days = Some(30);
        assert!(s.validate().unwrap_err().to_string().contains("less than"));
        let mut s = MailSorting::default();
        s.categories.retain(|c| c.treat_as != Category::Notification);
        s.validate().unwrap();
        let err = s.keeps_every_kind_of(&MailSorting::default()).unwrap_err().to_string();
        assert!(err.contains("works like Notifications"), "{err}");
        s.keeps_every_kind_of(&s.clone()).expect("a list already missing a kind still saves");
    }

    #[test]
    fn a_kind_falls_back_to_its_starting_category_then_the_first_of_its_kind() {
        let mut s = MailSorting::default();
        assert_eq!(
            s.fallback_for(Category::Notification).map(|c| c.id.as_str()),
            Some("notifications")
        );
        assert_eq!(s.fallback_for(Category::Priority).map(|c| c.id.as_str()), Some("needs-you"));
        s.categories.retain(|c| c.id != "notifications");
        assert_eq!(
            s.fallback_for(Category::Notification).map(|c| c.id.as_str()),
            Some("receipts"),
            "the first category of the kind when the starting one is gone"
        );
        s.categories.retain(|c| c.treat_as != Category::Other);
        assert!(s.fallback_for(Category::Other).is_none());
    }

    #[test]
    fn calendar_and_codes_are_offered_once_and_never_put_back() {
        let s = MailSorting::default();
        let ids: Vec<&str> = s.categories.iter().map(|c| c.id.as_str()).collect();
        assert!(ids.contains(&"calendar") && ids.contains(&"codes"), "{ids:?}");
        assert_eq!(
            s.categories.iter().find(|c| c.id == "calendar").unwrap().treat_as,
            Category::Notification
        );
        assert_eq!(
            s.categories.iter().find(|c| c.id == "codes").unwrap().treat_as,
            Category::Notification
        );

        // An old list gains both once.
        let mut old = MailSorting {
            categories: starting_categories()
                .into_iter()
                .filter(|c| c.id != "calendar" && c.id != "codes")
                .collect(),
            ..MailSorting::default()
        };
        old.offered.clear();
        old.offer_starting();
        assert!(old.by_id("calendar").is_some() && old.by_id("codes").is_some());
        assert_eq!(old.offered, vec!["calendar".to_string(), "codes".to_string()]);

        // A deleted one is remembered offered and not added again.
        old.categories.retain(|c| c.id != "calendar");
        old.offer_starting();
        assert!(old.by_id("calendar").is_none(), "a deleted one is never put back");

        // A full list is left alone.
        let mut full = MailSorting {
            categories: (0..MAX_CATEGORIES)
                .map(|i| category(&format!("mine-{i}"), &format!("Mine {i}"), "", Category::Other))
                .collect(),
            offered: Vec::new(),
            ..MailSorting::default()
        };
        full.offer_starting();
        assert_eq!(full.categories.len(), MAX_CATEGORIES);
        assert!(full.offered.is_empty());
    }

    #[test]
    fn a_record_without_a_window_reads_with_the_default() {
        let s: MailSorting = serde_json::from_value(serde_json::json!({
            "categories": [{ "id": "a", "name": "A", "treatAs": "important" }]
        }))
        .unwrap();
        assert_eq!(s.window_days, DEFAULT_WINDOW_DAYS);
        assert_eq!(s.categories[0].description, "");
    }
}
