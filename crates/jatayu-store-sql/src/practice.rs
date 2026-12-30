//! Practice: topics, and the cards, cases, rounds of questions, chapters and
//! sets in them.
//!
//! Which topic an item is in, its kind and whether a model has work to do on
//! it are pushed down to SQL; `PracticeQuery::apply` finishes the job, so the
//! order is the one every backend shares.
//!
//! A topic's delete takes its items with it in one transaction, because an
//! item left naming a topic that is gone would be on no page.

use jatayu_core::error::Result;
use jatayu_core::id::{PracticeItemId, PracticeTopicId};
use jatayu_core::practice::{PracticeItem, PracticeTopic};
use jatayu_core::store::practice::{
    PracticeQuery, PracticeStore, practice_item_aad, practice_topic_aad,
};

use crate::conn::{SqlExt, ToValue, Value, Where};
use crate::record::Record;
use crate::{SqlStore, to_us, vals};

impl Record for PracticeTopic {
    const TABLE: &'static str = "practice_topics";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("created_us", to_us(self.created_at).to_value()),
            ("updated_us", to_us(self.updated_at).to_value()),
        ]
    }
}

impl Record for PracticeItem {
    const TABLE: &'static str = "practice_items";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("topic_id", self.topic_id.map(|id| id.to_string()).to_value()),
            ("kind", self.kind().as_str().to_value()),
            ("work", self.work.map(|work| work.as_str().to_string()).to_value()),
            ("created_us", to_us(self.created_at).to_value()),
            ("updated_us", to_us(self.updated_at).to_value()),
        ]
    }
}

impl PracticeStore for SqlStore {
    fn list_practice_topics(&self) -> Result<Vec<PracticeTopic>> {
        let rows = self
            .read()
            .records("SELECT id, data FROM practice_topics ORDER BY created_us, id", &[])?;
        self.collect(rows, practice_topic_aad)
    }

    fn get_practice_topic(&self, id: PracticeTopicId) -> Result<PracticeTopic> {
        self.get(id)
    }

    fn put_practice_topic(&self, topic: &PracticeTopic) -> Result<()> {
        self.upsert(topic)
    }

    fn delete_practice_topic(&self, id: PracticeTopicId) -> Result<()> {
        let mut conn = self.write();
        let mut tx = conn.begin()?;
        tx.execute("DELETE FROM practice_items WHERE topic_id = ?1", &vals![id.to_string()])?;
        tx.execute("DELETE FROM practice_topics WHERE id = ?1", &vals![id.to_string()])?;
        tx.commit()
    }

    fn list_practice_items(&self, query: &PracticeQuery) -> Result<Vec<PracticeItem>> {
        let mut w = Where::new();
        if query.unsorted {
            w = w.is_null("topic_id");
        } else if let Some(topic) = query.topic_id {
            w = w.eq("topic_id", topic.to_string());
        }
        if !query.kinds.is_empty() {
            w = w.in_list("kind", query.kinds.iter().map(|k| k.as_str().to_string()));
        }
        if query.working {
            w = w.not_null("work");
        }
        let (where_sql, args) = w.finish();
        let sql = format!("SELECT id, data FROM practice_items WHERE {where_sql}");
        let rows = self.read().records(&sql, &args)?;
        Ok(query.apply(self.collect(rows, practice_item_aad)?))
    }

    fn get_practice_item(&self, id: PracticeItemId) -> Result<PracticeItem> {
        self.get(id)
    }

    fn put_practice_item(&self, item: &PracticeItem) -> Result<()> {
        self.upsert(item)
    }

    fn put_practice_items(&self, items: &[PracticeItem]) -> Result<()> {
        self.upsert_many(items)
    }

    fn delete_practice_item(&self, id: PracticeItemId) -> Result<()> {
        self.delete_by_id::<PracticeItem>(id)?;
        Ok(())
    }

    fn delete_practice_items(&self, ids: &[PracticeItemId]) -> Result<()> {
        let mut conn = self.write();
        let mut tx = conn.begin()?;
        for id in ids {
            tx.execute("DELETE FROM practice_items WHERE id = ?1", &vals![id.to_string()])?;
        }
        tx.commit()
    }
}
