//! What every zipped format's writer shares: the zip itself, escaping text
//! for XML, and the properties parts that say who wrote the file -- and the
//! check of those parts that says a file was made here.
//!
//! Office Open XML (`.docx`, `.pptx`, `.xlsx`) and OpenDocument (`.odt`,
//! `.odp`, `.ods`) are both a zip of XML parts. Each format's module writes
//! its own parts; this is the rest.

use std::io::{Cursor, Read, Write};

use jatayu_core::authoring::GENERATOR;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::WriteError;

/// The most of a properties part read to see who wrote a file.
const PROPS_BYTES: u64 = 256 * 1024;

/// A zip being written, in memory.
pub struct Package {
    zip: ZipWriter<Cursor<Vec<u8>>>,
}

impl Default for Package {
    fn default() -> Self {
        Self::new()
    }
}

impl Package {
    pub fn new() -> Self {
        Self { zip: ZipWriter::new(Cursor::new(Vec::new())) }
    }

    /// Add a part as it is, uncompressed: an OpenDocument's `mimetype`, which
    /// must be the first part and stored, and a picture, which compressing
    /// again would only slow.
    pub fn stored(&mut self, name: &str, bytes: &[u8]) -> Result<(), WriteError> {
        self.add(name, bytes, CompressionMethod::Stored)
    }

    /// Add a part, compressed.
    pub fn deflated(&mut self, name: &str, bytes: &[u8]) -> Result<(), WriteError> {
        self.add(name, bytes, CompressionMethod::Deflated)
    }

    fn add(
        &mut self,
        name: &str,
        bytes: &[u8],
        method: CompressionMethod,
    ) -> Result<(), WriteError> {
        let options = SimpleFileOptions::default().compression_method(method);
        self.zip.start_file(name, options).map_err(failed)?;
        self.zip.write_all(bytes).map_err(|e| failed(e.to_string()))
    }

    /// The finished zip.
    pub fn finish(self) -> Result<Vec<u8>, WriteError> {
        Ok(self.zip.finish().map_err(failed)?.into_inner())
    }
}

fn failed(error: impl ToString) -> WriteError {
    WriteError(format!("the file could not be put together: {}", error.to_string()))
}

/// `text` made safe for XML, as element text or inside a double-quoted
/// attribute: the five special characters escaped, and the characters XML
/// 1.0 does not allow at all (most control characters, lone surrogates'
/// stand-ins, U+FFFE and U+FFFF) left out.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 => {}
            '\u{FFFE}' | '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Now, as the properties parts spell a time: `2026-12-14T09:30:00Z`.
pub fn now_w3c() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

// ---- Office Open XML -------------------------------------------------------

/// `docProps/core.xml`: the title, and when it was written.
pub fn ooxml_core_props(title: &str) -> String {
    let now = now_w3c();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <cp:coreProperties \
         xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
         <dc:title>{}</dc:title>\
         <dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created>\
         <dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified>\
         </cp:coreProperties>",
        esc(title)
    )
}

/// `docProps/app.xml`: the program that wrote the file, which is what
/// [`ooxml_made_here`] reads.
pub fn ooxml_app_props() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Properties \
         xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" \
         xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">\
         <Application>{}</Application></Properties>",
        esc(GENERATOR)
    )
}

/// The package relationships every Office file has: the main part, and the
/// two properties parts above. `main_type` is the main part's relationship
/// type (`.../officeDocument`), `main` its name (`word/document.xml`).
pub fn ooxml_root_rels(main: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" \
         Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" \
         Target=\"{main}\"/>\
         <Relationship Id=\"rId2\" \
         Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" \
         Target=\"docProps/core.xml\"/>\
         <Relationship Id=\"rId3\" \
         Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" \
         Target=\"docProps/app.xml\"/>\
         </Relationships>"
    )
}

/// Whether an Office file says this app wrote it: its `docProps/app.xml`
/// names [`GENERATOR`] as its application. Word, PowerPoint, Excel and
/// LibreOffice each put their own name there when they save, so a file the
/// person has since changed elsewhere is not one.
pub fn ooxml_made_here(bytes: &[u8]) -> bool {
    part_text(bytes, "docProps/app.xml")
        .is_some_and(|xml| tag_text(&xml, "Application").is_some_and(|app| app.trim() == GENERATOR))
}

