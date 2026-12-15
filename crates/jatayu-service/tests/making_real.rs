//! Every format the assistant writes, written from one rich sample of each
//! family into a folder, so they can be opened by real programs (LibreOffice
//! converting each to PDF and text), and loaded back here to check that what
//! this app wrote comes back exactly.
//!
//! Ignored, and gated on `JATAYU_MAKE_SAMPLES=<folder>`: it prints with the
//! headless browser when there is one, and what it writes is for a person or
//! a script to look at.
//!
//! ```text
//! JATAYU_MAKE_SAMPLES=/tmp/made cargo test -p jatayu-service --test making_real -- --ignored --nocapture
//! ```

use std::io::Cursor;
use std::path::PathBuf;

use jatayu_core::authoring::{
    Cell, CellValue, Column, Deck, Layout, Paper, Picture, Pictures, Sheet, Slide, Source,
    TextBody, TextDoc, Theme, Workbook,
};
use jatayu_core::documents::DocFormat;
use jatayu_service::documents::formats::markdown;
use jatayu_service::documents::making;

fn folder() -> Option<PathBuf> {
    std::env::var_os("JATAYU_MAKE_SAMPLES").map(PathBuf::from)
}

/// A picture to put in things: a small gradient, as a PNG.
fn picture() -> Picture {
    let image = image::RgbImage::from_fn(320, 200, |x, y| {
        image::Rgb([(x * 255 / 320) as u8, (y * 255 / 200) as u8, 160])
    });
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    Picture { mime: "image/png".into(), bytes: bytes.into_inner(), width: 320, height: 200 }
}

const KEY: &str = "files:0192f0a1-0000-7000-8000-000000000001";

fn pictures() -> Pictures {
    Pictures::from([(KEY.to_string(), picture())])
}

fn text_doc() -> TextDoc {
    let markdown = format!(
        "# Quarterly report\n\n\
         The quarter went **well**, with *some* surprises and a `config` change. See \
         [the site](https://example.com) and ~~old plans~~.\n\n\
         ## What we did\n\n\
         - Shipped the reader\n    - with search\n    - and outlines\n- Fixed **sync**\n\n\
         3. Third first\n4. Then fourth\n\n\
         - [x] Done thing\n- [ ] Open thing\n\n\
         | Item | Cost | Note |\n|:--|--:|:-:|\n| Rent | 1,200 | monthly |\n| Food | 400 | a \\| pipe |\n\n\
         > A quote with **bold** in it.\n\n\
         ```rust\nfn main() {{\n    println!(\"hi\");\n}}\n```\n\n\
         ---\n\n\
         ![A gradient]({KEY})\n\n\
         <!-- page break -->\n\n\
         ## After the break\n\n\
         Unicode: café, naïve, \u{0C24}\u{0C46}\u{0C32}\u{0C41}\u{0C17}\u{0C41}, 日本語, emoji \u{1F600}.  \nA hard break above.\n"
    );
    TextDoc {
        title: "Quarterly report".into(),
        body: TextBody::Markdown(markdown),
        paper: Paper::A4,
    }
}

fn deck(dark: bool) -> Deck {
    Deck {
        title: "Pitch".into(),
        theme: Theme { dark, accent: "D97706".into() },
        slides: vec![
            Slide {
                layout: Layout::Title,
                title: "Jatayu".into(),
                subtitle: "A private assistant".into(),
                notes: "Welcome everyone.".into(),
                ..Slide::default()
            },
            Slide { layout: Layout::Section, title: "Why".into(), subtitle: "The problem".into(), ..Slide::default() },
            Slide {
                layout: Layout::Content,
                title: "What it does".into(),
                body: "- Reads your **mail**\n    - and sorts it\n- Keeps *notes*\n- Writes [docs](https://example.com)\n".into(),
                picture: Some(KEY.into()),
                notes: "Point at the picture.".into(),
                ..Slide::default()
            },
            Slide {
                layout: Layout::TwoColumns,
                title: "Before and after".into(),
                body: "1. Slow\n2. Scattered\n".into(),
                right: "1. Fast\n2. One place\n".into(),
                ..Slide::default()
            },
            Slide {
                layout: Layout::Picture,
                title: "A picture".into(),
                body: "The gradient, large.".into(),
                picture: Some(KEY.into()),
                ..Slide::default()
            },
            Slide {
                layout: Layout::Content,
                title: "Numbers".into(),
                body: "| Year | Users |\n|---|--:|\n| 2025 | 10 |\n| 2026 | 1000 |\n".into(),
                ..Slide::default()
            },
        ],
    }
}

