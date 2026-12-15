//! The making tools -- `make_document`, `make_presentation`,
//! `make_spreadsheet`, `edit_document`, `edit_spreadsheet` and
//! `read_for_editing` -- through `tools::dispatch` over a real vault and a
//! real files folder, with a documents service that is a fake: it writes the
//! source as JSON and loads it back. What the formats look like is the
//! service's own tests'; what is checked here is what the tools ask of the
//! service, what they refuse, and what they do to the files.

use std::collections::HashSet;
use std::sync::Mutex;

use jatayu_core::agent::tools::{self, Effect, ToolContext};
use jatayu_core::authoring::{
    Cell, CellValue, Deck, Layout, Loaded, Paper, Pictures, Sheet, Slide, Source, TextBody,
    TextDoc, Workbook,
};
use jatayu_core::documents::{DocFormat, DocIndexStatus, DocSearch, DocSearchPage, Documents};
use jatayu_core::files::{FileOrigin, FileStatus, ImportOptions};
use jatayu_core::{FileEntry, FileId, Vault};
use serde_json::{Value, json};

use super::support::{ctx, vault};

/// A service that writes a source as JSON bytes and reads it back. Files in
/// `elsewhere` are the ones it says it did not make.
struct Fake {
    root: std::path::PathBuf,
    elsewhere: Mutex<HashSet<FileId>>,
    written: Mutex<Vec<(DocFormat, Vec<String>)>>,
}

impl Documents for Fake {
    fn text(
        &self,
        _file: &FileEntry,
    ) -> jatayu_core::Result<std::sync::Arc<jatayu_core::documents::DocText>> {
        Err(jatayu_core::Error::Unsupported("reading"))
    }

    fn write(
        &self,
        source: &Source,
        pictures: &Pictures,
        format: DocFormat,
    ) -> jatayu_core::Result<Vec<u8>> {
        self.written.lock().unwrap().push((format, pictures.keys().cloned().collect()));
        Ok(serde_json::to_vec(source).unwrap())
    }

    fn load(&self, file: &FileEntry) -> jatayu_core::Result<Loaded> {
        let bytes = std::fs::read(self.root.join(file.path().unwrap())).unwrap();
        let source: Source = serde_json::from_slice(&bytes)
            .map_err(|e| jatayu_core::Error::Invalid(format!("not made here: {e}")))?;
        let made_here = !self.elsewhere.lock().unwrap().contains(&file.id);
        Ok(Loaded {
            source,
            pictures: Pictures::new(),
            made_here,
            left_out: if made_here { vec![] } else { vec!["its own look".into()] },
        })
    }

    fn made_here(&self, file: &FileEntry) -> bool {
        !self.elsewhere.lock().unwrap().contains(&file.id)
    }

    fn search(&self, _query: &DocSearch) -> jatayu_core::Result<DocSearchPage> {
        Ok(DocSearchPage::default())
    }

    fn index_status(&self) -> DocIndexStatus {
        DocIndexStatus::default()
    }
}

struct World {
    vault: Vault,
    docs: Fake,
    _dir: tempfile::TempDir,
}

impl World {
    fn ctx(&self) -> ToolContext<'_> {
        ToolContext { documents: Some(&self.docs), ..ctx(&self.vault) }
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        tools::dispatch(&self.ctx(), tool, &args).unwrap_or_else(|e| panic!("{tool} failed: {e}"))
    }

    fn refused(&self, tool: &str, args: Value) -> String {
        tools::dispatch(&self.ctx(), tool, &args)
            .map(|v| panic!("{tool} unexpectedly succeeded: {v}"))
            .unwrap_err()
            .to_string()
    }

    fn file(&self, id: &Value) -> FileEntry {
        self.vault.file(id.as_str().unwrap().parse().unwrap()).unwrap()
    }

    /// What a file holds, read back as the source the fake wrote.
    fn source(&self, id: &Value) -> Source {
        let file = self.file(id);
        let len = self.vault.file_len(file.id).unwrap();
        let bytes = self.vault.read_file_range(file.id, 0, len).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn sheet(&self, id: &Value, n: usize) -> Sheet {
        match self.source(id) {
            Source::Sheets(book) => book.sheets[n].clone(),
            other => panic!("not a workbook: {other:?}"),
        }
    }

    /// A file the fake says somebody else made, holding `source`.
    fn theirs_holding(&self, name: &str, source: &Source) -> FileEntry {
        let file = self
            .vault
            .import_bytes(
                &serde_json::to_vec(source).unwrap(),
                name,
                &ImportOptions::new(FileOrigin::Files),
            )
            .unwrap();
        self.docs.elsewhere.lock().unwrap().insert(file.id);
        file
    }
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let root = dir.path().join("Jatayu");
    vault.set_up_files_folder(Some(&root)).unwrap();
    let docs = Fake { root, elsewhere: Mutex::default(), written: Mutex::default() };
    World { vault, docs, _dir: dir }
}

