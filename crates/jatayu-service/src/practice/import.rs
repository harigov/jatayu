//! Bringing cards and cases in: from a file another program wrote, or read out
//! of a chapter of a document.
//!
//! Cards brought in wait until somebody begins them, so a book does not fill
//! the next session by itself. Cases are ready to be done.

use std::ops::Range;

use jatayu_core::documents::{DocText, Rendered};
use jatayu_core::practice::draft::{CardDraft, CaseDraft, DraftFile};
use jatayu_core::practice::{
    CardState, ImportMakes, PracticeBody, PracticeCard, PracticeImport, PracticeItem, PracticeLink,
    PracticeOrigin, PracticeSource, PracticeWork,
};
use jatayu_core::{FileId, PracticeTopicId, Vault};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::task::{Desk, Trouble};
use super::{Subject, prompts};
use crate::error::{CommandError, codes};
use crate::service::blocking;

/// The most of a document that is read in one go, in characters.
const READ_CHARS: usize = 60_000;

/// What an import brought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeImported {
    pub cards: u32,
    pub cases: u32,
}

/// Bring in the cards and cases written in `text`, all of them or, when one of
/// them will not do, none. Blocking.
pub fn text(
    vault: &Vault,
    topic: Option<PracticeTopicId>,
    text: &str,
    now: Timestamp,
) -> jatayu_core::Result<PracticeImported> {
    let file = DraftFile::parse(text)?;
    let skills = match topic {
        Some(id) => vault.practice_topic(id)?.skills,
        None => Vec::new(),
    };
    let imported =
        PracticeImported { cards: file.cards.len() as u32, cases: file.cases.len() as u32 };
    let mut items = Vec::new();
    for draft in file.cards {
        items.push(waiting(draft.into_card()?, topic, "a file", now));
    }
    for draft in file.cases {
        items.push(ready(draft, &skills, topic, "a file", now)?);
    }
    items.iter().try_for_each(PracticeItem::validate)?;
    items.iter().try_for_each(|item| vault.add_practice_item(item))?;
    Ok(imported)
}

/// A card that has come from `from`, not yet begun.
fn waiting(
    mut card: PracticeCard,
    topic: Option<PracticeTopicId>,
    from: &str,
    now: Timestamp,
) -> PracticeItem {
    card.state = CardState::Waiting;
    PracticeItem::new(
        topic,
        PracticeOrigin::Imported { from: from.to_string() },
        PracticeBody::Card(card),
        now,
    )
}

/// A case that has come from `from`, ready to be done.
fn ready(
    draft: CaseDraft,
    skills: &[String],
    topic: Option<PracticeTopicId>,
    from: &str,
    now: Timestamp,
) -> jatayu_core::Result<PracticeItem> {
    let case = draft.into_case(skills)?;
    let work = case.wanted.is_some().then_some(PracticeWork::Draw);
    let mut item = PracticeItem::new(
        topic,
        PracticeOrigin::Imported { from: from.to_string() },
        PracticeBody::Case(case),
        now,
    );
    item.work = work;
    Ok(item)
}

#[derive(Deserialize)]
struct Cards {
    cards: Vec<CardDraft>,
}

#[derive(Deserialize)]
struct Cases {
    cases: Vec<CaseDraft>,
}

/// Read a chapter into cards or cases, and be done with the import.
pub(super) async fn chapter(
    desk: &Desk<'_>,
    subject: &Subject,
    import: &PracticeImport,
) -> Result<(), Trouble> {
    let doc = read(desk, import.file_id).await?;
    let (range, passage) = part(&doc, import.section)?;
    let label = subject.item.title();
    let (topic, now) = (subject.item.topic_id, desk.svc.now());
    let items = match import.make {
        ImportMakes::Cards => {
            let read: Cards = desk.ask(prompts::chapter_cards(subject, &label, &passage)).await?;
            if read.cards.is_empty() {
                return Err(Trouble::Refused(
                    "Nothing worth keeping as a card was found in that part.",
                ));
            }
            read.cards
                .into_iter()
                .filter_map(|draft| draft.into_card().ok())
                .map(|mut card| {
                    card.source =
                        Some(source(&doc, import.file_id, &label, range.clone(), &card.passage));
                    waiting(card, topic, &label, now)
                })
                .collect::<Vec<_>>()
        }
        ImportMakes::Cases => {
            let read: Cases = desk.ask(prompts::chapter_cases(subject, &label, &passage)).await?;
            if read.cases.is_empty() {
                return Err(Trouble::Refused("No case was found in that part."));
            }
            read.cases
                .into_iter()
                .map(|draft| CaseDraft {
                    mode: "decide".into(),
                    counterpart: None,
                    picture: String::new(),
                    ..draft
                })
                .filter_map(|draft| ready(draft, subject.skills(), topic, &label, now).ok())
                .map(|mut item| {
                    item.unseen = true;
                    item
                })
                .collect()
        }
    };
    if items.is_empty() {
        return Err(Trouble::Again(CommandError::new(codes::QUICK, "nothing in it would do")));
    }
    keep(desk, subject, &label, import.make, items).await
}

