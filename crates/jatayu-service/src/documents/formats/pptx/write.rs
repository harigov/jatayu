//! A deck written as a PowerPoint file (`.pptx`) that PowerPoint opens
//! without offering to repair it.
//!
//! The package is built as PowerPoint builds one of its own: the
//! presentation, one theme, one slide master with five layouts (title,
//! section, content, two columns, picture -- the five [`Layout`]s), a slide
//! a [`Slide`], and for slides with speaker notes a notes master (and a
//! theme of its own) and a notes page each. Every part is named in
//! `[Content_Types].xml`; slide ids start at 256, the master's at
//! 2147483648 with the layouts' after it; every shape on a slide has an id
//! of its own. [`parts`] has what does not depend on the slides, [`slide`]
//! one slide, [`text`] the words.
//!
//! A slide's shapes are placeholders of its layout *with their own
//! positions*, so a deck looks right in a program that ignores layouts
//! (and the loader, [`super::load`], finds each thing by what it is).
//!
//! The accent colour is the theme's `accent1`; a dark deck has a dark page
//! and light text in the master. A picture whose key has no bytes is left
//! out, as the contract says.

mod parts;
mod slide;
pub(super) mod text;

use jatayu_core::authoring::{DEFAULT_ACCENT, Deck, MAX_SLIDES, Pictures};

use crate::documents::formats::WriteError;
use crate::documents::formats::package::{
    Package, esc, ooxml_app_props, ooxml_core_props, ooxml_root_rels,
};
use parts::LAYOUTS;
use slide::{Media, RelKind, Rels};

/// `deck` as a PowerPoint file.
pub fn write(deck: &Deck, pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    if deck.slides.is_empty() {
        return Err(WriteError("A presentation needs at least one slide.".into()));
    }
    if deck.slides.len() > MAX_SLIDES {
        return Err(WriteError(format!("A presentation can have at most {MAX_SLIDES} slides.")));
    }
    let accent = accent_of(&deck.theme.accent);
    let dark = deck.theme.dark;
    let mut media = Media::new(pictures);

    let mut built: Vec<_> =
        deck.slides.iter().map(|s| slide::build(s, &accent, &mut media)).collect();
    let with_notes: Vec<usize> = deck
        .slides
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.notes.is_empty())
        .map(|(at, _)| at + 1)
        .collect();
    for number in &with_notes {
        built[number - 1].rels.push(RelKind::Notes(*number));
    }
    let notes = !with_notes.is_empty();

    let mut zip = Package::new();
    zip.deflated(
        "[Content_Types].xml",
        parts::content_types(deck.slides.len(), &with_notes).as_bytes(),
    )?;
    zip.deflated("_rels/.rels", ooxml_root_rels("ppt/presentation.xml").as_bytes())?;
    zip.deflated("docProps/core.xml", ooxml_core_props(&deck.title).as_bytes())?;
    zip.deflated("docProps/app.xml", ooxml_app_props().as_bytes())?;
    zip.deflated("ppt/presentation.xml", parts::presentation(deck.slides.len(), notes).as_bytes())?;
    zip.deflated(
        "ppt/_rels/presentation.xml.rels",
        parts::presentation_rels(deck.slides.len(), notes).as_bytes(),
    )?;
    zip.deflated("ppt/presProps.xml", parts::pres_props().as_bytes())?;
    zip.deflated("ppt/viewProps.xml", parts::view_props().as_bytes())?;
    zip.deflated("ppt/tableStyles.xml", parts::table_styles().as_bytes())?;
    zip.deflated("ppt/theme/theme1.xml", parts::theme(dark, &accent).as_bytes())?;
    zip.deflated("ppt/slideMasters/slideMaster1.xml", parts::master(dark, &accent).as_bytes())?;
    zip.deflated("ppt/slideMasters/_rels/slideMaster1.xml.rels", parts::master_rels().as_bytes())?;
    for (at, layout) in LAYOUTS.iter().enumerate() {
        let n = at + 1;
        zip.deflated(
            &format!("ppt/slideLayouts/slideLayout{n}.xml"),
            parts::layout(*layout).as_bytes(),
        )?;
        zip.deflated(
            &format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"),
            parts::layout_rels().as_bytes(),
        )?;
    }
    for (at, made) in built.iter().enumerate() {
        let n = at + 1;
        zip.deflated(&format!("ppt/slides/slide{n}.xml"), made.xml.as_bytes())?;
        zip.deflated(
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            slide_rels(&made.rels).as_bytes(),
        )?;
    }
    if notes {
        zip.deflated("ppt/notesMasters/notesMaster1.xml", parts::notes_master().as_bytes())?;
        zip.deflated(
            "ppt/notesMasters/_rels/notesMaster1.xml.rels",
            parts::notes_master_rels().as_bytes(),
        )?;
        zip.deflated("ppt/theme/theme2.xml", parts::theme(false, &accent).as_bytes())?;
    }
    for number in &with_notes {
        let text = &deck.slides[number - 1].notes;
        let xml = parts::notes_slide(&text::plain_paragraphs(text));
        zip.deflated(&format!("ppt/notesSlides/notesSlide{number}.xml"), xml.as_bytes())?;
        zip.deflated(
            &format!("ppt/notesSlides/_rels/notesSlide{number}.xml.rels"),
            parts::notes_slide_rels(*number).as_bytes(),
        )?;
    }
    for (name, picture) in &media.files {
        zip.stored(&format!("ppt/media/{name}"), &picture.bytes)?;
    }
    zip.finish()
}

