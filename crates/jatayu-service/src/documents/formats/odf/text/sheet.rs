//! The styles of an OpenDocument text, read: what a name in `text:style-name`
//! comes to once its parents are followed.
//!
//! The named styles are in `styles.xml` and the automatic ones, which are
//! what a program writes for one paragraph or one span, in `content.xml`;
//! an automatic style is mostly a few changes to a named parent, so the
//! chain is followed (as far as is sane: a file can make a loop of it).
//! Only what the source of a document can hold is looked at: bold, italic,
//! strike, a fixed-width font, a paragraph's alignment, and whether a style
//! makes a paragraph a quotation, a block of code or a rule.

use std::collections::HashMap;

use roxmltree::Document;

use crate::documents::formats::markdown::Align;
use crate::documents::formats::zipped::{attr, is_named};

/// A chain of parents is short; a loop in a hostile file is cut off.
const MAX_CHAIN: usize = 16;

#[derive(Default)]
struct Def {
    parent: Option<String>,
    /// The name the person sees, which is what LibreOffice and Word key on.
    display: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    strike: Option<bool>,
    mono: Option<bool>,
    align: Option<Align>,
    /// What the style itself (not a parent) does at the top of a page.
    page_break: bool,
}

struct Level {
    level: usize,
    numbered: bool,
    start: u64,
}

/// What a paragraph's style makes of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Class {
    Normal,
    Quote,
    Code,
    Rule,
}

#[derive(Default)]
pub(super) struct Sheet {
    defs: HashMap<String, Def>,
    lists: HashMap<String, Vec<Level>>,
}

fn key(family: &str, name: &str) -> String {
    format!("{family}:{name}")
}

impl Sheet {
    /// The styles of `content` and of `named` (`styles.xml`), the first
    /// winning where both name one.
    pub fn read(content: &Document<'_>, named: Option<&Document<'_>>) -> Self {
        let mut sheet = Sheet::default();
        for doc in named.into_iter().chain(std::iter::once(content)) {
            for node in doc.descendants().filter(|n| n.is_element()) {
                if is_named(&node, "style") {
                    sheet.style(&node);
                } else if is_named(&node, "list-style") {
                    sheet.list(&node);
                }
            }
        }
        sheet
    }

    fn style(&mut self, node: &roxmltree::Node<'_, '_>) {
        let (Some(name), Some(family)) = (attr(node, "name"), attr(node, "family")) else { return };
        let mut def = Def {
            parent: attr(node, "parent-style-name").map(str::to_string),
            display: attr(node, "display-name").map(str::to_string),
            page_break: attr(node, "master-page-name").is_some_and(|m| !m.is_empty()),
            ..Def::default()
        };
        if name.contains("Source_20_Text") || name.contains("Source_Text") {
            def.mono = Some(true);
        }
        for props in node.children().filter(|n| n.is_element()) {
            match props.tag_name().name() {
                "text-properties" => {
                    def.bold = attr(&props, "font-weight")
                        .map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
                    def.italic =
                        attr(&props, "font-style").map(|s| matches!(s, "italic" | "oblique"));
                    def.strike = attr(&props, "text-line-through-style").map(|s| s != "none");
                    let font = ["font-name", "font-family"]
                        .iter()
                        .filter_map(|a| attr(&props, a))
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_lowercase();
                    if !font.is_empty() {
                        def.mono = Some(
                            ["mono", "courier", "consolas", "menlo", "monaco"]
                                .iter()
                                .any(|m| font.contains(m)),
                        );
                    }
                }
                "paragraph-properties" => {
                    def.align = attr(&props, "text-align").map(|a| match a {
                        "start" | "left" => Align::Left,
                        "end" | "right" => Align::Right,
                        "center" => Align::Center,
                        _ => Align::None,
                    });
                    def.page_break |= attr(&props, "break-before") == Some("page");
                }
                "table-properties" => {
                    def.page_break |= attr(&props, "break-before") == Some("page");
                }
                _ => {}
            }
        }
        self.defs.insert(key(family, name), def);
    }

