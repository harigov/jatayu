//! Custom cards, one JSON file each.
//!
//! ```text
//!   cards/
//!     Morning-quote-9f2a1c0d.json
//! ```
//!
//! A card is HTML with a name and a few facts about it, and has to come back
//! exactly as it was written. JSON holds them apart without a rule about where
//! one stops, which a single HTML file would need.
//!
//! The pages of cards are not exported: which cards are on Home is how one
//! vault was arranged, not something in it. So a card that is imported is under
//! Your own in Add a card, and on no page. Its pictures are in Files, which has
//! no part yet, and show again where the vault has them.

use crate::text::safe_name;
use crate::{Files, Mode, Options, Part, Portable, Report, Spec, land};
use jatayu_core::Result;
use jatayu_core::board::custom::CustomCard;
use jatayu_core::files::{RefKind, RefOwner};
use jatayu_core::store::JournalStore;

pub struct CardsPart;
pub static CARDS: CardsPart = CardsPart;

static SPEC: Spec = Spec {
    id: "cards",
    label: "Custom cards",
    summary: "The cards you made in HTML and CSS. Pictures in them are in Files, and are not \
              included.",
    format: "JSON, one file per card",
    media: false,
    imports: true,
};

impl Portable for CardsPart {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn tally(&self, store: &dyn JournalStore) -> Result<Option<u64>> {
        Ok(Some(store.custom_cards()?.len() as u64))
    }

    fn export(&self, store: &dyn JournalStore, out: &mut Files<'_>, _opts: &Options) -> Result<()> {
        for card in store.custom_cards()? {
            let name = format!("{}-{}.json", safe_name(&card.name), card.id.short());
            out.records(&name, serde_json::to_string_pretty(&card)?, 1)?;
        }
        Ok(())
    }

    fn import(&self, store: &dyn JournalStore, src: &Part<'_>, mode: Mode) -> Result<Report> {
        let mut report = Report::new(SPEC.id);
        let existing = store.custom_cards()?;
        for (name, source) in src.documents(".json") {
            let arriving: CustomCard = match serde_json::from_str(source) {
                Ok(card) => card,
                Err(e) => {
                    report.problem(name, e);
                    continue;
                }
            };
            if let Err(e) = arriving.validate() {
                report.problem(name, e);
                continue;
            }
            let current = existing.iter().find(|card| card.id == arriving.id).cloned();
            let mut landing = land(current, || arriving.clone(), mode);
            if let Some(card) = landing.as_mut() {
                *card = arriving;
                store.put_custom_card(card)?;
                if let Some(catalog) = store.files() {
                    catalog
                        .set_refs(&RefOwner::new(RefKind::CustomCard, card.id), &card.files())?;
                }
            }
            report.landed(&landing);
        }
        Ok(report)
    }
}