/// Add what was read and throw the import away, unless it has been deleted
/// meanwhile.
async fn keep(
    desk: &Desk<'_>,
    subject: &Subject,
    label: &str,
    makes: ImportMakes,
    items: Vec<PracticeItem>,
) -> Result<(), Trouble> {
    let id = subject.item.id;
    let count = items.len();
    // The import itself is gone once it has been read, so the notice leads to
    // what it brought.
    let first = items.first().map_or(id, |item| item.id);
    let kept = desk
        .read(move |vault| {
            match vault.practice_item(id) {
                Ok(item) if item.work == Some(PracticeWork::Prepare) => {}
                Ok(_) | Err(jatayu_core::Error::NotFound { .. }) => return Ok(false),
                Err(e) => return Err(e.into()),
            }
            items.iter().try_for_each(|item| vault.add_practice_item(item))?;
            vault.discard_practice_item(id)?;
            Ok(true)
        })
        .await?;
    if kept {
        desk.changed();
        let brought = match (makes, count) {
            (ImportMakes::Cards, 1) => "1 card".to_string(),
            (ImportMakes::Cases, 1) => "1 case".to_string(),
            (ImportMakes::Cards, _) => format!("{count} cards"),
            (ImportMakes::Cases, _) => format!("{count} cases"),
        };
        desk.tell(first, format!("{label} brought {brought}"));
    }
    Ok(())
}