fn workbook() -> Workbook {
    let text = |s: &str| Cell::new(CellValue::Text(s.into()));
    let number = |n: f64| Cell::new(CellValue::Number(n));
    Workbook {
        sheets: vec![
            Sheet {
                name: "Budget".into(),
                columns: vec![
                    Column { width: Some(18.0), format: None },
                    Column { width: None, format: Some("#,##0.00".into()) },
                    Column::default(),
                    Column { width: None, format: Some("yyyy-mm-dd".into()) },
                ],
                rows: vec![
                    vec![text("Item"), text("Cost"), text("Paid"), text("When")],
                    vec![
                        text("Rent"),
                        number(1200.0),
                        Cell::new(CellValue::Bool(true)),
                        Cell::new(CellValue::Date(jiff::civil::date(2026, 12, 1))),
                    ],
                    vec![
                        text("Food, \"good\""),
                        number(412.5),
                        Cell::new(CellValue::Bool(false)),
                        Cell::new(CellValue::DateTime(
                            jiff::civil::date(2026, 12, 3).at(18, 30, 0, 0),
                        )),
                    ],
                    vec![text("=not a formula"), number(-3.25), Cell::default(), Cell::default()],
                    vec![
                        Cell { value: CellValue::Text("Total".into()), format: None, bold: true },
                        Cell::new(CellValue::Formula("SUM(B2:B4)".into())),
                        Cell::default(),
                        Cell::default(),
                    ],
                    vec![
                        text("Share"),
                        Cell {
                            value: CellValue::Number(0.375),
                            format: Some("0.0%".into()),
                            bold: false,
                        },
                        Cell::default(),
                        Cell::default(),
                    ],
                ],
                header: true,
            },
            Sheet {
                name: "Other sheet".into(),
                columns: vec![],
                rows: vec![vec![
                    text("From budget"),
                    Cell::new(CellValue::Formula("Budget!B5*2".into())),
                    // A sheet whose name has a space is quoted, both ways.
                    Cell::new(CellValue::Formula("'Other sheet'!B1+1".into())),
                ]],
                header: false,
            },
        ],
    }
}

fn write(source: &Source, format: DocFormat, name: &str) -> Option<Vec<u8>> {
    let ready = making::ready_pictures(&pictures());
    match making::write(source, &ready, format) {
        Ok(bytes) => {
            if let Some(dir) = folder() {
                std::fs::write(dir.join(name), &bytes).unwrap();
            }
            Some(bytes)
        }
        Err(e) => {
            println!("{name}: could not be written: {e}");
            None
        }
    }
}

/// What a loaded source should equal. A Markdown file and a PDF keep the
/// source exactly as it was given (a Markdown file has no title to keep);
/// a Word or OpenDocument text holds its Markdown in the canonical spelling,
/// and a deck its slides' Markdown the same way, without a newline at the
/// end. A sheet is compared without the empty cells that end a row.
fn canonical(source: &Source, format: DocFormat) -> Source {
    let printed = |text: &str| markdown::print(&markdown::parse(text));
    match (source, format) {
        (_, DocFormat::Pdf) => source.clone(),
        (Source::Text(doc), DocFormat::Markdown) => {
            Source::Text(TextDoc { title: String::new(), ..doc.clone() })
        }
        (Source::Text(doc), _) => match &doc.body {
            TextBody::Markdown(text) => {
                Source::Text(TextDoc { body: TextBody::Markdown(printed(text)), ..doc.clone() })
            }
            TextBody::Html(_) => source.clone(),
        },
        (Source::Slides(deck), _) => Source::Slides(Deck {
            slides: deck
                .slides
                .iter()
                .map(|s| Slide {
                    body: printed(&s.body).trim_end_matches('\n').to_string(),
                    right: printed(&s.right).trim_end_matches('\n').to_string(),
                    notes: s.notes.trim_end_matches('\n').to_string(),
                    ..s.clone()
                })
                .collect(),
            ..deck.clone()
        }),
        (Source::Sheets(book), _) => Source::Sheets(without_trailing_empties(book)),
    }
}

