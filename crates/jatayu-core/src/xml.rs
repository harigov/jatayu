//! What is asked of XML somebody else wrote before a parser reads it.
//!
//! The parser used for documents, lists of feeds and drawings takes a stack
//! frame for every element inside another, and so do the readers that walk what
//! it makes. A stack overflow is not a panic `catch_unwind` can catch -- it
//! aborts the whole app -- so the text is looked over first, without recursion.

/// Deeper than this and what should be a document is not one. Real files stay
/// well under a hundred, nested tables and all.
pub const MAX_DEPTH: usize = 128;

/// Whether `text` may be given to a parser that recurses: no element in it lies
/// more than `max_depth` deep, and it declares nothing of its own.
///
/// A document type declaration that only names its type, as an NCX or an old
/// list of feeds carries, is let through. One with a subset of its own
/// (`[ ... ]`) is not: the entities it declares can put elements in the
/// document that are nowhere in the text to be counted.
///
/// Comments, CDATA and processing instructions are stepped over and quoted
/// values are honoured, so the count is the parser's own for any text
/// well-formed up to that depth.
pub fn fit_to_parse(text: &str, max_depth: usize) -> bool {
    let b = text.as_bytes();
    let after = |from: usize, end: &[u8]| -> usize {
        b[from..]
            .windows(end.len())
            .position(|w| w == end)
            .map_or(b.len(), |p| from + p + end.len())
    };
    let mut depth = 0usize;
    let mut i = 0usize;
    while let Some(at) = b[i..].iter().position(|&c| c == b'<') {
        i += at;
        let rest = &b[i..];
        if rest.starts_with(b"<!--") {
            i = after(i + 4, b"-->");
        } else if rest.starts_with(b"<![CDATA[") {
            i = after(i + 9, b"]]>");
        } else if rest.starts_with(b"<?") {
            i = after(i + 2, b"?>");
        } else if rest.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            i = after(i + 2, b">");
        } else {
            // A start tag, or a declaration.
            let declaration = rest.starts_with(b"<!");
            let mut j = i + 1;
            let mut quote = None;
            while j < b.len() {
                let c = b[j];
                match quote {
                    Some(q) if c == q => quote = None,
                    Some(_) => {}
                    None if c == b'"' || c == b'\'' => quote = Some(c),
                    None if c == b'[' && declaration => return false,
                    None if c == b'>' => break,
                    None => {}
                }
                j += 1;
            }
            if j >= b.len() {
                // Never closed, which the parser refuses by itself.
                break;
            }
            if !declaration && b[j - 1] != b'/' {
                depth += 1;
                if depth > max_depth {
                    return false;
                }
            }
            i = j + 1;
        }
        if i >= b.len() {
            break;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(levels: usize) -> String {
        format!("{}{}", "<a>".repeat(levels), "</a>".repeat(levels))
    }

    #[test]
    fn elements_are_counted_to_the_limit_and_no_further() {
        assert!(fit_to_parse(&nested(MAX_DEPTH), MAX_DEPTH));
        assert!(!fit_to_parse(&nested(MAX_DEPTH + 1), MAX_DEPTH));
        assert!(!fit_to_parse(&nested(100_000), MAX_DEPTH));
        assert!(fit_to_parse("<a><b/><c/></a>", 1));
    }

    #[test]
    fn what_only_looks_like_a_tag_does_not_count_and_hides_none() {
        let hidden = "<r><!-- <a><a> --><![CDATA[<a>]]><?pi <a>?><b x=\"/>\" y='>'></b></r>";
        assert!(fit_to_parse(hidden, 2));
        assert!(!fit_to_parse("<r><b x=\"/>\"><c></c></b></r>", 2));
    }

    #[test]
    fn a_document_type_may_name_itself_and_declare_nothing() {
        let named = "<!DOCTYPE ncx PUBLIC \"-//NISO//DTD ncx 2005-1//EN\" \
                     \"http://www.daisy.org/z3986/2005/ncx-2005-1.dtd\"><ncx><a/></ncx>";
        assert!(fit_to_parse(named, 2));
        // A quoted `>` does not end it early.
        let quoted = format!("<!DOCTYPE r SYSTEM \"a><!--\">{}<!-- -->", nested(3));
        assert!(!fit_to_parse(&quoted, 2));
        for declares in [
            "<!DOCTYPE r [<!ENTITY e \"<a><a></a></a>\">]><r>&e;</r>",
            "<!DOCTYPE r [<!ENTITY x \"><!--\">]><r/>",
            "<!DOCTYPE r SYSTEM \"r.dtd\" [ ]><r/>",
        ] {
            assert!(!fit_to_parse(declares, MAX_DEPTH), "{declares}");
        }
    }
}
