//! Every row of every table that cannot be read.
//!
//! What [`check_rows`](jatayu_core::store::JournalStore::check_rows) runs, for
//! `jatayu check`. A list stops at the first such row and an unlock leaves it
//! out; this opens each sealed value under the label it was written with,
//! decodes it, and names all that fail. It only reads.
//!
//! A new table with a sealed column gets a line in [`SqlStore::unreadable_rows`].
//! Attachment bytes (`blobs`) are not walked: they have no record to decode.

use std::collections::BTreeSet;

use jatayu_core::account::Account;
use jatayu_core::agent::changes::Change;
use jatayu_core::agent::proactive::AssistantBook;
use jatayu_core::agent::topics::MemoryTopic;
use jatayu_core::agent::{AgentSettings, Conversation, Memory, Message, Skill};
use jatayu_core::board::custom::CustomCard;
use jatayu_core::calendar::{Calendar, Event};
use jatayu_core::error::Result;
use jatayu_core::files::{Album, FileEntry, FilesSettings};
use jatayu_core::health::{
    Allergy, BodyCheckin, Condition, Dose, Food, HealthDocument, HealthEntry, HealthSettings,
    HealthSource, LabResult, Meal, Medication, SeriesDay, SeriesSummary, Workout,
};
use jatayu_core::id::{
    AccountId, BankAccountId, BankLinkId, ConsumptionId, EntryId, FileId, MailMessageId,
    NewsSourceId, NoteId, PackId, QueueEntryId, ScreenSpanId, StockId, StoryId, TrashId,
};
use jatayu_core::job::Job;
use jatayu_core::learning::{Learnable, Learned, LearningCase, learned_aad};
use jatayu_core::library::{Item, Kind, LogEntry};
use jatayu_core::mail::{
    Body, CategoryRules, ContactBook, Draft, HomeState, MailSorting, MailWriting, Mailbox, Op,
    RemoteImageSettings, Screener, Thread, TidyRun, VoiceLearning,
};
use jatayu_core::meeting::{MeetingSettings, Recording, Transcript, Voiceprint};
use jatayu_core::model::{Entry, EntrySummary, Journal};
use jatayu_core::money::stocks::{StockBook, StockPrices};
use jatayu_core::money::subscriptions::SubscriptionBook;
use jatayu_core::money::{
    BalanceSnapshot, BankAccount, BankLink, LinkState, MoneyCategory, MoneyRule, Txn,
};
use jatayu_core::news::{
    Consumption, ContentRef, FeedSettings, FetchState, NewsSource, QueueEntry, Rank, Story,
    StoryBody,
};
use jatayu_core::note::{Note, NoteSummary};
use jatayu_core::practice::{PracticeItem, PracticeTopic};
use jatayu_core::proposal::{Proposal, ProposalTrace};
use jatayu_core::purpose::{Area, Goal};
use jatayu_core::record::RecordDescriptor;
use jatayu_core::routine::{Routine, RoutineRun};
use jatayu_core::screentime::{ScreenApp, ScreenCategory, ScreenSpan, ScreenTimeSettings};
use jatayu_core::sitting::{SavedSession, Sitting};
use jatayu_core::store::bad_rows::BadRow;
use jatayu_core::store::{self, entry_aad};
use jatayu_core::task::{Project, Task, TimeBlock};
use jatayu_core::template::Template;
use jatayu_core::tracker::{Reading, Tracker};
use jatayu_core::trash::{TrashSummary, Trashed, trash_aad, trash_summary_aad};
use jatayu_core::writing::WritingAssist;
use jiff::civil::Date;
use serde::de::DeserializeOwned;

use crate::conn::{Sql, Value};
use crate::record::Record;
use crate::{SqlStore, placeholders};

/// How many rows are held at once.
const PAGE: usize = 500;

/// The same for raw messages, which can be megabytes each.
const PACK_PAGE: usize = 20;

struct Walk<'a> {
    store: &'a SqlStore,
    bad: BTreeSet<BadRow>,
}