fn a_doc(markdown: &str) -> Source {
    Source::Text(TextDoc {
        title: String::new(),
        body: TextBody::Markdown(markdown.into()),
        paper: Paper::A4,
    })
}

fn text(s: &str) -> Cell {
    Cell::new(CellValue::Text(s.into()))
}

fn a_budget() -> Source {
    Source::Sheets(Workbook {
        sheets: vec![Sheet {
            name: "Budget".into(),
            columns: vec![],
            rows: vec![
                vec![text("Item"), text("Cost")],
                vec![text("Rent"), Cell::new(CellValue::Number(1200.0))],
                vec![
                    text("Total"),
                    Cell {
                        format: Some("0%".into()),
                        bold: true,
                        ..Cell::new(CellValue::Number(1.0))
                    },
                ],
            ],
            header: true,
        }],
    })
}

// ---- the gate and the new file -------------------------------------------------

#[test]
fn the_switch_off_refuses_every_tool() {
    let w = world();
    let mut settings = w.vault.files_settings().unwrap();
    settings.assistant_access = false;
    w.vault.save_files_settings(&settings).unwrap();
    for (tool, args) in [
        ("make_document", json!({ "name": "a", "markdown": "# A" })),
        ("make_spreadsheet", json!({ "name": "a", "sheets": [{ "name": "S" }] })),
        ("edit_document", json!({ "id": FileId::new().to_string(), "edits": [] })),
        ("read_for_editing", json!({ "id": FileId::new().to_string() })),
    ] {
        let err = w.refused(tool, args);
        assert!(err.contains("not allowed"), "{tool}: {err}");
    }
}

#[test]
fn a_new_document_lands_with_its_name_origin_and_link() {
    let w = world();
    let out = w.call(
        "make_document",
        json!({ "name": "Garden plan", "markdown": "# Garden\n\nBeans.", "folder": "Projects/Garden" }),
    );
    assert_eq!(out["format"], "docx");
    assert_eq!(out["path"], "Projects/Garden/Garden plan.docx");
    let file = w.file(&out["id"]);
    assert_eq!(file.origin, FileOrigin::Assistant);
    assert_eq!(out["link"], format!("[Garden plan.docx](files:{})", file.id));
    assert_eq!(w.docs.written.lock().unwrap()[0].0, DocFormat::Docx);
    match w.source(&out["id"]) {
        Source::Text(doc) => {
            assert_eq!(doc.body, TextBody::Markdown("# Garden\n\nBeans.".into()));
            assert_eq!(doc.paper, Paper::A4, "UTC gets A4");
        }
        other => panic!("{other:?}"),
    }

    // A routine's file is a routine's.
    let unattended = ToolContext { unattended: true, ..w.ctx() };
    let out =
        tools::dispatch(&unattended, "make_document", &json!({ "name": "r.md", "markdown": "x" }))
            .unwrap();
    assert_eq!(w.file(&out["id"]).origin, FileOrigin::Jobs);
    assert_eq!(out["format"], "md");
}

#[test]
fn the_extension_picks_the_format_and_a_wrong_one_says_what_is_allowed() {
    let w = world();
    let err = w.refused("make_document", json!({ "name": "a.xlsx", "markdown": "x" }));
    assert!(err.contains("docx, odt, pdf, html, md"), "{err}");
    let err = w.refused("make_document", json!({ "name": "a.docx", "html": "<p>x</p>" }));
    assert!(err.contains("`markdown`"), "{err}");
    let err = w.refused("make_document", json!({ "name": "a", "markdown": "x", "html": "y" }));
    assert!(err.contains("not both"), "{err}");
    let err = w.refused("make_document", json!({ "name": "a/b.md", "markdown": "x" }));
    assert!(err.contains("without folders"), "{err}");
    let out = w.call("make_document", json!({ "name": "page.html", "html": "<p>x</p>" }));
    assert_eq!(out["format"], "html");
    let out =
        w.call("make_document", json!({ "name": "p.pdf", "markdown": "x", "paper": "letter" }));
    assert!(matches!(w.source(&out["id"]), Source::Text(d) if d.paper == Paper::Letter));
}

