//! An OpenDocument text (`.odt`): written from a text document's blocks, and
//! read back into them to be changed.
//!
//! Writing mirrors the Word writer block for block (see
//! `docs/plans/making-documents.md`): a package of `content.xml` (the
//! automatic styles a use needs, and the text), `styles.xml` (the named
//! styles, the page and its footer with a page number), `meta.xml` (the
//! title, and this app as the program that wrote it), the manifest and the
//! pictures. LibreOffice opens it as a document of its own, and so does Word.
//!
//! Loading reads this app's own files back exactly -- what the format has no
//! element for is told apart by how the writer marked it, see [`writer`] --
//! and a file from elsewhere as far as blocks hold it, with what they do not
//! hold named in `left_out`: see [`loader`]. Both end in Markdown through
//! [`markdown::print`], which is what a model reads and edits.
//!
//! - [`common`]: the namespaces, the named styles and the list styles.
//! - [`writer`]: blocks to `content.xml` and the package.
//! - [`sheet`]: the styles of a file, read.
//! - [`loader`]: a file to blocks.

mod common;
mod loader;
mod sheet;
mod writer;

use jatayu_core::authoring::{Loaded, Pictures, Source, TextBody, TextDoc};

use crate::documents::formats::markdown::{self, Block};
use crate::documents::formats::package;
use crate::documents::formats::{ParseError, WriteError};

/// `doc`, whose Markdown is `blocks`, as an OpenDocument text (`.odt`).
pub fn write(doc: &TextDoc, blocks: &[Block], pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    writer::write(doc, blocks, pictures)
}