/// The document's words, parsed if they have not been.
pub(super) async fn read(
    desk: &Desk<'_>,
    file: FileId,
) -> Result<std::sync::Arc<DocText>, Trouble> {
    let (svc, vault) = (desk.svc.clone(), desk.vault.clone());
    let read = blocking(move || {
        let file = match vault.file(file) {
            Ok(file) => file,
            Err(jatayu_core::Error::NotFound { .. }) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok(Some(svc.documents()?.text(&vault, &file)?))
    })
    .await?;
    read.ok_or(Trouble::Refused("That file is no longer in Files, so there is nothing to read."))
}

/// The blocks asked for and their words, when there are some and not too many.
fn part(doc: &DocText, section: Option<u32>) -> Result<(Range<usize>, String), Trouble> {
    let (range, rendered) = words(doc, section, READ_CHARS)?;
    if rendered.truncated {
        return Err(Trouble::Refused(
            "That is too long to read in one go; delete this and import a smaller section.",
        ));
    }
    Ok((range, rendered.text))
}

/// The blocks asked for and as many of their words as `chars` allows.
pub(super) fn words(
    doc: &DocText,
    section: Option<u32>,
    chars: usize,
) -> Result<(Range<usize>, Rendered), Trouble> {
    let range = match section {
        Some(section) => doc.section_blocks(section as usize),
        None => 0..doc.blocks.len(),
    };
    let rendered = doc.render(range.clone(), chars);
    if rendered.text.trim().is_empty() {
        return Err(Trouble::Refused("There are no words to read in that part."));
    }
    Ok((range, rendered))
}

/// Where in the document a card came from: the block that holds the words it
/// quotes, or where the part begins.
fn source(
    doc: &DocText,
    file: FileId,
    label: &str,
    range: Range<usize>,
    passage: &str,
) -> PracticeSource {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    // The opening of the quote is enough to find it, and survives a passage
    // that runs on into the next block.
    let quoted: String = words(passage).chars().take(60).collect();
    let block = (!quoted.is_empty())
        .then(|| range.clone().find(|at| words(&doc.blocks[*at].text).contains(&quoted)))
        .flatten()
        .unwrap_or(range.start);
    PracticeSource { label: label.to_string(), link: Some(place(doc, file, block)) }
}

/// A place in a document, to be opened at.
pub(super) fn place(doc: &DocText, file: FileId, block: usize) -> PracticeLink {
    let at = doc.blocks.get(block);
    PracticeLink::File {
        id: file,
        page: at.map(|at| at.page),
        block: u32::try_from(block).ok(),
        seconds: at.and_then(|at| at.at_ms).map(|ms| ms as f64 / 1000.0),
    }
}

#[cfg(test)]
mod tests {
    use jatayu_core::files::{FileOrigin, ImportOptions};
    use jatayu_core::practice::CaseMode;
    use serde_json::json;

    use super::*;
    use crate::practice::task::Tries;
    use crate::practice::task::tests::{Bench, Scripted, item};

    const CARD: &str = r#"{"ask":"What is a fermata?","answer":"A held note."}"#;
    const CASE: &str =
        r#"{"title":"The offer","brief":"Sell?","guide":"Ask why.","judgedOn":["Asks"]}"#;

    #[test]
    fn a_file_brings_cards_that_wait_and_cases_that_are_ready() {
        let bench = Bench::new();
        let now = Timestamp::now();
        let both = format!(r#"{{"cards":[{CARD}],"cases":[{CASE}]}}"#);
        let brought = text(&bench.vault, None, &both, now).unwrap();
        assert_eq!(brought, PracticeImported { cards: 1, cases: 1 });
        let cards = format!("[{CARD}]");
        assert_eq!(text(&bench.vault, None, &cards, now).unwrap().cards, 1);
        let cases = format!(r#"{{"cases":[{CASE}]}}"#);
        assert_eq!(text(&bench.vault, None, &cases, now).unwrap().cases, 1);
        let items = bench.items();
        assert_eq!(items.len(), 4);
        for item in &items {
            match &item.body {
                PracticeBody::Card(card) => assert_eq!(card.state, CardState::Waiting),
                _ => assert!(item.case().is_some()),
            }
        }

        assert!(text(&bench.vault, None, "not a file", now).is_err());
        let half = format!(r#"{{"cards":[{CARD}],"cases":[{{}}]}}"#);
        assert!(text(&bench.vault, None, &half, now).is_err());
        assert_eq!(bench.items().len(), 4, "nothing of a file that will not do");
    }

    fn import(bench: &Bench, chapter: &str, make: ImportMakes) -> PracticeItem {
        let folder = bench.dir.path().join("files");
        assert!(bench.vault.set_up_files_folder(Some(&folder)).unwrap().is_available());
        let options =
            ImportOptions { encrypted: Some(false), ..ImportOptions::new(FileOrigin::Files) };
        let file = bench.vault.import_bytes(chapter.as_bytes(), "book.md", &options).unwrap();
        let import =
            PracticeImport { file_id: file.id, section: None, label: "A book".into(), make };
        bench.add(item(PracticeBody::Import(import)), Some(PracticeWork::Prepare))
    }

    #[tokio::test]
    async fn a_chapter_becomes_cards_and_the_import_goes() {
        let bench = Bench::new();
        let chapter = "# Futures\n\nNothing much.\n\nA future does nothing until polled.\n";
        import(&bench, chapter, ImportMakes::Cards);
        let asker = Scripted::new([json!({ "cards": [{
            "statement": "Futures are lazy.",
            "passage": "A future does nothing until polled.",
            "ask": "When does a future run?",
            "answer": "When it is polled.",
        }] })]);
        bench.pass(&asker, &mut Tries::default()).await;

        let items = bench.items();
        assert_eq!(items.len(), 1);
        let card = items[0].card().unwrap();
        assert_eq!(card.state, CardState::Waiting);
        assert_eq!(items[0].work, None);
        let source = card.source.as_ref().unwrap();
        assert_eq!(source.label, "A book");
        assert!(matches!(source.link, Some(PracticeLink::File { block: Some(2), .. })));
    }

    #[tokio::test]
    async fn a_casebook_gives_decisions_whatever_else_the_model_adds() {
        let bench = Bench::new();
        import(&bench, "Somebody wants to buy the company.\n", ImportMakes::Cases);
        let asker = Scripted::new([json!({ "cases": [{
            "title": "The offer",
            "brief": "Somebody wants to buy the company.",
            "facts": [{ "label": "money left", "body": "Nine months." }],
            "guide": "Ask about the runway first.",
            "judgedOn": ["Asks before deciding"],
            "counterpart": { "name": "Sam", "who": "", "wants": "", "hides": "" },
            "picture": "The nine months that are left.",
        }] })]);
        bench.pass(&asker, &mut Tries::default()).await;

        let items = bench.items();
        let case = items[0].case().unwrap();
        assert_eq!((items.len(), case.mode, case.facts.len()), (1, CaseMode::Decide, 1));
        assert!(case.counterpart.is_none() && case.wanted.is_none());
        let offered = asker.asked()[0].schema.to_string();
        assert!(!offered.contains("counterpart") && !offered.contains("picture"));
    }

    #[tokio::test]
    async fn a_part_with_nothing_or_too_much_in_it_says_so() {
        let bench = Bench::new();
        let empty = import(&bench, "Some words.\n", ImportMakes::Cards);
        bench.pass(&Scripted::new([json!({ "cards": [] })]), &mut Tries::default()).await;
        assert!(bench.item(empty.id).failure.is_some());

        let chapter = "A long line of words.\n\n".repeat(4_000);
        let long = import(&bench, &chapter, ImportMakes::Cards);
        let asker = Scripted::default();
        bench.pass(&asker, &mut Tries::default()).await;
        assert!(bench.item(long.id).failure.unwrap().contains("smaller section"));
        assert!(asker.asked().is_empty());
    }
}