/// A workbook with the empty cells that end each row taken off, and the
/// empty rows that end each sheet.
fn without_trailing_empties(book: &Workbook) -> Workbook {
    let mut book = book.clone();
    for sheet in &mut book.sheets {
        for row in &mut sheet.rows {
            while row.last().is_some_and(Cell::is_empty) {
                row.pop();
            }
        }
        while sheet.rows.last().is_some_and(Vec::is_empty) {
            sheet.rows.pop();
        }
    }
    book
}

/// Pictures in a loaded source are `picture:<n>`; put the sample's key back
/// so the two can be compared.
fn with_sample_keys(source: Source) -> Source {
    let json = serde_json::to_string(&source).unwrap();
    let json = json.replace("picture:1", KEY).replace("picture:2", KEY);
    serde_json::from_str(&json).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "writes sample files for real programs to open; set JATAYU_MAKE_SAMPLES"]
async fn every_format_is_written_and_loads_back() {
    let Some(dir) = folder() else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let samples: Vec<(Source, DocFormat, &str)> = vec![
        (Source::Text(text_doc()), DocFormat::Docx, "report.docx"),
        (Source::Text(text_doc()), DocFormat::Odt, "report.odt"),
        (Source::Text(text_doc()), DocFormat::Html, "report.html"),
        (Source::Text(text_doc()), DocFormat::Markdown, "report.md"),
        (Source::Text(text_doc()), DocFormat::Pdf, "report.pdf"),
        (Source::Slides(deck(false)), DocFormat::Pptx, "pitch.pptx"),
        (Source::Slides(deck(true)), DocFormat::Odp, "pitch-dark.odp"),
        (Source::Slides(deck(false)), DocFormat::Odp, "pitch.odp"),
        (Source::Slides(deck(true)), DocFormat::Pptx, "pitch-dark.pptx"),
        (Source::Slides(deck(false)), DocFormat::Pdf, "pitch.pdf"),
        (Source::Sheets(workbook()), DocFormat::Xlsx, "budget.xlsx"),
        (Source::Sheets(workbook()), DocFormat::Ods, "budget.ods"),
    ];
    let mut failures = Vec::new();
    for (source, format, name) in samples {
        let task_source = source.clone();
        let written =
            tokio::task::spawn_blocking(move || write(&task_source, format, name)).await.unwrap();
        let Some(bytes) = written else {
            failures.push(format!("{name}: not written"));
            continue;
        };
        if !making::made_here(format, &bytes) {
            failures.push(format!("{name}: does not say it was made here"));
        }
        match making::load(format, &bytes) {
            Ok(loaded) => {
                let got = match with_sample_keys(loaded.source) {
                    Source::Sheets(book) => Source::Sheets(without_trailing_empties(&book)),
                    other => other,
                };
                let want = canonical(&source, format);
                if format == DocFormat::Html {
                    // A page is changed as its HTML, not its Markdown.
                    continue;
                }
                if got != want {
                    failures.push(format!(
                        "{name}: loads back differently\n  wrote: {}\n  got:   {}",
                        serde_json::to_string(&want).unwrap(),
                        serde_json::to_string(&got).unwrap()
                    ));
                }
            }
            Err(e) => failures.push(format!("{name}: could not be loaded: {e}")),
        }
    }
    // One sheet as CSV.
    let one = Workbook { sheets: vec![workbook().sheets.remove(0)] };
    if let Some(bytes) = write(&Source::Sheets(one.clone()), DocFormat::Csv, "budget.csv") {
        match making::load(DocFormat::Csv, &bytes) {
            Ok(loaded) => println!("budget.csv loads as {:?}", loaded.source),
            Err(e) => failures.push(format!("budget.csv: could not be loaded: {e}")),
        }
    }
    for failure in &failures {
        println!("FAIL {failure}");
    }
    assert!(failures.is_empty(), "{} formats failed", failures.len());
}