impl Walk<'_> {
    /// Ask `reads` about each value in `columns` of each row of `table`,
    /// whose rows are named by `keys` -- none for a table of one row. It is
    /// given the row's keys, which column, and the sealed bytes.
    ///
    /// A table that cannot be queried is named as a whole, and the walk goes
    /// on to the next.
    fn table(
        &mut self,
        table: &str,
        keys: &[&str],
        columns: &[&str],
        page: usize,
        reads: impl Fn(&[String], usize, &[u8]) -> bool,
    ) {
        let selected = keys.iter().chain(columns).copied().collect::<Vec<_>>().join(", ");
        let ordered = keys.join(", ");
        let mut after: Vec<String> = Vec::new();
        loop {
            let sql = if keys.is_empty() {
                format!("SELECT {selected} FROM {table}")
            } else if after.is_empty() {
                format!("SELECT {selected} FROM {table} ORDER BY {ordered} LIMIT {page}")
            } else {
                format!(
                    "SELECT {selected} FROM {table} WHERE ({ordered}) > ({}) \
                     ORDER BY {ordered} LIMIT {page}",
                    placeholders(1, keys.len())
                )
            };
            let args: Vec<Value> = after.iter().cloned().map(Value::Text).collect();
            // The connection is let go before anything is opened.
            let rows = self.store.read().query(&sql, &args);
            let Ok(rows) = rows else {
                self.bad.insert(BadRow::new(table, "(the table could not be read)"));
                return;
            };
            for row in &rows {
                let key: Result<Vec<String>> = (0..keys.len()).map(|i| row.text(i)).collect();
                let Ok(key) = key else {
                    self.bad.insert(BadRow::new(table, "(a row with an unreadable id)"));
                    return;
                };
                for column in 0..columns.len() {
                    let read = match row.opt_bytes(keys.len() + column) {
                        Ok(Some(sealed)) => reads(&key, column, &sealed),
                        // A column nothing has been written to.
                        Ok(None) => true,
                        Err(_) => false,
                    };
                    if !read {
                        self.bad.insert(BadRow::new(table, key.join(" ")));
                    }
                }
                after = key;
            }
            if keys.is_empty() || rows.len() < page {
                return;
            }
        }
    }

    /// A table of records, each sealed under its own id.
    fn records<T: Record>(&mut self) {
        let store = self.store;
        self.table(T::TABLE, &["id"], &["data"], PAGE, |key, _, sealed| {
            key[0].parse::<T::Id>().is_ok_and(|id| store.unseal::<T>(&T::aad(id), sealed).is_ok())
        });
    }

    /// A table of one row.
    fn single<T: DeserializeOwned>(&mut self, table: &str, aad: Vec<u8>) {
        let store = self.store;
        self.table(table, &[], &["data"], PAGE, |_, _, sealed| {
            store.unseal::<T>(&aad, sealed).is_ok()
        });
    }

    /// A table whose label is built from its one key column.
    fn keyed<T: DeserializeOwned>(
        &mut self,
        table: &str,
        key: &str,
        aad: impl Fn(&str) -> Option<Vec<u8>>,
    ) {
        let store = self.store;
        self.table(table, &[key], &["data"], PAGE, |key, _, sealed| {
            aad(&key[0]).is_some_and(|aad| store.unseal::<T>(&aad, sealed).is_ok())
        });
    }
}