    fn list(&mut self, node: &roxmltree::Node<'_, '_>) {
        let Some(name) = attr(node, "name") else { return };
        let levels = node
            .children()
            .filter(|n| n.is_element())
            .filter_map(|n| {
                let numbered = match n.tag_name().name() {
                    "list-level-style-number" => true,
                    "list-level-style-bullet" | "list-level-style-image" => false,
                    _ => return None,
                };
                Some(Level {
                    level: attr(&n, "level").and_then(|v| v.parse().ok())?,
                    numbered,
                    start: attr(&n, "start-value").and_then(|v| v.parse().ok()).unwrap_or(1),
                })
            })
            .collect();
        self.lists.insert(name.to_string(), levels);
    }

    /// The first value `get` finds along the chain of `name`'s parents.
    fn find<T>(&self, family: &str, name: &str, get: impl Fn(&Def) -> Option<T>) -> Option<T> {
        let mut at = name;
        for _ in 0..MAX_CHAIN {
            let def = self.defs.get(&key(family, at))?;
            if let Some(found) = get(def) {
                return Some(found);
            }
            at = def.parent.as_deref()?;
        }
        None
    }

    /// `base` with what the character style `name` changes.
    pub fn text(
        &self,
        name: Option<&str>,
        base: crate::documents::formats::markdown::Style,
    ) -> crate::documents::formats::markdown::Style {
        let Some(name) = name else { return base };
        crate::documents::formats::markdown::Style {
            bold: self.find("text", name, |d| d.bold).unwrap_or(base.bold),
            italic: self.find("text", name, |d| d.italic).unwrap_or(base.italic),
            strike: self.find("text", name, |d| d.strike).unwrap_or(base.strike),
            code: self.find("text", name, |d| d.mono).unwrap_or(base.code),
        }
    }

    /// What the paragraph style `name` makes of its paragraphs.
    pub fn class(&self, name: &str) -> Class {
        let mut at = name;
        for _ in 0..MAX_CHAIN {
            let def = self.defs.get(&key("paragraph", at));
            let label = def
                .and_then(|d| d.display.as_deref())
                .unwrap_or(at)
                .replace("_20_", " ")
                .to_lowercase();
            match label.as_str() {
                "quotations" | "quotation" | "block quotation" | "quote" | "intense quote" => {
                    return Class::Quote;
                }
                "preformatted text" | "source code" | "code" | "html preformatted" => {
                    return Class::Code;
                }
                "horizontal line" => return Class::Rule,
                _ => {}
            }
            let Some(def) = def else { break };
            if def.mono == Some(true) {
                return Class::Code;
            }
            match def.parent.as_deref() {
                Some(up) => at = up,
                None => break,
            }
        }
        Class::Normal
    }

    /// Whether the style `name` of `family` itself starts a page: a manual
    /// break, which is what a program writes as an automatic style of its
    /// own for the one paragraph. A named style that always starts a page is
    /// a layout, not a break.
    pub fn breaks(&self, family: &str, name: &str) -> bool {
        self.defs.get(&key(family, name)).is_some_and(|d| d.page_break)
    }

    /// The alignment a paragraph style gives.
    pub fn align(&self, name: &str) -> Align {
        self.find("paragraph", name, |d| d.align).unwrap_or_default()
    }

    /// Whether the list style `name` numbers its level `level` (from one),
    /// and the number it starts at.
    pub fn list_level(&self, name: &str, level: usize) -> (bool, u64) {
        let Some(levels) = self.lists.get(name) else { return (false, 1) };
        levels
            .iter()
            .find(|l| l.level == level)
            .or_else(|| levels.iter().filter(|l| l.level < level).max_by_key(|l| l.level))
            .or_else(|| levels.first())
            .map_or((false, 1), |l| (l.numbered, l.start))
    }
}
