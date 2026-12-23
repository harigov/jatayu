//! Observations: one sealed row for each event an app measured. See
//! `jatayu_core::store::observations` for what is in the clear and why.
//!
//! Not a [`Record`](crate::record::Record): its key is the record it was made
//! from, not an id of its own.

use jatayu_core::error::Result;
use jatayu_core::measure::{Observation, ObservationQuery, Origin, Projection, observation_aad};
use jatayu_core::store::observations::ObservationStore;

use crate::conn::{Sql, SqlExt, Where};
use crate::{SqlStore, to_us, vals};

impl SqlStore {
    /// Do what saving a record does to its observation, inside the
    /// transaction the record is saved in.
    pub(crate) fn project_in_tx(
        &self,
        tx: &mut dyn Sql,
        origin: &Origin,
        projection: &Projection,
    ) -> Result<()> {
        match projection {
            Projection::Leave => Ok(()),
            Projection::Clear => forget_observation(tx, origin),
            Projection::Write(observation) => self.put_observation_in_tx(tx, observation),
        }
    }

    fn put_observation_in_tx(&self, tx: &mut dyn Sql, o: &Observation) -> Result<()> {
        let key = o.origin.key();
        let data = self.seal(&observation_aad(&key), o)?;
        tx.execute(
            "INSERT INTO observations (id, app, local_date, at_us, data)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET app = ?2, local_date = ?3, at_us = ?4, data = ?5",
            &vals![key, o.app().to_string(), o.local_date.to_string(), to_us(o.at), data],
        )?;
        Ok(())
    }
}

pub(crate) fn forget_observation(tx: &mut dyn Sql, origin: &Origin) -> Result<()> {
    tx.execute("DELETE FROM observations WHERE id = ?1", &vals![origin.key()])?;
    Ok(())
}

impl ObservationStore for SqlStore {
    fn list_observations(&self, query: &ObservationQuery) -> Result<Vec<Observation>> {
        let mut w = Where::new();
        if let Some(from) = query.from {
            w = w.gte("local_date", from.to_string());
        }
        if let Some(to) = query.to {
            w = w.lte("local_date", to.to_string());
        }
        if let Some(app) = &query.app {
            w = w.eq("app", app.clone());
        }
        let (where_sql, args) = w.finish();
        let sql = format!("SELECT id, data FROM observations WHERE {where_sql} ORDER BY at_us, id");
        let rows = self.read().records(&sql, &args)?;
        let mut out = Vec::with_capacity(rows.len());
        for (key, sealed) in rows {
            // Opened first, so a row that will not open (a damaged vault) is
            // still an error; one that opens and does not read is a later
            // version's.
            let plain = self.cipher.open(&observation_aad(&key), &sealed)?;
            match serde_json::from_slice(&plain) {
                Ok(observation) => out.push(observation),
                Err(e) => {
                    tracing::warn!(%e, "an observation this version cannot read was left out")
                }
            }
        }
        Ok(out)
    }

    fn get_observation(&self, origin: &Origin) -> Result<Option<Observation>> {
        let key = origin.key();
        let sealed = self
            .read()
            .sealed("SELECT data FROM observations WHERE id = ?1", &vals![key.clone()])?;
        sealed.map(|sealed| self.unseal(&observation_aad(&key), &sealed)).transpose()
    }

    fn put_observation(&self, observation: &Observation) -> Result<()> {
        let mut conn = self.write();
        let mut tx = conn.begin()?;
        self.put_observation_in_tx(tx.as_mut(), observation)?;
        tx.commit()
    }

    fn delete_observation(&self, origin: &Origin) -> Result<()> {
        let mut conn = self.write();
        let mut tx = conn.begin()?;
        forget_observation(tx.as_mut(), origin)?;
        tx.commit()
    }
}