impl SqlStore {
    /// Every row, in every table, that does not open or decode, by table and
    /// id.
    pub(crate) fn unreadable_rows(&self) -> Result<Vec<BadRow>> {
        let mut walk = Walk { store: self, bad: BTreeSet::new() };

        walk.records::<Journal>();
        walk.records::<Project>();
        walk.records::<Task>();
        walk.records::<TimeBlock>();
        walk.records::<Calendar>();
        walk.records::<Event>();
        walk.records::<Kind>();
        walk.records::<Item>();
        walk.records::<LogEntry>();
        walk.records::<Tracker>();
        walk.records::<Reading>();
        walk.records::<Template>();
        walk.records::<Area>();
        walk.records::<Goal>();
        walk.records::<Routine>();
        walk.records::<RoutineRun>();
        walk.records::<Job>();
        walk.records::<WritingAssist>();
        walk.records::<Proposal>();
        walk.records::<Account>();
        walk.records::<Conversation>();
        walk.records::<Message>();
        walk.records::<Memory>();
        walk.records::<Skill>();
        walk.records::<MemoryTopic>();
        walk.records::<Change>();
        walk.records::<CustomCard>();
        walk.records::<LearningCase>();
        walk.records::<jatayu_core::activity::Activity>();
        walk.records::<Recording>();
        walk.records::<Transcript>();
        walk.records::<Voiceprint>();
        walk.records::<Mailbox>();
        walk.records::<jatayu_core::mail::Message>();
        walk.records::<Thread>();
        walk.records::<Draft>();
        walk.records::<Op>();
        walk.records::<NewsSource>();
        walk.records::<Album>();
        walk.records::<HealthSource>();
        walk.records::<Workout>();
        walk.records::<Medication>();
        walk.records::<Dose>();
        walk.records::<Condition>();
        walk.records::<LabResult>();
        walk.records::<HealthDocument>();
        walk.records::<Allergy>();
        walk.records::<Food>();
        walk.records::<Meal>();
        walk.records::<BodyCheckin>();
        walk.records::<HealthEntry>();
        walk.records::<PracticeTopic>();
        walk.records::<PracticeItem>();
        walk.records::<Sitting>();
        walk.records::<SavedSession>();
        walk.records::<ScreenApp>();
        walk.records::<ScreenCategory>();
        walk.records::<BankLink>();
        walk.records::<BankAccount>();
        walk.records::<Txn>();
        walk.records::<MoneyCategory>();
        walk.records::<MoneyRule>();

        self.unreadable_with_lists(&mut walk);
        self.unreadable_elsewhere(&mut walk);
        self.unreadable_singletons(&mut walk);
        Ok(walk.bad.into_iter().collect())
    }

    /// The tables that keep a second sealed column beside the record.
    fn unreadable_with_lists(&self, walk: &mut Walk<'_>) {
        walk.table("entries", &["id"], &["data", "summary"], PAGE, |key, column, sealed| {
            key[0].parse::<EntryId>().is_ok_and(|id| match column {
                0 => self.unseal::<Entry>(&entry_aad(id), sealed).is_ok(),
                _ => self.unseal::<EntrySummary>(&entry_aad(id), sealed).is_ok(),
            })
        });
        walk.table("notes", &["id"], &["data", "summary"], PAGE, |key, column, sealed| {
            key[0].parse::<NoteId>().is_ok_and(|id| match column {
                0 => self.unseal::<Note>(&store::notes::note_aad(id), sealed).is_ok(),
                _ => self.unseal::<NoteSummary>(&store::notes::note_aad(id), sealed).is_ok(),
            })
        });
        walk.table("files", &["id"], &["data", "idx"], PAGE, |key, column, sealed| {
            key[0].parse::<FileId>().is_ok_and(|id| match column {
                0 => self.unseal::<FileEntry>(&FileEntry::aad(id), sealed).is_ok(),
                _ => {
                    let aad = crate::files::index_aad(id);
                    self.unseal::<serde_json::Value>(&aad, sealed).is_ok()
                }
            })
        });
        walk.table("trash", &["id"], &["summary", "data"], PAGE, |key, column, sealed| {
            key[0].parse::<TrashId>().is_ok_and(|id| match column {
                0 => self.unseal::<TrashSummary>(&trash_summary_aad(id), sealed).is_ok(),
                _ => self.unseal::<Trashed>(&trash_aad(id), sealed).is_ok(),
            })
        });
    }