/// The accent as six upper-case hex digits: what was asked for if it is that
/// (with or without `#`), else the default.
fn accent_of(asked: &str) -> String {
    let digits = asked.trim().trim_start_matches('#');
    if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()) {
        digits.to_ascii_uppercase()
    } else {
        DEFAULT_ACCENT.to_string()
    }
}

/// A slide's relationships part.
fn slide_rels(rels: &Rels) -> String {
    let mut out = format!(
        "{}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        parts::XML
    );
    const BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    for (id, kind) in &rels.items {
        let (suffix, target, external) = match kind {
            RelKind::Layout(n) => {
                ("slideLayout", format!("../slideLayouts/slideLayout{n}.xml"), false)
            }
            RelKind::Image(name) => ("image", format!("../media/{name}"), false),
            RelKind::Link(url) => ("hyperlink", url.clone(), true),
            RelKind::Notes(n) => ("notesSlide", format!("../notesSlides/notesSlide{n}.xml"), false),
        };
        let mode = if external { " TargetMode=\"External\"" } else { "" };
        out.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{BASE}/{suffix}\" Target=\"{}\"{mode}/>",
            esc(&target)
        ));
    }
    out.push_str("</Relationships>");
    out
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};
    use std::io::{Cursor, Read};

    use jatayu_core::authoring::{Layout, Picture, Slide, Source, Theme};
    use jatayu_core::documents::DocBlockKind;
    use roxmltree::Document;

    use super::*;
    use crate::documents::formats::package::ooxml_made_here;
    use crate::documents::formats::pptx::{load, parse};
    use crate::documents::formats::zipped::fixtures::zipped;

    fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut out = BTreeMap::new();
        for at in 0..archive.len() {
            let mut file = archive.by_index(at).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            out.insert(String::from_utf8_lossy(file.name_raw()).into_owned(), data);
        }
        out
    }

    fn picture() -> Pictures {
        let mut pictures = Pictures::new();
        pictures.insert(
            "picture:1".into(),
            Picture {
                mime: "image/png".into(),
                bytes: vec![137, 80, 78, 71, 1, 2, 3],
                width: 400,
                height: 200,
            },
        );
        pictures
    }

    fn slide(layout: Layout, title: &str) -> Slide {
        Slide { layout, title: title.into(), ..Slide::default() }
    }

    /// Five slides, one a layout, with notes, a picture and a dark theme:
    /// every part the writer has, with no body (the reader of Markdown is
    /// another module's).
    fn sample() -> Deck {
        let mut opening = slide(Layout::Title, "Welcome & <hello>");
        opening.subtitle = "A talk\nin two lines".into();
        opening.notes = "Say hello.\n\nThen pause.".into();
        let mut section = slide(Layout::Section, "Part one");
        section.subtitle = "The start".into();
        let mut content = slide(Layout::Content, "Numbers");
        content.picture = Some("picture:1".into());
        let two = slide(Layout::TwoColumns, "Before and after");
        let mut picture = slide(Layout::Picture, "A view");
        picture.picture = Some("picture:1".into());
        picture.notes = "Look at it.".into();
        Deck {
            title: "Kickoff".into(),
            theme: Theme { dark: true, accent: "E11D48".into() },
            slides: vec![opening, section, content, two, picture],
        }
    }

    #[test]
    fn a_deck_is_a_whole_package_with_every_part_named_and_every_target_there() {
        let bytes = write(&sample(), &picture()).unwrap();
        let parts = unzip(&bytes);
        for (name, data) in &parts {
            if !name.ends_with(".png") && !name.ends_with(".jpeg") {
                Document::parse(std::str::from_utf8(data).unwrap())
                    .unwrap_or_else(|e| panic!("{name} is not XML: {e}"));
            }
        }
        let types = String::from_utf8(parts["[Content_Types].xml"].clone()).unwrap();
        for name in parts.keys() {
            if name == "[Content_Types].xml"
                || name.ends_with(".rels")
                || name.starts_with("ppt/media/")
            {
                continue;
            }
            assert!(
                types.contains(&format!("PartName=\"/{name}\"")),
                "{name} is not in the content types"
            );
        }
        assert!(types.contains("Extension=\"png\""));
        for (name, data) in &parts {
            if !name.ends_with(".rels") {
                continue;
            }
            let dir = name.replace("_rels/", "");
            let dir = dir.rsplit_once('/').map_or("", |(d, _)| d).to_string();
            let text = String::from_utf8(data.clone()).unwrap();
            let doc = Document::parse(&text).unwrap();
            for rel in doc.descendants().filter(|n| n.has_tag_name("Relationship")) {
                if rel.attribute("TargetMode") == Some("External") {
                    continue;
                }
                let target = rel.attribute("Target").unwrap();
                let path = crate::documents::formats::zipped::resolve(&dir, target).unwrap();
                assert!(parts.contains_key(&path), "{name}: {target} is not there ({path})");
            }
        }
        let presentation = String::from_utf8(parts["ppt/presentation.xml"].clone()).unwrap();
        assert!(presentation.contains("<p:sldId id=\"256\""));
        assert!(presentation.contains("<p:sldId id=\"260\""));
        assert!(presentation.contains("sldMasterId id=\"2147483648\""));
        assert!(presentation.contains("notesMasterId"));
        assert!(parts.contains_key("ppt/notesMasters/notesMaster1.xml"));
        assert!(parts.contains_key("ppt/notesSlides/notesSlide1.xml"));
        assert!(!parts.contains_key("ppt/notesSlides/notesSlide2.xml"));
        let master = String::from_utf8(parts["ppt/slideMasters/slideMaster1.xml"].clone()).unwrap();
        for n in 1..=5 {
            assert!(master.contains(&format!("id=\"{}\"", 2_147_483_648u64 + n)));
        }
        assert!(master.contains("val=\"111827\""));
        assert!(ooxml_made_here(&bytes));
    }

    #[test]
    fn every_shape_on_a_slide_has_an_id_of_its_own() {
        let bytes = write(&sample(), &picture()).unwrap();
        for (name, data) in unzip(&bytes) {
            if !(name.starts_with("ppt/slides/slide") && name.ends_with(".xml")) {
                continue;
            }
            let text = String::from_utf8(data).unwrap();
            let doc = Document::parse(&text).unwrap();
            let mut seen = HashSet::new();
            for node in doc.descendants().filter(|n| n.has_tag_name("cNvPr")) {
                assert!(
                    seen.insert(node.attribute("id").unwrap().to_string()),
                    "{name}: ids repeat"
                );
            }
            assert!(seen.contains("1") && seen.len() >= 2, "{name}");
        }
    }

    #[test]
    fn the_existing_reader_reads_the_words_of_a_written_deck() {
        let bytes = write(&sample(), &picture()).unwrap();
        let doc = parse(&bytes).unwrap();
        let words: Vec<(DocBlockKind, &str)> =
            doc.blocks.iter().map(|b| (b.kind, b.text.as_str())).collect();
        assert!(
            words.contains(&(DocBlockKind::Heading, "Slide 1: Welcome & <hello>")),
            "{words:?}"
        );
        assert!(words.iter().any(|(_, t)| t.contains("A talk")));
        assert!(
            words.iter().any(|(_, t)| *t == "Say hello.")
                && words.iter().any(|(_, t)| *t == "Then pause.")
        );
        assert!(words.contains(&(DocBlockKind::Heading, "Slide 2: Part one")));
        assert!(words.iter().any(|(_, t)| *t == "The start"));
        assert!(words.contains(&(DocBlockKind::Heading, "Slide 5: A view")));
        assert_eq!(doc.pages, 5);
        assert_eq!(doc.meta.title, "Kickoff");
    }

    #[test]
    fn a_deck_loads_back_as_it_was_written_with_its_picture_and_look() {
        let deck = sample();
        let bytes = write(&deck, &picture()).unwrap();
        let loaded = load(&bytes).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty());
        let Source::Slides(back) = &loaded.source else { panic!("not slides") };
        // The picture is the file's own key now, and one picture is one key.
        let mut expected = deck.clone();
        for slide in &mut expected.slides {
            if slide.picture.is_some() {
                slide.picture = Some("picture:1".into());
            }
        }
        assert_eq!(back, &expected);
        assert_eq!(loaded.pictures.len(), 1);
        let kept = &loaded.pictures["picture:1"];
        assert_eq!(
            (kept.mime.as_str(), kept.bytes.as_slice()),
            ("image/png", &[137u8, 80, 78, 71, 1, 2, 3][..])
        );
        assert_eq!((kept.width, kept.height), (0, 0));
    }

    #[test]
    fn a_light_deck_and_its_accent_come_back_and_a_bad_accent_is_the_default() {
        let mut deck = Deck { slides: vec![slide(Layout::Content, "One")], ..Deck::default() };
        deck.theme = Theme { dark: false, accent: "#0d9488".into() };
        let Source::Slides(back) = load(&write(&deck, &Pictures::new()).unwrap()).unwrap().source
        else {
            panic!()
        };
        assert_eq!(back.theme, Theme { dark: false, accent: "0D9488".into() });
        deck.theme.accent = "teal".into();
        let Source::Slides(back) = load(&write(&deck, &Pictures::new()).unwrap()).unwrap().source
        else {
            panic!()
        };
        assert_eq!(back.theme.accent, DEFAULT_ACCENT);
    }

    #[test]
    fn bodies_round_trip_through_markdown() {
        // Needs the Markdown reader and printer of another module.
        let mut content = slide(Layout::Content, "Plan");
        content.body = "- one\n    - nested **bold**\n- two\n\nA paragraph with a [link](https://example.com).\n".into();
        let mut two = slide(Layout::TwoColumns, "Compare");
        two.body = "1. first\n2. second\n".into();
        two.right = "| a | b |\n| --- | ---: |\n| 1 | 2 |\n".into();
        let deck = Deck { title: "T".into(), theme: Theme::default(), slides: vec![content, two] };
        let bytes = write(&deck, &Pictures::new()).unwrap();
        let Source::Slides(back) = load(&bytes).unwrap().source else { panic!() };
        let trimmed = |s: &str| s.trim_end_matches('\n').to_string();
        for (was, now) in deck.slides.iter().zip(&back.slides) {
            assert_eq!(trimmed(&was.body), now.body);
            assert_eq!(trimmed(&was.right), now.right);
        }
    }

    #[test]
    fn a_deck_with_no_slides_or_too_many_is_refused() {
        assert!(write(&Deck::default(), &Pictures::new()).is_err());
        let many = Deck { slides: vec![Slide::default(); MAX_SLIDES + 1], ..Deck::default() };
        assert!(write(&many, &Pictures::new()).is_err());
    }

    #[test]
    fn a_picture_with_no_bytes_is_left_out_and_text_is_escaped() {
        let mut one = slide(Layout::Picture, "Gone <&> \"quoted\"");
        one.picture = Some("files:missing".into());
        let deck = Deck { slides: vec![one], ..Deck::default() };
        let bytes = write(&deck, &Pictures::new()).unwrap();
        let parts = unzip(&bytes);
        assert!(!parts.keys().any(|n| n.starts_with("ppt/media/")));
        let Source::Slides(back) = load(&bytes).unwrap().source else { panic!() };
        assert_eq!(back.slides[0].title, "Gone <&> \"quoted\"");
        assert_eq!(back.slides[0].picture, None);
    }

    #[test]
    fn a_deck_from_libreoffice_with_no_placeholders_loads_as_not_made_here() {
        let ns = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
        let presentation = format!(
            "<p:presentation {ns}><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>"
        );
        let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://x/slide\" Target=\"slides/slide1.xml\"/></Relationships>";
        let boxed = |text: &str| {
            format!(
                "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"x\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"
            )
        };
        let slide = format!(
            "<p:sld {ns}><p:cSld><p:spTree>{}{}<p:graphicFrame><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/></a:graphic></p:graphicFrame></p:spTree></p:cSld><p:timing/></p:sld>",
            boxed("Launch Plan"),
            boxed("Ship the beta.")
        );
        let app = "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>LibreOffice/24.2</Application></Properties>";
        let bytes = zipped(&[
            ("ppt/presentation.xml", &presentation),
            ("ppt/_rels/presentation.xml.rels", rels),
            ("ppt/slides/slide1.xml", &slide),
            ("docProps/app.xml", app),
        ]);
        let loaded = load(&bytes).unwrap();
        assert!(!loaded.made_here);
        assert!(loaded.left_out[0].starts_with("its design"));
        assert!(loaded.left_out.contains(&"charts".to_string()));
        assert!(loaded.left_out.contains(&"animations".to_string()));
        let Source::Slides(deck) = loaded.source else { panic!() };
        assert_eq!(deck.slides.len(), 1);
        assert_eq!(deck.slides[0].title, "Launch Plan");
        assert_eq!(deck.slides[0].layout, Layout::Content);
        assert!(load(&zipped(&[("hello.txt", "hi")])).is_err());
    }
}
