//! Practice: the topics, and the cards, cases, rounds of questions and
//! chapters in them.
//!
//! ```text
//!   practice/
//!     topics.json   the topics, whole
//!     items.json    everything there is to practise, whole
//! ```
//!
//! Each is a list of records as the vault holds them: a card's questions,
//! when it is due and every answer to it, and a case's facts and guide, which
//! the interface keeps back until the case is marked. An export is the
//! person's own copy, so nothing is taken out of it.
//!
//! Pictures, recordings and pages are files in Files that a record points at.
//! They are not copied here; the pointer comes across as it is.

use crate::{Files, Mode, Options, Part, Portable, Report, Spec, land};
use jatayu_core::Result;
use jatayu_core::files::{RefKind, RefOwner};
use jatayu_core::id::PracticeTopicId;
use jatayu_core::practice::{PracticeItem, PracticeTopic};
use jatayu_core::store::JournalStore;
use jatayu_core::store::practice::PracticeQuery;
use serde::de::DeserializeOwned;
use std::collections::HashSet;

pub struct PracticePart;
pub static PRACTICE: PracticePart = PracticePart;

static SPEC: Spec = Spec {
    id: "practice",
    label: "Practice",
    summary: "Your topics, and the cards and cases in them, with your answers and how they \
              were marked. Pictures and recordings kept in Files are not copied.",
    format: "JSON, one file for the topics and one for the cards and cases",
    media: false,
    imports: true,
};

const TOPICS: &str = "topics.json";
const ITEMS: &str = "items.json";

/// The records in the list at `name`. One that cannot be read is named in the
/// report and the rest still come.
fn read<T: DeserializeOwned>(src: &Part<'_>, name: &str, report: &mut Report) -> Vec<T> {
    let Some(text) = src.text(name) else { return Vec::new() };
    let values: Vec<serde_json::Value> = match serde_json::from_str(text) {
        Ok(values) => values,
        Err(e) => {
            report.problem(name, e);
            return Vec::new();
        }
    };
    let mut records = Vec::with_capacity(values.len());
    for value in values {
        match serde_json::from_value(value) {
            Ok(record) => records.push(record),
            Err(e) => report.problem(name, e),
        }
    }
    records
}

impl Portable for PracticePart {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn tally(&self, store: &dyn JournalStore) -> Result<Option<u64>> {
        let Some(practice) = store.practice() else { return Ok(None) };
        let topics = practice.list_practice_topics()?.len();
        let items = practice.list_practice_items(&PracticeQuery::default())?.len();
        Ok(Some((topics + items) as u64))
    }

    fn export(&self, store: &dyn JournalStore, out: &mut Files<'_>, _opts: &Options) -> Result<()> {
        let Some(practice) = store.practice() else { return Ok(()) };
        let topics = practice.list_practice_topics()?;
        if !topics.is_empty() {
            let json = serde_json::to_string_pretty(&topics)?;
            out.records(TOPICS, json, topics.len() as u64)?;
        }
        let items = practice.list_practice_items(&PracticeQuery::default())?;
        if !items.is_empty() {
            let json = serde_json::to_string_pretty(&items)?;
            out.records(ITEMS, json, items.len() as u64)?;
        }
        Ok(())
    }

    fn import(&self, store: &dyn JournalStore, src: &Part<'_>, mode: Mode) -> Result<Report> {
        let mut report = Report::new(SPEC.id);
        let Some(practice) = store.practice() else {
            report.problem(SPEC.label, "this vault's backend does not store practice");
            return Ok(report);
        };

        // Topics first, so that every item finds the one it is in.
        let existing = practice.list_practice_topics()?;
        for incoming in read::<PracticeTopic>(src, TOPICS, &mut report) {
            let current = existing.iter().find(|t| t.id == incoming.id).cloned();
            let mut landing = land(current, || incoming.clone(), mode);
            let Some(topic) = landing.as_mut() else {
                report.landed(&landing);
                continue;
            };
            *topic = incoming;
            topic.updated_at = jiff::Timestamp::now();
            if let Err(e) = topic.validate() {
                report.problem(TOPICS, e);
                continue;
            }
            practice.put_practice_topic(topic)?;
            report.landed(&landing);
        }

        let topics: HashSet<PracticeTopicId> =
            practice.list_practice_topics()?.iter().map(|t| t.id).collect();
        let existing = practice.list_practice_items(&PracticeQuery::default())?;
        for mut incoming in read::<PracticeItem>(src, ITEMS, &mut report) {
            incoming.topic_id = incoming.topic_id.filter(|id| topics.contains(id));
            let current = existing.iter().find(|i| i.id == incoming.id).cloned();
            let mut landing = land(current, || incoming.clone(), mode);
            let Some(item) = landing.as_mut() else {
                report.landed(&landing);
                continue;
            };
            *item = incoming;
            item.updated_at = jiff::Timestamp::now();
            if let Err(e) = item.validate() {
                report.problem(ITEMS, e);
                continue;
            }
            practice.put_practice_item(item)?;
            if let Some(catalog) = store.files() {
                catalog.set_refs(&RefOwner::new(RefKind::PracticeItem, item.id), &item.files())?;
            }
            report.landed(&landing);
        }
        Ok(report)
    }
}