    /// The tables with many rows that are not records with an `id` of their
    /// own.
    fn unreadable_elsewhere(&self, walk: &mut Walk<'_>) {
        walk.keyed::<ScreenSpan>("screen_spans", "id", |id| {
            id.parse::<ScreenSpanId>().ok().map(store::screentime::screen_span_aad)
        });
        walk.keyed::<Story>("news_stories", "id", |id| {
            id.parse::<StoryId>().ok().map(store::news::story_aad)
        });
        walk.keyed::<StoryBody>("news_bodies", "story_id", |id| {
            id.parse::<StoryId>().ok().map(store::news::story_body_aad)
        });
        walk.keyed::<FetchState>("news_fetch", "source_id", |id| {
            id.parse::<NewsSourceId>().ok().map(store::news::fetch_state_aad)
        });
        walk.keyed::<QueueEntry>("feed_queue", "id", |id| {
            id.parse::<QueueEntryId>().ok().map(store::news::queue_entry_aad)
        });
        walk.keyed::<Consumption>("feed_consumed", "id", |id| {
            id.parse::<ConsumptionId>().ok().map(store::news::consumption_aad)
        });
        walk.keyed::<Rank>("feed_ranks", "target", |target| {
            ContentRef::parse_key(target).map(|what| store::news::rank_aad(&what))
        });
        walk.keyed::<LinkState>("money_link_state", "link_id", |id| {
            id.parse::<BankLinkId>().ok().map(store::money::link_state_aad)
        });
        walk.keyed::<StockPrices>("stock_prices", "stock_id", |id| {
            id.parse::<StockId>().ok().map(store::money::stock_prices_aad)
        });
        walk.keyed::<Body>("bodies", "message_id", |id| {
            id.parse::<MailMessageId>().ok().map(store::mail::body_aad)
        });
        walk.keyed::<CategoryRules>("mail_category_rules", "account_id", |id| {
            id.parse::<AccountId>().ok().map(store::mail::category_rules_aad)
        });
        walk.keyed::<TidyRun>("mail_tidy_runs", "id", |id| Some(store::mail::tidy_run_aad(id)));
        walk.keyed::<jatayu_core::measure::Observation>("observations", "id", |key| {
            Some(jatayu_core::measure::observation_aad(key))
        });
        walk.keyed::<Learned>("learned_sections", "prompt", |key| {
            Learnable::ALL.into_iter().find(|p| p.as_str() == key).map(learned_aad)
        });

        walk.table("money_balances", &["account_id", "day"], &["data"], PAGE, |key, _, sealed| {
            let (Ok(account), Ok(day)) = (key[0].parse::<BankAccountId>(), key[1].parse::<Date>())
            else {
                return false;
            };
            self.unseal::<BalanceSnapshot>(&store::money::balance_aad(account, day), sealed).is_ok()
        });
        walk.table(
            "health_series",
            &["series", "day"],
            &["data", "summary"],
            PAGE,
            |key, column, sealed| {
                let Ok(day) = key[1].parse::<Date>() else { return false };
                match column {
                    0 => self
                        .unseal::<SeriesDay>(
                            &store::health::health_series_aad(&key[0], day),
                            sealed,
                        )
                        .is_ok(),
                    _ => self
                        .unseal::<SeriesSummary>(
                            &store::health::health_summary_aad(&key[0], day),
                            sealed,
                        )
                        .is_ok(),
                }
            },
        );
        // Sealed bytes with no record inside: opening them is the whole check.
        walk.table(
            "record_secrets",
            &["owner_kind", "owner_id"],
            &["data"],
            PAGE,
            |key, _, sealed| {
                let aad = store::secrets::record_secret_aad(&key[0], &key[1]);
                self.cipher.open(&aad, sealed).is_ok()
            },
        );
        walk.table("mail_packs", &["account_id", "id"], &["data"], PACK_PAGE, |key, _, sealed| {
            key[1].parse::<PackId>().is_ok_and(|id| {
                self.cipher.open(&crate::packs::row_aad(&key[0], id), sealed).is_ok()
            })
        });
    }

