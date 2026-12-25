//! Saved sessions, one JSON file each.
//!
//! ```text
//!   sessions/
//!     Evening-wind-down-9f2a1c0d.json
//! ```
//!
//! Only the lists saved to be done again. One under way is not exported: what
//! came of it is in Health, the calendar and the journal, which have parts of
//! their own. A saved workout is Health's.

use crate::text::safe_name;
use crate::{Files, Mode, Options, Part, Portable, Report, Spec, land};
use jatayu_core::Result;
use jatayu_core::sitting::SavedSession;
use jatayu_core::store::JournalStore;

pub struct SessionsPart;
pub static SESSIONS: SessionsPart = SessionsPart;

static SPEC: Spec = Spec {
    id: "sessions",
    label: "Saved sessions",
    summary: "The lists you saved to go through again, step by step.",
    format: "JSON, one file per session",
    media: false,
    imports: true,
};

impl Portable for SessionsPart {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn tally(&self, store: &dyn JournalStore) -> Result<Option<u64>> {
        Ok(Some(store.saved_sessions()?.len() as u64))
    }

    fn export(&self, store: &dyn JournalStore, out: &mut Files<'_>, _opts: &Options) -> Result<()> {
        for saved in store.saved_sessions()? {
            let name = format!("{}-{}.json", safe_name(&saved.name), saved.id.short());
            out.records(&name, serde_json::to_string_pretty(&saved)?, 1)?;
        }
        Ok(())
    }

    fn import(&self, store: &dyn JournalStore, src: &Part<'_>, mode: Mode) -> Result<Report> {
        let mut report = Report::new(SPEC.id);
        let existing = store.saved_sessions()?;
        for (name, source) in src.documents(".json") {
            let mut arriving: SavedSession = match serde_json::from_str(source) {
                Ok(saved) => saved,
                Err(e) => {
                    report.problem(name, e);
                    continue;
                }
            };
            if let Err(e) = arriving.check() {
                report.problem(name, e);
                continue;
            }
            let current = existing.iter().find(|saved| saved.id == arriving.id).cloned();
            let mut landing = land(current, || arriving.clone(), mode);
            if let Some(saved) = landing.as_mut() {
                *saved = arriving;
                store.put_saved_session(saved)?;
            }
            report.landed(&landing);
        }
        Ok(report)
    }
}
