//! What the prompts that learn have learned, and the cases they learn from --
//! `jatayu_core::learning`. Which prompt a row is for and when a case happened
//! are in the clear; what was made, what became of it and every line are not.
//!
//! A [`Learned`] is not a [`Record`]: its key is its prompt, not an id of its
//! own, so its two statements are written here.

use jatayu_core::error::Result;
use jatayu_core::id::LearningCaseId;
use jatayu_core::learning::{Learnable, Learned, LearningCase, learned_aad, learning_case_aad};
use jiff::Timestamp;

use crate::conn::{SqlExt, ToValue, Value};
use crate::record::Record;
use crate::{SqlStore, to_us, vals};

impl Record for LearningCase {
    const TABLE: &'static str = "learning_cases";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("prompt", self.prompt.as_str().to_string().to_value()),
            ("at_us", to_us(self.at).to_value()),
        ]
    }
}

impl SqlStore {
    pub(crate) fn read_learned(&self, prompt: Learnable) -> Result<Option<Learned>> {
        let sealed = self.read().sealed(
            "SELECT data FROM learned_sections WHERE prompt = ?1",
            &vals![prompt.as_str().to_string()],
        )?;
        sealed.map(|sealed| self.unseal(&learned_aad(prompt), &sealed)).transpose()
    }

    pub(crate) fn write_learned(&self, learned: &Learned) -> Result<()> {
        let data = self.seal(&learned_aad(learned.prompt), learned)?;
        self.write().execute(
            "INSERT INTO learned_sections (prompt, data) VALUES (?1, ?2)
             ON CONFLICT (prompt) DO UPDATE SET data = ?2",
            &vals![learned.prompt.as_str().to_string(), data],
        )?;
        Ok(())
    }

    pub(crate) fn read_learning_cases(
        &self,
        prompt: Learnable,
        since: Option<Timestamp>,
    ) -> Result<Vec<LearningCase>> {
        let rows = self.read().records(
            "SELECT id, data FROM learning_cases WHERE prompt = ?1 AND at_us >= ?2
             ORDER BY at_us, id",
            &vals![prompt.as_str().to_string(), since.map_or(i64::MIN, to_us)],
        )?;
        self.collect(rows, learning_case_aad)
    }

    pub(crate) fn write_learning_case(&self, case: &LearningCase) -> Result<()> {
        self.upsert(case)
    }

    pub(crate) fn remove_learning_case(&self, id: LearningCaseId) -> Result<()> {
        self.delete_by_id::<LearningCase>(id)?;
        Ok(())
    }

    pub(crate) fn remove_learning_cases_before(&self, before: Timestamp) -> Result<u64> {
        self.write().execute("DELETE FROM learning_cases WHERE at_us < ?1", &vals![to_us(before)])
    }
}