    /// The tables of one row.
    fn unreadable_singletons(&self, walk: &mut Walk<'_>) {
        walk.single::<AgentSettings>("agent_settings", store::agent::settings_aad());
        walk.single::<String>("agent_secret", store::agent::secret_aad());
        walk.single::<AssistantBook>("assistant_book", jatayu_core::agent::proactive::book_aad());
        walk.single::<jatayu_core::karma::KarmaBook>("karma_book", jatayu_core::karma::book_aad());
        walk.single::<jatayu_core::board::Boards>("boards", jatayu_core::board::boards_aad());
        walk.single::<jatayu_core::going::named::PlaceNames>(
            "place_names",
            jatayu_core::going::named::place_names_aad(),
        );
        walk.single::<jatayu_core::brief::BriefBook>(
            "brief_book",
            store::routines::brief_book_aad(),
        );
        walk.single::<FilesSettings>("files_settings", store::files::files_settings_aad());
        walk.single::<HealthSettings>("health_settings", store::health::health_settings_aad());
        walk.single::<jatayu_core::keepintouch::KeepInTouch>(
            "keep_in_touch",
            store::library::keep_in_touch_aad(),
        );
        walk.single::<jatayu_core::phonebook::PhoneBook>(
            "phone_book",
            store::library::phone_book_aad(),
        );
        walk.single::<MeetingSettings>(
            "meeting_settings",
            jatayu_core::meeting::SETTINGS_AAD.to_vec(),
        );
        walk.single::<jatayu_core::llm::ModelSettings>(
            "model_settings",
            jatayu_core::llm::model_settings_aad(),
        );
        walk.single::<jatayu_core::profile::Profile>(
            "profile",
            jatayu_core::profile::profile_aad(),
        );
        walk.single::<Vec<ProposalTrace>>(
            "proposal_traces",
            store::proposals::proposal_traces_aad(),
        );
        walk.single::<ScreenTimeSettings>(
            "screen_settings",
            store::screentime::screen_settings_aad(),
        );
        walk.single::<jatayu_core::setup::SetupProgress>(
            "setup_progress",
            jatayu_core::setup::setup_aad(),
        );
        walk.single::<jatayu_core::activity::ActivityBook>(
            "activity_book",
            jatayu_core::activity::activity_book_aad(),
        );
        walk.single::<jatayu_core::websearch::video_book::VideoBook>(
            "video_book",
            jatayu_core::websearch::video_book::video_book_aad(),
        );
        walk.single::<StockBook>("stock_book", store::money::stock_book_aad());
        walk.single::<SubscriptionBook>("subscription_book", store::money::subscription_book_aad());
        walk.single::<FeedSettings>("feed_settings", store::news::feed_settings_aad());
        walk.single::<RemoteImageSettings>(
            "mail_remote_image_settings",
            store::mail::remote_image_settings_aad(),
        );
        walk.single::<jatayu_core::vouch::VouchBook>("vouch_book", store::mail::vouch_book_aad());
        walk.single::<ContactBook>("mail_contacts", store::mail::contacts_aad());
        walk.single::<HomeState>("mail_home", store::mail::mail_home_aad());
        walk.single::<MailSorting>("mail_sorting", store::mail::mail_sorting_aad());
        walk.single::<MailWriting>("mail_writing", store::mail::mail_writing_aad());
        walk.single::<VoiceLearning>("mail_voice_learning", store::mail::voice_learning_aad());
        walk.single::<Screener>("mail_screener", store::mail::screener_aad());

        walk.table("backup_settings", &[], &["settings", "status"], PAGE, |_, column, sealed| {
            use jatayu_core::backup::{BackupSettings, BackupStatus, settings_aad, status_aad};
            match column {
                0 => self.unseal::<BackupSettings>(&settings_aad(), sealed).is_ok(),
                _ => self.unseal::<BackupStatus>(&status_aad(), sealed).is_ok(),
            }
        });
        walk.table("connections", &[], &["settings", "states"], PAGE, |_, column, sealed| {
            use jatayu_core::connection::{
                ConnectionSettings, ConnectionStates, settings_aad, states_aad,
            };
            match column {
                0 => self.unseal::<ConnectionSettings>(&settings_aad(), sealed).is_ok(),
                _ => self.unseal::<ConnectionStates>(&states_aad(), sealed).is_ok(),
            }
        });
        walk.table("notices", &[], &["settings", "log"], PAGE, |_, column, sealed| {
            use jatayu_core::notice::{NoticeLog, NoticeSettings, log_aad, settings_aad};
            match column {
                0 => self.unseal::<NoticeSettings>(&settings_aad(), sealed).is_ok(),
                _ => self.unseal::<NoticeLog>(&log_aad(), sealed).is_ok(),
            }
        });
    }
}
