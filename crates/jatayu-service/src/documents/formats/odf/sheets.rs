//! A spreadsheet as an OpenDocument file (`.ods`): written from a
//! [`Workbook`], and read back into one to be changed.
//!
//! - [`write`] makes `content.xml` (a `table:table` a sheet, its columns with
//!   widths and number styles, its rows of typed cells), `styles.xml`,
//!   `settings.xml` (the header row frozen as LibreOffice freezes one),
//!   `meta.xml` naming this app, and the manifest. Formulas are written with
//!   no value, so LibreOffice and Excel work them out on opening; they are
//!   spelled in OpenFormula by [`super::formula`]. Number formats become
//!   OpenDocument number styles through [`codes`].
//! - [`load`] reads it back: exactly what [`write`] made, and LibreOffice's
//!   own files as far as a workbook holds them, saying what it leaves out.
//!
//! The existing reader of `.ods` (`odf::parse_spreadsheet`, for the index and
//! `read_document`) reads these files too; a formula it finds with no value
//! shows as `=` and its formula.

mod codes;
mod reader;
mod writer;

use jatayu_core::authoring::{Loaded, Workbook};

use crate::documents::formats::{ParseError, WriteError};

/// `book` as an OpenDocument spreadsheet (`.ods`).
pub fn write(book: &Workbook) -> Result<Vec<u8>, WriteError> {
    writer::write(book)
}