// ---- OpenDocument ----------------------------------------------------------

/// `meta.xml`: the title, when, and the program that wrote the file, which
/// is what [`odf_made_here`] reads.
pub fn odf_meta(title: &str) -> String {
    let now = now_w3c();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-meta \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.3\">\
         <office:meta><meta:generator>{}</meta:generator><dc:title>{}</dc:title>\
         <meta:creation-date>{now}</meta:creation-date><dc:date>{now}</dc:date>\
         </office:meta></office:document-meta>",
        esc(GENERATOR),
        esc(title)
    )
}

/// `META-INF/manifest.xml` for a package of media type `mime` holding
/// `parts`, each a name and its media type. The root, `content.xml`,
/// `styles.xml` and `meta.xml` are always listed; pass the rest (pictures).
pub fn odf_manifest(mime: &str, parts: &[(String, String)]) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <manifest:manifest \
         xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" \
         manifest:version=\"1.3\">\
         <manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" \
         manifest:media-type=\"{mime}\"/>\
         <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>"
    );
    for (name, kind) in parts {
        out.push_str(&format!(
            "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>",
            esc(name),
            esc(kind)
        ));
    }
    out.push_str("</manifest:manifest>");
    out
}

/// Begin an OpenDocument package: its `mimetype` part, first and stored as
/// the format requires.
pub fn odf_package(mime: &str) -> Result<Package, WriteError> {
    let mut package = Package::new();
    package.stored("mimetype", mime.as_bytes())?;
    Ok(package)
}

/// Whether an OpenDocument file says this app wrote it: its `meta.xml`'s
/// `meta:generator` starts with [`GENERATOR`]. LibreOffice writes its own
/// there when it saves.
pub fn odf_made_here(bytes: &[u8]) -> bool {
    part_text(bytes, "meta.xml").is_some_and(|xml| {
        tag_text(&xml, "meta:generator").is_some_and(|g| g.trim().starts_with(GENERATOR))
    })
}

// ---- reading a part back ---------------------------------------------------

/// One part of a zip as text, if it is there and small.
fn part_text(bytes: &[u8], name: &str) -> Option<String> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).ok()?;
    let part = zip.by_name(name).ok()?;
    if part.size() > PROPS_BYTES {
        return None;
    }
    let mut text = String::new();
    part.take(PROPS_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The text of the first `<tag>` element in `xml`, unescaped only as far as
/// a name needs. Enough for the properties parts, which this reads alone.
fn tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find("</")? + start;
    Some(xml[start..end].replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_keeps_text_and_drops_what_xml_forbids() {
        assert_eq!(esc("a < b & \"c\" > 'd'"), "a &lt; b &amp; &quot;c&quot; &gt; &apos;d&apos;");
        assert_eq!(esc("tab\there\u{1}\u{FFFF}"), "tab\there");
    }

    #[test]
    fn an_office_package_says_who_wrote_it() {
        let mut package = Package::new();
        package.deflated("docProps/app.xml", ooxml_app_props().as_bytes()).unwrap();
        let bytes = package.finish().unwrap();
        assert!(ooxml_made_here(&bytes));

        let mut theirs = Package::new();
        theirs
            .deflated(
                "docProps/app.xml",
                b"<Properties><Application>Microsoft Office Word</Application></Properties>",
            )
            .unwrap();
        assert!(!ooxml_made_here(&theirs.finish().unwrap()));
        assert!(!ooxml_made_here(b"not a zip"));
    }

    #[test]
    fn an_opendocument_package_says_who_wrote_it() {
        let mut package = odf_package("application/vnd.oasis.opendocument.text").unwrap();
        package.deflated("meta.xml", odf_meta("Plan").as_bytes()).unwrap();
        let bytes = package.finish().unwrap();
        assert!(odf_made_here(&bytes));
        // The mimetype is the first part, stored.
        let mut zip = ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
        let first = zip.by_index(0).unwrap();
        assert_eq!(first.name().unwrap(), "mimetype");
        assert_eq!(first.compression(), CompressionMethod::Stored);
    }
}
