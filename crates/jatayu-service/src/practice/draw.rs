//! Drawing the page a card or a case asked for, once its words are in use.
//!
//! The page is kept in Files and pointed at: from every answer of a card,
//! since the same picture explains all of them, or from a case's brief. One
//! that cannot be drawn is given up on without a word, because nothing is
//! missing that was promised.

use jatayu_core::files::FileOrigin;
use jatayu_core::practice::{
    MAX_MEDIA, MAX_SKILL_BYTES, PracticeBody, PracticeContent, PracticeMedia, PracticeMediaKind,
    PracticeWork, clip,
};
use serde::Deserialize;

use super::task::{Desk, Trouble};
use super::{Subject, prompts};
use crate::error::{CommandError, codes};
use crate::illustrate::MAX_SOURCE_BYTES;

/// The folder under Files that Practice's pages are kept in.
const FOLDER: &str = "Practice";

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    title: String,
    html: String,
    #[serde(default)]
    alt: String,
}

pub(super) async fn page(desk: &Desk<'_>, subject: &Subject) -> Result<(), Trouble> {
    let (wanted, words) = match &subject.item.body {
        PracticeBody::Card(card) => {
            let mut words = card.statement.clone();
            for question in &card.questions {
                words.push_str("\n\n");
                words.push_str(&question.answer.text);
            }
            (card.wanted.as_ref(), words)
        }
        PracticeBody::Case(case) => (case.wanted.as_ref(), case.brief.in_words()),
        PracticeBody::Gaps(_) | PracticeBody::Import(_) | PracticeBody::Set(_) => {
            (None, String::new())
        }
    };
    let Some(wanted) = wanted.filter(|_| desk.vault.supports_files()) else {
        return attach(desk, subject, None).await;
    };

    let page: Page = desk.ask(prompts::page(&wanted.what, &words)).await?;
    if page.html.trim().is_empty() || page.html.len() > MAX_SOURCE_BYTES {
        return Err(Trouble::Again(CommandError::new(
            codes::QUICK,
            "the page was empty or too large",
        )));
    }
    let title =
        if page.title.trim().is_empty() { subject.item.title() } else { page.title.clone() };
    // Words for whoever cannot see it; what was asked for says the same.
    let mut alt = page.alt.trim().to_string();
    if alt.is_empty() {
        alt = wanted.what.clone();
    }
    clip(&mut alt, MAX_SKILL_BYTES * 4);
    let document = crate::images::page_document(&title, &page.html)?;
    let file = crate::images::keep_page(
        desk.svc,
        desk.vault,
        document,
        &title,
        &alt,
        FileOrigin::Assistant,
        Some(FOLDER),
    )
    .await?;
    let media = PracticeMedia {
        file_id: file.id,
        kind: PracticeMediaKind::Page,
        alt,
        from: None,
        to: None,
    };
    attach(desk, subject, Some(media)).await
}

/// Put the page where it belongs, if there is one, and be done with the work.
async fn attach(
    desk: &Desk<'_>,
    subject: &Subject,
    media: Option<PracticeMedia>,
) -> Result<(), Trouble> {
    desk.write(subject.item.id, PracticeWork::Draw, move |item| {
        item.work = None;
        let put = |content: &mut PracticeContent| {
            if let Some(media) = &media
                && content.media.len() < MAX_MEDIA
            {
                content.media.push(media.clone());
            }
        };
        match &mut item.body {
            PracticeBody::Card(card) => {
                card.wanted = None;
                card.questions.iter_mut().for_each(|q| put(&mut q.answer));
            }
            PracticeBody::Case(case) => {
                case.wanted = None;
                put(&mut case.brief);
            }
            PracticeBody::Gaps(_) | PracticeBody::Import(_) | PracticeBody::Set(_) => {}
        }
        Ok(())
    })
    .await
    .map(drop)
}

#[cfg(test)]
mod tests {
    use jatayu_core::practice::{PagePlace, PracticeQuestion, Rung, WantedPage};
    use serde_json::json;

    use super::*;
    use crate::practice::task::Tries;
    use crate::practice::task::tests::{Bench, Scripted, a_card};

    #[tokio::test]
    async fn a_page_is_kept_and_put_with_every_answer() {
        let bench = Bench::new();
        let folder = bench.dir.path().join("files");
        assert!(bench.vault.set_up_files_folder(Some(&folder)).unwrap().is_available());
        let mut card = a_card();
        let drawn = card.card_mut().unwrap();
        drawn.wanted = Some(WantedPage { place: PagePlace::Answer, what: "Its states.".into() });
        drawn.questions = [Rung::Recall, Rung::Explain]
            .map(|rung| PracticeQuestion {
                rung,
                ask: PracticeContent::text("What?"),
                answer: PracticeContent::text("That."),
                mistakes: Vec::new(),
            })
            .to_vec();
        let card = bench.add(card, Some(PracticeWork::Draw));
        let asker = Scripted::new([json!({ "title": "States", "html": "<p>Ready</p>" })]);
        bench.pass(&asker, &mut Tries::default()).await;

        let after = bench.item(card.id);
        assert_eq!(after.work, None);
        let drawn = after.card().unwrap();
        assert!(drawn.wanted.is_none());
        for question in &drawn.questions {
            assert_eq!(question.answer.media.len(), 1);
            assert_eq!(question.answer.media[0].alt, "Its states.");
        }
        assert!(bench.vault.file(after.files()[0]).is_ok());
    }
}