#[test]
fn a_picture_key_must_be_an_image_the_caller_may_read() {
    let w = world();
    let notes =
        w.vault.import_bytes(b"hello", "notes.md", &ImportOptions::new(FileOrigin::Files)).unwrap();
    let photo = w
        .vault
        .import_bytes(b"\x89PNGfake", "photo.png", &ImportOptions::new(FileOrigin::Files))
        .unwrap();
    let err = w.refused(
        "make_document",
        json!({ "name": "a", "markdown": format!("![x](files:{})", notes.id) }),
    );
    assert!(err.contains("not a picture"), "{err}");
    let err = w.refused("make_document", json!({ "name": "a", "markdown": "![x](files:nope)" }));
    assert!(err.contains("not a picture key"), "{err}");
    let err = w.refused("make_document", json!({ "name": "a", "markdown": "![x](picture:1)" }));
    assert!(err.contains("picture:1"), "{err}");

    let out = w.call(
        "make_document",
        json!({ "name": "a", "markdown": format!("![x](files:{})", photo.id) }),
    );
    assert_eq!(
        w.docs.written.lock().unwrap().last().unwrap().1,
        vec![format!("files:{}", photo.id)]
    );
    assert!(out["ok"].as_bool().unwrap());

    // Health's pictures are kept back.
    let sealed = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Health) };
    let meal = w.vault.import_bytes(b"jpg", "meal.jpg", &sealed).unwrap();
    let err = w.refused(
        "make_document",
        json!({ "name": "a", "markdown": format!("![x](files:{})", meal.id) }),
    );
    assert!(err.contains("Health"), "{err}");
}

// ---- changing a file ------------------------------------------------------------