/// An OpenDocument text read back into Markdown and the pictures in it.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let read = loader::read(bytes)?;
    let made_here = package::odf_made_here(bytes);
    let left_out = if made_here {
        Vec::new()
    } else {
        let mut left_out = vec!["the fonts, colours and spacing it was given".to_string()];
        left_out.extend(read.left_out);
        left_out
    };
    Ok(Loaded {
        source: Source::Text(TextDoc {
            title: read.title,
            body: TextBody::Markdown(markdown::print(&read.blocks)),
            paper: read.paper,
        }),
        pictures: read.pictures,
        made_here,
        left_out,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use jatayu_core::authoring::{Paper, Picture};

    use super::*;
    use crate::documents::formats::markdown::{Align, Inline, Item, List, Style, Table};
    use crate::documents::formats::odf::parse_text;
    use crate::documents::formats::zipped::fixtures::zipped;

    fn text(words: &str) -> Inline {
        Inline::plain(words)
    }

    fn styled(words: &str, bold: bool, italic: bool, strike: bool, code: bool) -> Inline {
        Inline::Text { text: words.into(), style: Style { bold, italic, strike, code } }
    }

    fn para(words: &str) -> Block {
        Block::Paragraph(vec![text(words)])
    }

    fn doc(title: &str, paper: Paper) -> TextDoc {
        TextDoc { title: title.into(), body: TextBody::Markdown(String::new()), paper }
    }

    fn picture(width: u32, height: u32) -> Picture {
        Picture { mime: "image/png".into(), bytes: b"\x89PNG not really".to_vec(), width, height }
    }

    fn made(blocks: &[Block]) -> Vec<u8> {
        write(&doc("Plan", Paper::A4), blocks, &Pictures::new()).unwrap()
    }

    fn blocks_of(bytes: &[u8]) -> Vec<Block> {
        loader::read(bytes).unwrap().blocks
    }

    fn rich() -> Vec<Block> {
        vec![
            Block::Heading { level: 1, text: vec![text("The plan")] },
            Block::Paragraph(vec![
                text("Plain, "),
                styled("bold", true, false, false, false),
                text(" and "),
                styled("both", true, true, false, false),
                text(" and "),
                styled("struck", false, false, true, false),
                text(" and "),
                styled("code", false, false, false, true),
                text(" with a "),
                Inline::Link {
                    href: "https://example.com/a?b=1&c=2".into(),
                    text: vec![styled("link", false, true, false, false)],
                },
                Inline::Break,
                text("after a break,  two  spaces\tand a tab "),
            ]),
            Block::Heading { level: 3, text: vec![text("Lists")] },
            Block::List(List {
                start: None,
                items: vec![
                    Item {
                        task: None,
                        blocks: vec![
                            para("first"),
                            Block::List(List {
                                start: Some(1),
                                items: vec![
                                    Item { task: None, blocks: vec![para("nested one")] },
                                    Item { task: None, blocks: vec![para("nested two")] },
                                ],
                            }),
                        ],
                    },
                    Item { task: Some(false), blocks: vec![para("to do")] },
                    Item {
                        task: Some(true),
                        blocks: vec![Block::Paragraph(vec![
                            styled("done", true, false, false, false),
                            text(" thing"),
                        ])],
                    },
                ],
            }),
            Block::List(List {
                start: Some(3),
                items: vec![
                    Item { task: None, blocks: vec![para("third"), para("more on the third")] },
                    Item { task: None, blocks: vec![para("fourth")] },
                ],
            }),
            Block::Table(Table {
                align: vec![Align::None, Align::Right, Align::Center, Align::Left],
                head: vec![
                    vec![text("Name")],
                    vec![text("Qty")],
                    vec![text("Mid")],
                    vec![text("Left")],
                ],
                rows: vec![
                    vec![
                        vec![text("Apples")],
                        vec![text("3")],
                        vec![styled("x", true, false, false, false)],
                        vec![text("a"), Inline::Break, text("b")],
                    ],
                    vec![vec![text("Pears")], vec![text("12")], vec![], vec![text("<&>")]],
                ],
            }),
            Block::Code {
                lang: "rust".into(),
                text: "fn main() {\n    let x = 1;\n\n\tdone();\n}".into(),
            },
            Block::Code { lang: String::new(), text: "one line".into() },
            Block::Quote(vec![
                para("A quote"),
                Block::List(List {
                    start: None,
                    items: vec![Item { task: None, blocks: vec![para("inside it")] }],
                }),
                Block::Quote(vec![para("and deeper")]),
            ]),
            Block::Quote(vec![para("a second quote")]),
            Block::Rule,
            Block::PageBreak,
            para("On a new page"),
            Block::PageBreak,
            Block::Heading { level: 2, text: vec![text("Another page")] },
            Block::PageBreak,
            Block::List(List {
                start: None,
                items: vec![Item { task: None, blocks: vec![para("a list opens it")] }],
            }),
            Block::PageBreak,
            Block::Quote(vec![para("so does a quote")]),
            Block::PageBreak,
            Block::Table(Table {
                align: vec![Align::None],
                head: vec![vec![text("H")]],
                rows: vec![vec![vec![text("c")]]],
            }),
            Block::PageBreak,
            Block::PageBreak,
            Block::Code { lang: "c++".into(), text: "int x;".into() },
            Block::PageBreak,
        ]
    }

    fn zip_parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        (0..zip.len())
            .map(|at| {
                let mut file = zip.by_index(at).unwrap();
                let mut data = Vec::new();
                file.read_to_end(&mut data).unwrap();
                (file.name().unwrap().to_string(), data)
            })
            .collect()
    }

    fn part(bytes: &[u8], name: &str) -> String {
        let (_, data) = zip_parts(bytes).into_iter().find(|(n, _)| n == name).unwrap();
        String::from_utf8(data).unwrap()
    }

    #[test]
    fn what_is_written_is_read_back_exactly() {
        let blocks = rich();
        let bytes = made(&blocks);
        let back = blocks_of(&bytes);
        assert_eq!(back.len(), blocks.len(), "{back:#?}");
        for (at, (got, want)) in back.iter().zip(&blocks).enumerate() {
            assert_eq!(got, want, "block {at}");
        }
    }

    #[test]
    fn the_package_is_a_valid_opendocument() {
        let with = {
            let mut pictures = Pictures::new();
            pictures.insert("files:a".into(), picture(400, 300));
            write(
                &doc("Plan", Paper::A4),
                &[
                    para("x"),
                    Block::Paragraph(vec![Inline::Picture {
                        key: "files:a".into(),
                        alt: "A".into(),
                    }]),
                    Block::Table(Table {
                        align: vec![Align::None],
                        head: vec![vec![text("h")]],
                        rows: vec![],
                    }),
                ],
                &pictures,
            )
            .unwrap()
        };
        for bytes in [made(&rich()), with] {
            let parts = zip_parts(&bytes);
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).unwrap();
            {
                let first = zip.by_index(0).unwrap();
                assert_eq!(first.name().unwrap(), "mimetype");
                assert_eq!(first.compression(), zip::CompressionMethod::Stored);
            }
            assert_eq!(parts[0].1, b"application/vnd.oasis.opendocument.text");
            let manifest = part(&bytes, "META-INF/manifest.xml");
            for (name, _) in &parts {
                if name == "mimetype" || name == "META-INF/manifest.xml" {
                    continue;
                }
                assert!(manifest.contains(&format!("manifest:full-path=\"{name}\"")), "{name}");
            }
            assert!(manifest.contains("manifest:version=\"1.3\""));
            let mut defined = std::collections::HashSet::new();
            let mut used = std::collections::HashSet::new();
            for name in ["content.xml", "styles.xml", "meta.xml", "META-INF/manifest.xml"] {
                let xml = part(&bytes, name);
                let doc =
                    roxmltree::Document::parse(&xml).unwrap_or_else(|e| panic!("{name}: {e}"));
                if name != "META-INF/manifest.xml" {
                    assert_eq!(
                        doc.root_element().attribute((
                            "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
                            "version"
                        )),
                        Some("1.3"),
                        "{name}"
                    );
                }
                for node in doc.descendants().filter(|n| n.is_element()) {
                    if (node.tag_name().name() == "style" || node.tag_name().name() == "list-style")
                        && let Some(n) = node.attributes().find(|a| a.name() == "name")
                    {
                        defined.insert(n.value().to_string());
                    }
                    for a in node.attributes() {
                        if matches!(
                            a.name(),
                            "style-name"
                                | "parent-style-name"
                                | "visited-style-name"
                                | "next-style-name"
                        ) && node.tag_name().name() != "style"
                            || (node.tag_name().name() == "style"
                                && matches!(a.name(), "parent-style-name" | "next-style-name"))
                        {
                            used.insert(a.value().to_string());
                        }
                    }
                }
            }
            for name in &used {
                assert!(defined.contains(name), "style {name} is used and not defined");
            }
        }
    }

    #[test]
    fn the_existing_reader_finds_the_words() {
        let parsed = parse_text(&made(&rich())).unwrap();
        let all: String =
            parsed.blocks.iter().map(|b| b.text.clone()).collect::<Vec<_>>().join("\n");
        for words in
            ["The plan", "Plain, bold and both", "nested two", "Apples", "inside it", "fn main()"]
        {
            assert!(all.contains(words), "{words} in {all}");
        }
        assert_eq!(parsed.meta.title, "Plan");
    }

    #[test]
    fn it_says_this_app_wrote_it_and_gives_the_title_and_paper_back() {
        let bytes =
            write(&doc("Quarterly <plan> & more", Paper::Letter), &[para("x")], &Pictures::new())
                .unwrap();
        assert!(package::odf_made_here(&bytes));
        let loaded = load(&bytes).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty());
        let Source::Text(back) = loaded.source else { panic!("not text") };
        assert_eq!(back.title, "Quarterly <plan> & more");
        assert_eq!(back.paper, Paper::Letter);
        let a4 = load(&made(&[para("x")])).unwrap();
        let Source::Text(back) = a4.source else { panic!("not text") };
        assert_eq!(back.paper, Paper::A4);
        let styles = part(&bytes, "styles.xml");
        assert!(styles.contains("fo:page-width=\"21.590cm\""), "{styles}");
        assert!(styles.contains("<text:page-number"));
    }

    #[test]
    fn pictures_go_in_and_come_back_as_numbered_keys() {
        let mut pictures = Pictures::new();
        pictures.insert("files:a".into(), picture(400, 300));
        pictures.insert(
            "picture:9".into(),
            Picture {
                mime: "image/jpeg".into(),
                bytes: b"jpeg bytes".to_vec(),
                width: 4000,
                height: 100,
            },
        );
        let blocks = vec![
            Block::Paragraph(vec![Inline::Picture {
                key: "files:a".into(),
                alt: "Alone <one>".into(),
            }]),
            Block::Paragraph(vec![
                text("see "),
                Inline::Picture { key: "picture:9".into(), alt: String::new() },
                text(" and again "),
                Inline::Picture { key: "files:a".into(), alt: "A".into() },
                // No bytes for this one: left out.
                Inline::Picture { key: "files:missing".into(), alt: "gone".into() },
            ]),
            Block::Paragraph(vec![Inline::Picture {
                key: "files:missing".into(),
                alt: "gone".into(),
            }]),
        ];
        let bytes = write(&doc("", Paper::A4), &blocks, &pictures).unwrap();
        let names: Vec<String> = zip_parts(&bytes).into_iter().map(|(n, _)| n).collect();
        assert!(names.contains(&"Pictures/image1.png".to_string()), "{names:?}");
        assert!(names.contains(&"Pictures/image2.jpeg".to_string()), "{names:?}");
        let manifest = part(&bytes, "META-INF/manifest.xml");
        assert!(manifest.contains("Pictures/image1.png\" manifest:media-type=\"image/png\""));
        assert!(manifest.contains("Pictures/image2.jpeg\" manifest:media-type=\"image/jpeg\""));
        // 4000 x 100 pixels is far wider than the text: scaled to fit it.
        let content = part(&bytes, "content.xml");
        assert!(content.contains("svg:width=\"17.000cm\""), "{content}");

        let loaded = load(&bytes).unwrap();
        assert!(loaded.made_here);
        assert_eq!(loaded.pictures.len(), 2);
        let one = &loaded.pictures["picture:1"];
        assert_eq!((one.mime.as_str(), one.width, one.height), ("image/png", 0, 0));
        assert_eq!(one.bytes, pictures["files:a"].bytes);
        assert_eq!(loaded.pictures["picture:2"].mime, "image/jpeg");
        let back = blocks_of(&bytes);
        assert_eq!(
            back,
            vec![
                Block::Paragraph(vec![Inline::Picture {
                    key: "picture:1".into(),
                    alt: "Alone <one>".into()
                }]),
                Block::Paragraph(vec![
                    text("see "),
                    Inline::Picture { key: "picture:2".into(), alt: String::new() },
                    text(" and again "),
                    Inline::Picture { key: "picture:1".into(), alt: "A".into() },
                ]),
            ]
        );
    }

    #[test]
    fn xml_that_would_break_the_file_is_escaped_or_dropped() {
        let blocks = vec![
            para("a < b & c > \"d\" 'e' \u{1}\u{7}control"),
            Block::Paragraph(vec![Inline::Link {
                href: "https://x.test/?a=1&b=\"2\"".into(),
                text: vec![text("go")],
            }]),
        ];
        let bytes = write(&doc("T\u{1}itle", Paper::A4), &blocks, &Pictures::new()).unwrap();
        for name in ["content.xml", "meta.xml"] {
            roxmltree::Document::parse(&part(&bytes, name)).unwrap();
        }
        let back = blocks_of(&bytes);
        assert_eq!(back[0], para("a < b & c > \"d\" 'e' control"));
        assert_eq!(
            back[1],
            Block::Paragraph(vec![Inline::Link {
                href: "https://x.test/?a=1&b=\"2\"".into(),
                text: vec![text("go")]
            }])
        );
    }

    #[test]
    fn a_link_that_goes_nowhere_outside_the_app_is_only_its_words() {
        let blocks = vec![Block::Paragraph(vec![
            Inline::Link { href: "files:abc".into(), text: vec![text("my file")] },
            text(" and "),
            Inline::Link { href: "mailto:a@b.test".into(), text: vec![text("mail")] },
        ])];
        let back = blocks_of(&made(&blocks));
        assert_eq!(
            back,
            vec![Block::Paragraph(vec![
                text("my file and "),
                Inline::Link { href: "mailto:a@b.test".into(), text: vec![text("mail")] },
            ])]
        );
    }

    #[test]
    fn a_numbered_list_that_does_not_start_at_one_says_so() {
        let blocks = vec![Block::List(List {
            start: Some(7),
            items: vec![Item { task: None, blocks: vec![para("seven")] }],
        })];
        let bytes = made(&blocks);
        assert!(part(&bytes, "content.xml").contains("text:start-value=\"7\""));
        assert_eq!(blocks_of(&bytes), blocks);
    }

    // ---- files from elsewhere ----------------------------------------------

    const OFFICE: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
        xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
        xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
        xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
        xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
        xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
        xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
        xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
        xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
        xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:version=\"1.3\"";

    fn libreoffice(body: &str) -> Vec<u8> {
        let content = format!(
            "<office:document-content {OFFICE}><office:automatic-styles>\
             <style:style style:name=\"P1\" style:family=\"paragraph\" \
             style:parent-style-name=\"Heading_20_1\"/>\
             <style:style style:name=\"P2\" style:family=\"paragraph\" \
             style:parent-style-name=\"Standard\" style:master-page-name=\"Standard\"/>\
             <style:style style:name=\"P3\" style:family=\"paragraph\" \
             style:parent-style-name=\"Standard\"><style:paragraph-properties \
             fo:break-before=\"page\"/></style:style>\
             <style:style style:name=\"T1\" style:family=\"text\">\
             <style:text-properties fo:font-weight=\"bold\"/></style:style>\
             <style:style style:name=\"T2\" style:family=\"text\" \
             style:parent-style-name=\"Source_20_Text\"/>\
             <style:style style:name=\"Tbl1\" style:family=\"table\"/>\
             <style:style style:name=\"Ctr\" style:family=\"paragraph\" \
             style:parent-style-name=\"Table_20_Heading\"/>\
             <text:list-style style:name=\"L1\">\
             <text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"\u{2022}\"/>\
             <text:list-level-style-bullet text:level=\"2\" text:bullet-char=\"\u{25E6}\"/>\
             </text:list-style>\
             <text:list-style style:name=\"L2\">\
             <text:list-level-style-number text:level=\"1\" style:num-format=\"1\"/>\
             </text:list-style></office:automatic-styles>\
             <office:body><office:text>{body}</office:text></office:body></office:document-content>"
        );
        let styles = format!(
            "<office:document-styles {OFFICE}><office:styles>\
             <style:style style:name=\"Standard\" style:family=\"paragraph\"/>\
             <style:style style:name=\"Heading_20_1\" style:display-name=\"Heading 1\" \
             style:family=\"paragraph\" style:default-outline-level=\"1\"/>\
             <style:style style:name=\"Preformatted_20_Text\" \
             style:display-name=\"Preformatted Text\" style:family=\"paragraph\"/>\
             <style:style style:name=\"Quotations\" style:family=\"paragraph\"/>\
             <style:style style:name=\"Table_20_Heading\" style:family=\"paragraph\">\
             <style:paragraph-properties fo:text-align=\"center\"/></style:style>\
             <style:style style:name=\"Source_20_Text\" style:family=\"text\"/>\
             </office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\">\
             <style:page-layout-properties fo:page-width=\"8.5in\" fo:page-height=\"11in\"/>\
             </style:page-layout></office:automatic-styles><office:master-styles>\
             <style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">\
             <style:footer><text:p>Company confidential <text:page-number/></text:p></style:footer>\
             </style:master-page></office:master-styles></office:document-styles>"
        );
        let meta = "<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
            xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
            xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><office:meta>\
            <meta:generator>LibreOffice/24.2</meta:generator><dc:title>From Writer</dc:title>\
            </office:meta></office:document-meta>";
        zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("content.xml", &content),
            ("styles.xml", &styles),
            ("meta.xml", meta),
            ("Pictures/100.png", "pngbytes"),
        ])
    }

    #[test]
    fn a_file_from_libreoffice_is_read_as_far_as_blocks_go_and_says_what_it_leaves_out() {
        let body = "\
            <text:p text:style-name=\"P2\"><text:span text:style-name=\"T1\">Report</text:span></text:p>\
            <text:p text:style-name=\"P1\">A title in a converter's style</text:p>\
            <text:h text:outline-level=\"2\">Section</text:h>\
            <text:p text:style-name=\"Standard\">Some  text\n   with <text:span text:style-name=\"T1\">bold</text:span> \
            and <text:span text:style-name=\"T2\">code</text:span>, a <text:a xlink:href=\"https://e.test/\">link</text:a>\
            <text:note><text:note-body><text:p>foot</text:p></text:note-body></text:note>\
            <office:annotation><dc:creator>x</dc:creator><text:p>comment</text:p></office:annotation>.</text:p>\
            <text:p text:style-name=\"Standard\"/>\
            <text:list text:style-name=\"L1\"><text:list-item><text:p>one</text:p>\
            <text:list><text:list-item><text:p>one-a</text:p></text:list-item></text:list></text:list-item>\
            <text:list-item><text:p>two</text:p></text:list-item></text:list>\
            <text:list text:style-name=\"L2\"><text:list-item><text:p>first</text:p></text:list-item></text:list>\
            <text:p text:style-name=\"Quotations\">q1</text:p><text:p text:style-name=\"Quotations\">q2</text:p>\
            <text:p text:style-name=\"Preformatted_20_Text\">a = 1</text:p>\
            <text:p text:style-name=\"Preformatted_20_Text\">b = 2</text:p>\
            <table:table table:name=\"T\" table:style-name=\"Tbl1\">\
            <table:table-column table:number-columns-repeated=\"2\"/>\
            <table:table-row><table:table-cell><text:p text:style-name=\"Ctr\">H1</text:p></table:table-cell>\
            <table:table-cell table:number-columns-spanned=\"1\"><text:p>H2</text:p></table:table-cell></table:table-row>\
            <table:table-row><table:table-cell><text:p>a</text:p></table:table-cell>\
            <table:table-cell><text:p>b</text:p><text:p>c</text:p></table:table-cell></table:table-row>\
            </table:table>\
            <text:p text:style-name=\"P3\">After a break</text:p>\
            <text:p><draw:frame text:anchor-type=\"as-char\"><draw:image xlink:href=\"Pictures/100.png\"/>\
            <svg:title>Logo</svg:title></draw:frame></text:p>\
            <text:p><draw:frame><draw:text-box><text:p>boxed</text:p></draw:text-box></draw:frame></text:p>\
            <text:tracked-changes><text:changed-region/></text:tracked-changes>";
        let bytes = libreoffice(body);
        let read = loader::read(&bytes).unwrap();
        let blocks = read.blocks;
        assert_eq!(read.title, "From Writer");
        assert_eq!(read.paper, Paper::Letter);
        let mut it = blocks.into_iter();
        assert_eq!(
            it.next(),
            Some(Block::Paragraph(vec![styled("Report", true, false, false, false)])),
            "the first paragraph's page style is not a page break"
        );
        assert_eq!(
            it.next(),
            Some(Block::Heading { level: 1, text: vec![text("A title in a converter's style")] })
        );
        assert_eq!(it.next(), Some(Block::Heading { level: 2, text: vec![text("Section")] }));
        assert_eq!(
            it.next(),
            Some(Block::Paragraph(vec![
                text("Some text with "),
                styled("bold", true, false, false, false),
                text(" and "),
                styled("code", false, false, false, true),
                text(", a "),
                Inline::Link { href: "https://e.test/".into(), text: vec![text("link")] },
                text("."),
            ]))
        );
        assert_eq!(
            it.next(),
            Some(Block::List(List {
                start: None,
                items: vec![
                    Item {
                        task: None,
                        blocks: vec![
                            para("one"),
                            Block::List(List {
                                start: None,
                                items: vec![Item { task: None, blocks: vec![para("one-a")] }],
                            }),
                        ],
                    },
                    Item { task: None, blocks: vec![para("two")] },
                ],
            }))
        );
        assert_eq!(
            it.next(),
            Some(Block::List(List {
                start: Some(1),
                items: vec![Item { task: None, blocks: vec![para("first")] }],
            }))
        );
        assert_eq!(it.next(), Some(Block::Quote(vec![para("q1"), para("q2")])));
        assert_eq!(
            it.next(),
            Some(Block::Code { lang: String::new(), text: "a = 1\nb = 2".into() })
        );
        assert_eq!(
            it.next(),
            Some(Block::Table(Table {
                align: vec![Align::None, Align::None],
                head: vec![vec![text("H1")], vec![text("H2")]],
                rows: vec![vec![vec![text("a")], vec![text("b"), Inline::Break, text("c")]]],
            }))
        );
        assert_eq!(it.next(), Some(Block::PageBreak));
        assert_eq!(it.next(), Some(para("After a break")));
        assert_eq!(
            it.next(),
            Some(Block::Paragraph(vec![Inline::Picture {
                key: "picture:1".into(),
                alt: "Logo".into()
            }]))
        );
        assert_eq!(it.next(), None);
        assert_eq!(read.pictures["picture:1"].bytes, b"pngbytes");

        let loaded = load(&bytes).unwrap();
        assert!(!loaded.made_here);
        assert!(loaded.left_out[0].contains("fonts"), "{:?}", loaded.left_out);
        for what in
            ["footnotes", "comments", "text boxes", "tracked changes", "headers and footers"]
        {
            assert!(
                loaded.left_out.iter().any(|l| l.contains(what)),
                "{what}: {:?}",
                loaded.left_out
            );
        }
        assert!(loaded.pictures.contains_key("picture:1"));
    }

    #[test]
    fn what_is_not_an_opendocument_text_is_an_error() {
        assert!(load(b"not a zip").is_err());
        assert!(load(b"").is_err());
        let slides = zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.presentation"),
            ("content.xml", "<x/>"),
        ]);
        assert!(load(&slides).is_err());
        let empty = zipped(&[
            ("mimetype", "application/vnd.oasis.opendocument.text"),
            ("content.xml", &format!("<office:document-content {OFFICE}/>")),
        ]);
        let loaded = load(&empty).unwrap();
        assert!(!loaded.made_here);
    }

    #[test]
    fn a_hostile_file_is_bounded() {
        // Lists nested past what is read, and a row of a billion cells: no overflow, no hang.
        let mut body = String::new();
        for _ in 0..40 {
            body.push_str("<text:list><text:list-item>");
        }
        body.push_str("<text:p>deep</text:p>");
        for _ in 0..40 {
            body.push_str("</text:list-item></text:list>");
        }
        body.push_str(
            "<table:table><table:table-row><table:table-cell table:number-columns-repeated=\"999999999\">\
             <text:p>x</text:p></table:table-cell></table:table-row></table:table>",
        );
        let bytes = libreoffice(&body);
        let read = loader::read(&bytes).unwrap();
        assert!(read.left_out.iter().any(|l| l.contains("nested deeper")), "{:?}", read.left_out);
    }
}
