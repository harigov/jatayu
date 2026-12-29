//! What happened -- `jatayu_core::activity`. When, what sort of thing and
//! whether it failed are in the clear, so that a view reads its own rows a
//! page at a time; what, by whom and on which device are not.

use jatayu_core::activity::{
    Activity, ActivityBook, ActivityCursor, ActivityKind, activity_aad, activity_book_aad,
};
use jatayu_core::error::Result;
use jatayu_core::id::ActivityId;
use jiff::Timestamp;

use crate::conn::{SqlExt, ToValue, Value};
use crate::record::Record;
use crate::{SqlStore, to_us, vals};

impl Record for Activity {
    const TABLE: &'static str = "activity";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("at_us", to_us(self.at).to_value()),
            ("kind", self.kind.as_str().to_string().to_value()),
            ("failed", self.failed().to_value()),
        ]
    }
}

impl SqlStore {
    pub(crate) fn read_activities(
        &self,
        kinds: &[ActivityKind],
        failed: bool,
        after: Option<ActivityCursor>,
        limit: u32,
    ) -> Result<Vec<Activity>> {
        let mut args: Vec<Value> = Vec::new();
        let mut wanted: Vec<String> = Vec::new();
        if !kinds.is_empty() {
            let slots = kinds.iter().map(|kind| {
                args.push(kind.as_str().to_string().to_value());
                format!("?{}", args.len())
            });
            let slots = slots.collect::<Vec<_>>().join(", ");
            wanted.push(format!("kind IN ({slots})"));
        }
        if failed {
            args.push(true.to_value());
            wanted.push(format!("failed = ?{}", args.len()));
        }
        if let Some(after) = after {
            args.push(to_us(after.at).to_value());
            let at = args.len();
            args.push(after.id.to_string().to_value());
            wanted.push(format!("(at_us < ?{at} OR (at_us = ?{at} AND id < ?{}))", args.len()));
        }
        let wanted = match wanted.is_empty() {
            true => String::new(),
            false => format!("WHERE {}", wanted.join(" AND ")),
        };
        let sql = format!(
            "SELECT id, data FROM activity {wanted} ORDER BY at_us DESC, id DESC LIMIT {limit}"
        );
        let rows = self.read().records(&sql, &args)?;
        self.collect(rows, activity_aad)
    }

    pub(crate) fn read_activity(&self, id: ActivityId) -> Result<Option<Activity>> {
        let sealed = self
            .read()
            .sealed("SELECT data FROM activity WHERE id = ?1", &vals![id.to_string()])?;
        sealed.map(|sealed| self.unseal(&activity_aad(id), &sealed)).transpose()
    }

    pub(crate) fn write_activity(&self, row: &Activity) -> Result<()> {
        self.upsert(row)
    }

    pub(crate) fn remove_activity(
        &self,
        before: Option<Timestamp>,
        spare: Option<ActivityKind>,
    ) -> Result<u64> {
        self.write().execute(
            "DELETE FROM activity WHERE at_us < ?1 AND kind <> ?2",
            &vals![
                before.map_or(i64::MAX, to_us),
                spare.map(ActivityKind::as_str).unwrap_or_default().to_string()
            ],
        )
    }

    pub(crate) fn read_activity_book(&self) -> Result<ActivityBook> {
        Ok(self.get_singleton("activity_book", &activity_book_aad())?.unwrap_or_default())
    }

    pub(crate) fn write_activity_book(&self, book: &ActivityBook) -> Result<()> {
        self.put_singleton("activity_book", &activity_book_aad(), book)
    }
}