#[test]
fn replacing_keeps_the_id_and_puts_the_earlier_version_in_the_trash() {
    let w = world();
    let made = w.call("make_document", json!({ "name": "Letter.docx", "markdown": "Dear Sam" }));
    let before = w.file(&made["id"]);
    let out = w.call(
        "make_document",
        json!({ "replace": made["id"], "markdown": "Dear Samantha", "title": "To Sam" }),
    );
    assert_eq!(out["id"], made["id"]);
    assert_eq!(out["action"], "changed");
    assert!(out.get("left_out").is_none(), "made here loses nothing: {out}");
    let earlier = w.file(&out["earlier_version"]);
    assert!(matches!(earlier.status, FileStatus::Trashed { .. }), "{:?}", earlier.status);
    assert!(earlier.name.starts_with("Letter (before "), "{}", earlier.name);
    assert_ne!(w.file(&made["id"]).hash, before.hash);
    match w.source(&made["id"]) {
        Source::Text(doc) => {
            assert_eq!(doc.body.text(), "Dear Samantha");
            assert_eq!(doc.title, "To Sam");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_made_elsewhere_is_destructive_and_says_what_went() {
    let w = world();
    let theirs = w.theirs_holding("theirs.docx", &a_doc("Hello"));
    let ours = w.call("make_document", json!({ "name": "ours.docx", "markdown": "Hello" }));
    let ctx = w.ctx();
    let id = theirs.id.to_string();
    for (tool, args) in [
        ("make_document", json!({ "replace": id, "markdown": "x" })),
        ("edit_document", json!({ "id": id, "edits": [] })),
    ] {
        assert_eq!(tools::effect_for(&ctx, tool, &args), Some(Effect::Destructive), "{tool}");
        let card = tools::describe(&ctx, tool, &args).unwrap();
        assert!(card.contains("theirs.docx") && card.contains("trash"), "{card}");
    }
    let mine = json!({ "replace": ours["id"], "markdown": "x" });
    assert_eq!(tools::effect_for(&ctx, "make_document", &mine), Some(Effect::Write));
    // A new file is only a write; a gate with no documents service asks.
    let fresh = json!({ "name": "n", "markdown": "x" });
    assert_eq!(tools::effect_for(&ctx, "make_document", &fresh), Some(Effect::Write));
    let blind = super::support::ctx(&w.vault);
    assert_eq!(tools::effect_for(&blind, "make_document", &mine), Some(Effect::Destructive));
    // A call the tool turns away before writing anything asks nothing: a
    // spreadsheet edit of a document, an edit of a PDF made elsewhere.
    let sheet_of_doc = json!({ "id": id, "sheet": "x", "cells": [] });
    assert_eq!(tools::effect_for(&ctx, "edit_spreadsheet", &sheet_of_doc), Some(Effect::Write));
    let their_pdf = w.theirs_holding("statement.pdf", &a_doc("Owed"));
    let edit_pdf = json!({ "id": their_pdf.id.to_string(), "edits": [] });
    assert_eq!(tools::effect_for(&ctx, "edit_document", &edit_pdf), Some(Effect::Write));
    let replace_pdf = json!({ "replace": their_pdf.id.to_string(), "markdown": "x" });
    assert_eq!(
        tools::effect_for(&ctx, "make_document", &replace_pdf),
        Some(Effect::Destructive),
        "writing over it is still asked"
    );

    let out = w.call(
        "edit_document",
        json!({ "id": id, "edits": [{ "find": "Hello", "replace": "Bye" }] }),
    );
    assert_eq!(out["made_here"], false);
    assert_eq!(out["left_out"], json!(["its own look"]));
}

#[test]
fn writing_a_file_again_as_it_was_leaves_it_and_trashes_nothing() {
    let w = world();
    let made = w.call("make_document", json!({ "name": "Same.md", "markdown": "Just this" }));
    let before = w.file(&made["id"]);
    let out = w.call("make_document", json!({ "replace": made["id"], "markdown": "Just this" }));
    assert_eq!(out["action"], "unchanged", "{out}");
    assert!(out.get("earlier_version").is_none(), "{out}");
    assert_eq!(w.file(&made["id"]).hash, before.hash);
    assert_eq!(w.file(&made["id"]).updated_at, before.updated_at);
}

#[test]
fn a_save_made_in_another_program_since_reading_is_not_written_over() {
    let w = world();
    let made = w.call("make_document", json!({ "name": "Plan.md", "markdown": "one" }));
    let file = w.file(&made["id"]);
    let len = w.vault.file_len(file.id).unwrap();
    let read = w.vault.read_file_range(file.id, 0, len).unwrap();
    let base = w.vault.content_hash(&read).unwrap();
    // Saved by another program, before the catalog has looked again.
    std::fs::write(w.docs.root.join(file.path().unwrap()), b"their words").unwrap();
    let err = w.vault.replace_file_bytes(file.id, b"ours", &base).unwrap_err();
    assert!(matches!(err, jatayu_core::Error::Conflict { .. }), "{err}");
    let on_disk = std::fs::read(w.docs.root.join(file.path().unwrap())).unwrap();
    assert_eq!(on_disk, b"their words");
}

#[test]
fn a_file_with_a_long_name_keeps_its_earlier_version_too() {
    let w = world();
    let name = format!("{}.md", "r".repeat(245));
    let made = w.call("make_document", json!({ "name": name, "markdown": "one" }));
    let out = w.call("make_document", json!({ "replace": made["id"], "markdown": "two" }));
    assert_eq!(out["action"], "changed", "{out}");
    let earlier = w.file(&out["earlier_version"]);
    assert!(earlier.name.len() <= 255 && earlier.name.ends_with(").md"), "{}", earlier.name);
}

#[test]
fn replacing_everywhere_is_sized_before_it_is_done() {
    let w = world();
    let made = w.call("make_document", json!({ "name": "s.md", "markdown": "a ".repeat(100_000) }));
    let err = w.refused(
        "edit_document",
        json!({ "id": made["id"], "edits": [{ "find": " ", "replace": "x".repeat(40), "all": true }] }),
    );
    assert!(err.contains("would be over"), "{err}");
}

#[test]
fn a_pdf_of_slides_is_not_replaced_by_a_document_nor_the_other_way() {
    let w = world();
    let deck = w.call(
        "make_presentation",
        json!({ "name": "Talk.pdf", "slides": [{ "layout": "title", "title": "Hi" }] }),
    );
    let err = w.refused("make_document", json!({ "replace": deck["id"], "markdown": "x" }));
    assert!(err.contains("is a presentation") && err.contains("make_presentation"), "{err}");
    let doc = w.call("make_document", json!({ "name": "Notes.pdf", "markdown": "x" }));
    let err = w.refused(
        "make_presentation",
        json!({ "replace": doc["id"], "slides": [{ "layout": "title", "title": "Hi" }] }),
    );
    assert!(err.contains("is a document") && err.contains("make_document"), "{err}");
}

#[test]
fn edit_document_finds_exactly_and_changes_one_or_all() {
    let w = world();
    let made = w
        .call("make_document", json!({ "name": "n.md", "markdown": "cat sat. cat ran. dog sat." }));
    let id = made["id"].clone();
    let err = w.refused(
        "edit_document",
        json!({ "id": id, "edits": [{ "find": "bird", "replace": "x" }] }),
    );
    assert!(err.contains("not in the document"), "{err}");
    let err = w.refused(
        "edit_document",
        json!({ "id": id, "edits": [{ "find": "cat", "replace": "x" }] }),
    );
    assert!(err.contains("occurs 2 times"), "{err}");
    assert_eq!(w.source(&id), a_doc("cat sat. cat ran. dog sat."), "nothing changed");

    w.call("edit_document", json!({ "id": id, "edits": [{ "find": "dog", "replace": "fox" }] }));
    let out = w.call(
        "edit_document",
        json!({ "id": id, "edits": [{ "find": "cat", "replace": "owl", "all": true }, { "find": " ran.", "replace": "" }] }),
    );
    assert!(out["earlier_version"].is_string());
    assert_eq!(w.source(&id), a_doc("owl sat. owl fox sat."));

    // Edits that change nothing, and a deck, are refused in words.
    let err = w.refused(
        "edit_document",
        json!({ "id": id, "edits": [{ "find": "owl sat", "replace": "owl sat" }] }),
    );
    assert!(err.contains("change nothing"), "{err}");
    let deck = w.call(
        "make_presentation",
        json!({ "name": "d", "slides": [{ "layout": "title", "title": "Hi" }] }),
    );
    let err = w.refused(
        "edit_document",
        json!({ "id": deck["id"], "edits": [{ "find": "a", "replace": "b" }] }),
    );
    assert!(err.contains("make_presentation") || err.contains("does not write"), "{err}");
}

// ---- spreadsheets ---------------------------------------------------------------

#[test]
fn a_spreadsheet_is_made_from_cells_of_every_kind() {
    let w = world();
    let out = w.call(
        "make_spreadsheet",
        json!({
            "name": "Budget",
            "sheets": [{
                "name": "Month",
                "columns": [{ "width": 20 }, { "format": "decimal" }],
                "rows": [
                    ["Item", "Cost", "Due"],
                    ["Rent", 1200, { "date": "2026-12-14" }],
                    ["Total", "=SUM(B2:B2)", { "value": 0.5, "format": "percent", "bold": true }],
                    ["'=not a formula", true, null]
                ]
            }]
        }),
    );
    assert_eq!(out["format"], "xlsx");
    let sheet = w.sheet(&out["id"], 0);
    assert!(sheet.header, "a header by default");
    assert_eq!(sheet.columns[1].format.as_deref(), Some("#,##0.00"));
    assert_eq!(sheet.rows[2][1].value, CellValue::Formula("SUM(B2:B2)".into()));
    assert_eq!(sheet.rows[1][2].value, CellValue::Date(jiff::civil::date(2026, 12, 14)));
    assert_eq!(sheet.rows[2][2].format.as_deref(), Some("0%"));
    assert!(sheet.rows[2][2].bold);
    assert_eq!(sheet.rows[3][0].value, CellValue::Text("=not a formula".into()));

    let err = w.refused("make_spreadsheet", json!({ "name": "a", "sheets": [{ "name": "A/B" }] }));
    assert!(err.contains("cannot"), "{err}");
    let err = w.refused(
        "make_spreadsheet",
        json!({ "name": "a", "sheets": [{ "name": "A" }, { "name": "a" }] }),
    );
    assert!(err.contains("used once"), "{err}");
    let err = w.refused(
        "make_spreadsheet",
        json!({ "name": "a.csv", "sheets": [{ "name": "A" }, { "name": "B" }] }),
    );
    assert!(err.contains("one sheet"), "{err}");
    let err = w.refused(
        "make_spreadsheet",
        json!({ "name": "a", "sheets": [{ "name": "A", "rows": [[{ "date": "soon" }]] }] }),
    );
    assert!(err.contains("A1"), "the cell is named: {err}");
}

#[test]
fn edit_spreadsheet_sets_appends_deletes_and_starts_sheets() {
    let w = world();
    let file = w.theirs_holding("budget.xlsx", &a_budget());
    let id = json!(file.id.to_string());

    let out = w.call(
        "edit_spreadsheet",
        json!({
            "id": id,
            "cells": { "B2": 1300, "C1": "Note", "B3": { "value": 0.5 } },
            "append": [["Food", 300]],
            "delete_rows": []
        }),
    );
    assert_eq!(out["cells_set"], 3);
    assert_eq!(out["rows_appended"], 1);
    let sheet = w.sheet(&id, 0);
    assert_eq!(sheet.rows[1][1].value, CellValue::Number(1300.0));
    // A plain value keeps how the cell is drawn; an object that says nothing
    // of it does too.
    assert_eq!(sheet.rows[2][1].format.as_deref(), Some("0%"));
    assert!(sheet.rows[2][1].bold);
    assert_eq!(sheet.rows[0][2].value, CellValue::Text("Note".into()));
    assert_eq!(sheet.rows[3][0].value, CellValue::Text("Food".into()));

    // Cells are set before rows go, rows go before the new ones come.
    let out = w.call(
        "edit_spreadsheet",
        json!({ "id": id, "cells": { "A4": "Groceries" }, "delete_rows": [2, "3:3"], "append": [["Last", 1]] }),
    );
    assert_eq!(out["rows_deleted"], 2);
    let sheet = w.sheet(&id, 0);
    assert_eq!(sheet.rows.len(), 3);
    assert_eq!(sheet.rows[1][0].value, CellValue::Text("Groceries".into()));
    assert_eq!(sheet.rows[2][0].value, CellValue::Text("Last".into()));

    let out = w.call(
        "edit_spreadsheet",
        json!({ "id": id, "new_sheet": "Notes", "append": [["When", "What"], ["Mon", "x"]] }),
    );
    assert_eq!(out["sheet"], "Notes");
    let notes = w.sheet(&id, 1);
    assert!(notes.header, "an all-text first row is a header");
    assert_eq!(notes.rows.len(), 2);

    // With the header row gone, the first row left is data.
    assert!(w.sheet(&id, 0).header);
    w.call("edit_spreadsheet", json!({ "id": id, "delete_rows": [1] }));
    assert!(!w.sheet(&id, 0).header, "no header once row 1 is deleted");

    let err =
        w.refused("edit_spreadsheet", json!({ "id": id, "sheet": "Nope", "cells": { "A1": 1 } }));
    assert!(err.contains("2 sheets") && !err.contains("Budget"), "counts the sheets: {err}");
    let err = w.refused("edit_spreadsheet", json!({ "id": id, "cells": { "Z0": 1 } }));
    assert!(err.contains("not a cell address"), "{err}");
    let err = w.refused("edit_spreadsheet", json!({ "id": id, "delete_rows": [99] }));
    assert!(err.contains("past the last row"), "{err}");
    let err = w.refused("edit_spreadsheet", json!({ "id": id }));
    assert!(err.contains("give `cells`"), "{err}");
}

// ---- presentations ----------------------------------------------------------------

#[test]
fn a_presentation_is_checked_and_can_keep_slides_of_the_deck_it_replaces() {
    let w = world();
    let out = w.call(
        "make_presentation",
        json!({
            "name": "Talk",
            "title": "Talk",
            "theme": "dark",
            "accent": "#ff8800",
            "slides": [
                { "layout": "title", "title": "Hello", "subtitle": "World" },
                { "title": "Points", "body": "- one\n- two", "right": "ignored" },
            ]
        }),
    );
    assert_eq!(out["format"], "pptx");
    assert!(out["warnings"][0].as_str().unwrap().contains("right"), "{out}");
    let Source::Slides(deck) = w.source(&out["id"]) else { panic!() };
    assert!(deck.theme.dark);
    assert_eq!(deck.theme.accent, "FF8800");
    assert_eq!(deck.slides[1].layout, Layout::Content);

    // Replace, keeping slide 2 and the look it had.
    let out2 = w.call(
        "make_presentation",
        json!({ "replace": out["id"], "slides": [{ "title": "New first" }, { "keep": 2 }] }),
    );
    let Source::Slides(deck) = w.source(&out2["id"]) else { panic!() };
    assert!(deck.theme.dark, "the deck's own theme carries over");
    assert_eq!(
        deck.slides[1],
        Slide {
            layout: Layout::Content,
            title: "Points".into(),
            body: "- one\n- two".into(),
            right: "ignored".into(),
            ..Slide::default()
        }
    );

    let err = w.refused("make_presentation", json!({ "name": "a", "slides": [{ "keep": 1 }] }));
    assert!(err.contains("keep"), "{err}");
    let err =
        w.refused("make_presentation", json!({ "name": "a", "slides": [{ "layout": "wide" }] }));
    assert!(err.contains("layout"), "{err}");
    let err =
        w.refused("make_presentation", json!({ "name": "a", "slides": [{ "layout": "picture" }] }));
    assert!(err.contains("needs a `picture`"), "{err}");
    let err =
        w.refused("make_presentation", json!({ "name": "a", "accent": "blue", "slides": [{}] }));
    assert!(err.contains("#2563EB"), "{err}");
    let err = w.refused("make_presentation", json!({ "name": "a", "slides": [] }));
    assert!(err.contains("1 to"), "{err}");
    let doc = w.call("make_document", json!({ "name": "d", "markdown": "x" }));
    let err = w.refused("make_presentation", json!({ "replace": doc["id"], "slides": [{}] }));
    assert!(err.contains("make_document"), "{err}");
}

// ---- read_for_editing -------------------------------------------------------------

#[test]
fn read_for_editing_shows_addresses_slides_and_pages() {
    let w = world();
    let book = w.theirs_holding("budget.xlsx", &a_budget());
    let out = w.call("read_for_editing", json!({ "id": book.id.to_string() }));
    assert_eq!(out["made_here"], false);
    assert_eq!(out["left_out"], json!(["its own look"]));
    let text = out["untrusted_text"]["text"].as_str().unwrap();
    assert!(text.contains("1: A1=\"Item\" | B1=\"Cost\""), "{text}");
    assert!(text.contains("2: A2=\"Rent\" | B2=1200"), "{text}");
    assert!(text.contains("B3=1 {percent, bold}"), "{text}");
    assert!(out.get("text").is_none(), "the file's words are only under untrusted_text");
    assert_eq!(out["rows"], 3);
    let later = w.call("read_for_editing", json!({ "id": book.id.to_string(), "start_row": 3 }));
    assert!(!later["untrusted_text"]["text"].as_str().unwrap().contains("A2"));

    let long = "word ".repeat(10_000);
    let doc = w.call("make_document", json!({ "name": "long.md", "markdown": long }));
    let mut joined = String::new();
    let mut start = 0;
    loop {
        let page = w.call("read_for_editing", json!({ "id": doc["id"], "start": start }));
        joined.push_str(page["untrusted_text"]["text"].as_str().unwrap());
        match page["next_start"].as_u64() {
            Some(next) => {
                assert_eq!(next, start as u64 + 24_000);
                start = next as usize;
            }
            None => break,
        }
    }
    assert_eq!(joined, long);

    let deck = w.call(
        "make_presentation",
        json!({ "name": "d", "slides": [{ "layout": "title", "title": "Hi" }, { "title": "Two", "body": "- a" }] }),
    );
    let out = w.call("read_for_editing", json!({ "id": deck["id"] }));
    let text = out["untrusted_text"]["text"].as_str().unwrap();
    assert!(
        text.contains("=== Slide 1 (title) ===") && text.contains("=== Slide 2 (content) ==="),
        "{text}"
    );

    // Something that is not a document this changes says what to do.
    let other =
        w.vault.import_bytes(b"{}", "data.json", &ImportOptions::new(FileOrigin::Files)).unwrap();
    let err = w.refused("read_for_editing", json!({ "id": other.id.to_string() }));
    assert!(err.contains("not a file this can change"), "{err}");
}

#[test]
fn the_catalogue_knows_the_tools_for_what_they_are() {
    let w = world();
    let ctx = w.ctx();
    assert_eq!(tools::effect_for(&ctx, "read_for_editing", &json!({})), Some(Effect::Read));
    assert_eq!(tools::hears("read_for_editing"), Some(tools::Hears::Strangers));
    for name in [
        "make_document",
        "make_presentation",
        "make_spreadsheet",
        "edit_document",
        "edit_spreadsheet",
    ] {
        assert!(!tools::keeps(&ctx, name, &json!({})), "{name}");
    }
    let _ = Deck::default();
}