/// An OpenDocument spreadsheet read back into its sheets of cells.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    reader::load(bytes)
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::{Cell, CellValue, Column, Sheet, Source};
    use jiff::civil::{date, datetime};

    use super::*;
    use crate::documents::formats::odf::parse_spreadsheet;
    use crate::documents::formats::zipped::fixtures::zipped;

    fn text(s: &str) -> Cell {
        Cell::new(CellValue::Text(s.into()))
    }

    fn num(n: f64) -> Cell {
        Cell::new(CellValue::Number(n))
    }

    fn formula(s: &str) -> Cell {
        Cell::new(CellValue::Formula(s.into()))
    }

    fn with(mut cell: Cell, format: &str) -> Cell {
        cell.format = Some(format.into());
        cell
    }

    fn budget() -> Workbook {
        let mut bold_total = text("Total");
        bold_total.bold = true;
        Workbook {
            sheets: vec![
                Sheet {
                    name: "Budget".into(),
                    columns: vec![
                        Column { width: Some(14.5), format: None },
                        Column { width: None, format: Some("#,##0.00".into()) },
                        Column { width: Some(10.0), format: Some("0%".into()) },
                    ],
                    rows: vec![
                        vec![text("Item"), text("Cost"), text("Share")],
                        vec![text("Rent"), num(1200.0), num(0.5)],
                        vec![text("Food, drink"), num(300.25), num(0.25)],
                        vec![bold_total, formula("SUM(B2:B3)"), formula("SUM(C2:C3)")],
                        vec![
                            text("When"),
                            Cell::new(CellValue::Date(date(2026, 12, 14))),
                            with(Cell::new(CellValue::Date(date(2026, 1, 5))), "dd/mm/yyyy"),
                        ],
                        vec![
                            text("At"),
                            Cell::new(CellValue::DateTime(datetime(2026, 12, 14, 9, 30, 0, 0))),
                            Cell::new(CellValue::Bool(true)),
                        ],
                        vec![
                            Cell::default(),
                            with(num(9.5), "\"$\"#,##0.00"),
                            with(num(0.125), "0.0%"),
                        ],
                        vec![
                            text("  lead  and  gap\tTab\nline two\n\nend "),
                            with(num(3.0), "[$€]#,##0.00"),
                            with(num(4.0), "#,##0.00 €"),
                        ],
                    ],
                    header: true,
                },
                Sheet {
                    name: "Notes & 'more' stuff".into(),
                    columns: vec![],
                    rows: vec![vec![text("a < b")], vec![], vec![Cell::default(), text("c")]],
                    header: false,
                },
            ],
        }
    }

    #[test]
    fn a_workbook_comes_back_exactly() {
        let book = budget();
        let bytes = write(&book).unwrap();
        let loaded = load(&bytes).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty(), "{:?}", loaded.left_out);
        assert_eq!(loaded.source, Source::Sheets(book));
    }

    #[test]
    fn every_part_is_well_formed_and_the_mimetype_comes_first() {
        let bytes = write(&budget()).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
        assert_eq!(zip.by_index(0).unwrap().name().unwrap(), "mimetype");
        for name in
            ["content.xml", "styles.xml", "settings.xml", "meta.xml", "META-INF/manifest.xml"]
        {
            let mut part = String::new();
            std::io::Read::read_to_string(&mut zip.by_name(name).unwrap(), &mut part).unwrap();
            roxmltree::Document::parse(&part).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[test]
    fn formulas_are_written_without_a_value() {
        let bytes = write(&budget()).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
        let mut content = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("content.xml").unwrap(), &mut content)
            .unwrap();
        assert!(content.contains("table:formula=\"of:=SUM([.B2:.B3])\""), "{content}");
        assert!(content.contains("office:value-type=\"percentage\""));
        assert!(content.contains("office:value-type=\"currency\" office:value=\"3\""));
        assert!(content.contains("style:use-optimal-column-width=\"true\""));
        assert!(content.contains("style:use-optimal-column-width=\"false\""));
    }

    #[test]
    fn the_existing_reader_sees_the_words_and_the_formulas() {
        let bytes = write(&budget()).unwrap();
        let doc = parse_spreadsheet(&bytes).unwrap();
        let all: String = doc.blocks.iter().map(|b| b.text.clone()).collect::<Vec<_>>().join("\n");
        assert!(all.contains("Rent"), "{all}");
        assert!(all.contains("Food, drink"), "{all}");
        assert!(all.contains("=SUM(B2:B3)"), "{all}");
        assert!(all.contains("2026-12-14"), "{all}");
        assert!(all.contains("a < b"), "{all}");
    }

    #[test]
    fn a_format_that_is_not_understood_is_general() {
        let book = Workbook {
            sheets: vec![Sheet {
                name: "S".into(),
                columns: vec![],
                rows: vec![vec![with(num(1.5), "0.00E+00"), with(num(2.0), "[Red]0;0")]],
                header: false,
            }],
        };
        let loaded = load(&write(&book).unwrap()).unwrap();
        let Source::Sheets(back) = loaded.source else { panic!() };
        assert_eq!(back.sheets[0].rows[0], vec![num(1.5), num(2.0)]);
    }

    #[test]
    fn sheet_names_are_made_valid_and_unique() {
        let book = Workbook {
            sheets: vec![
                Sheet { name: "A/B:C".into(), ..Sheet::default() },
                Sheet { name: "a b c".into(), ..Sheet::default() },
                Sheet { name: String::new(), ..Sheet::default() },
                Sheet { name: "x".repeat(40), ..Sheet::default() },
                Sheet { name: "'quoted'".into(), ..Sheet::default() },
            ],
        };
        let loaded = load(&write(&book).unwrap()).unwrap();
        let Source::Sheets(back) = loaded.source else { panic!() };
        let names: Vec<&str> = back.sheets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["A B C", "a b c 2", "Sheet3", &"x".repeat(31), "quoted"]);
    }

    #[test]
    fn too_many_sheets_or_rows_are_refused() {
        let many = Workbook { sheets: vec![Sheet::default(); 51] };
        assert!(write(&many).is_err());
        let long = Workbook {
            sheets: vec![Sheet { rows: vec![Vec::new(); 100_001], ..Sheet::default() }],
        };
        assert!(write(&long).is_err());
    }

    #[test]
    fn an_empty_workbook_still_opens() {
        let loaded = load(&write(&Workbook::default()).unwrap()).unwrap();
        let Source::Sheets(back) = loaded.source else { panic!() };
        assert_eq!(back.sheets.len(), 1);
        assert!(back.sheets[0].rows.is_empty());
    }

    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#;

    fn elsewhere(body: &str, automatic: &str) -> Vec<u8> {
        let content = format!(
            r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{automatic}</office:automatic-styles><office:body><office:spreadsheet>{body}</office:spreadsheet></office:body></office:document-content>"#
        );
        let meta = format!(
            r#"<office:document-meta {NS}><office:meta><meta:generator>LibreOffice/7.6</meta:generator></office:meta></office:document-meta>"#
        );
        zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.spreadsheet"),
            ("content.xml", &content),
            ("meta.xml", &meta),
        ])
    }

    #[test]
    fn a_libreoffice_file_loads_with_its_repeats_and_says_what_it_leaves_out() {
        let styles = r#"
          <number:percentage-style style:name="N11"><number:number number:decimal-places="0" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
          <style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="1.2in"/></style:style>
          <style:style style:name="ce1" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N11"/>
          <style:style style:name="ce2" style:family="table-cell" style:parent-style-name="Default"><style:text-properties fo:font-weight="bold"/></style:style>"#;
        let body = r#"<table:table table:name="Data">
          <table:table-column table:style-name="co1" table:number-columns-repeated="2"/>
          <table:table-column table:number-columns-repeated="1022"/>
          <table:table-row><table:table-cell table:style-name="ce2" office:value-type="string"><text:p>Name</text:p></table:table-cell><table:table-cell office:value-type="string" table:number-columns-repeated="2"><text:p>x</text:p></table:table-cell></table:table-row>
          <table:table-row table:number-rows-repeated="2"><table:table-cell office:value-type="percentage" office:value="0.25" table:style-name="ce1"><text:p>25%</text:p></table:table-cell><table:table-cell table:formula="of:=SUM([.A2:.A3])" office:value-type="float" office:value="0.5"><text:p>0.5</text:p></table:table-cell><table:table-cell table:formula="msoxl:=A2*2" office:value-type="float" office:value="0.5"/></table:table-row>
          <table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
          </table:table>
          <table:table table:name="Merged"><table:table-row><table:table-cell table:number-columns-spanned="2" office:value-type="boolean" office:boolean-value="true"><text:p>TRUE</text:p><office:annotation><text:p>note</text:p></office:annotation></table:table-cell><table:covered-table-cell/></table:table-row></table:table>"#;
        let loaded = load(&elsewhere(body, styles)).unwrap();
        assert!(!loaded.made_here);
        assert_eq!(loaded.left_out[0], "its colours, borders and fonts");
        assert!(loaded.left_out.contains(&"merged cells".to_string()), "{:?}", loaded.left_out);
        assert!(loaded.left_out.contains(&"comments".to_string()));
        let Source::Sheets(book) = loaded.source else { panic!() };
        let data = &book.sheets[0];
        assert_eq!(data.rows.len(), 3);
        assert_eq!(
            data.rows[0],
            vec![
                Cell { value: CellValue::Text("Name".into()), format: None, bold: true },
                text("x"),
                text("x"),
            ]
        );
        assert_eq!(data.rows[1], data.rows[2]);
        assert_eq!(
            data.rows[1],
            vec![with(num(0.25), "0%"), formula("SUM(A2:A3)"), formula("A2*2"),]
        );
        // The two real columns have a width; the thousand default ones are dropped.
        assert_eq!(data.columns.len(), 2);
        assert!(data.columns[0].width.is_some());
        assert_eq!(book.sheets[1].rows[0][0], Cell::new(CellValue::Bool(true)));
    }

    #[test]
    fn a_time_cell_is_a_part_of_a_day() {
        let body = r#"<table:table table:name="T"><table:table-row><table:table-cell office:value-type="time" office:time-value="PT12H00M00S"/></table:table-row></table:table>"#;
        let loaded = load(&elsewhere(body, "")).unwrap();
        let Source::Sheets(book) = loaded.source else { panic!() };
        assert_eq!(book.sheets[0].rows[0][0], num(0.5));
    }

    #[test]
    fn what_is_not_a_spreadsheet_is_refused() {
        assert!(load(b"not a zip").is_err());
        let text = zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("content.xml", "<x/>"),
        ]);
        assert!(load(&text).is_err());
    }
}
