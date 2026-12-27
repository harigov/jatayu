//! The names of the editor's nodes and marks.
//!
//! A stored note or entry is made of them, so a new one is a change to what is
//! sealed: like a new field, it raises the store's `SCHEMA_VERSION`, so that
//! an older build refuses the vault. `ui/scripts/editor-names.test.mjs` holds
//! `schema/shapes.json` to what the editor registers, and
//! `crates/jatayu-store-sql/tests/shapes.rs` holds that file to these lists
//! and to the version.

/// Every kind of block and inline node, by name, in order.
pub const NODES: &[&str] = &[
    "blockquote",
    "bulletList",
    "codeBlock",
    "doc",
    "hardBreak",
    "heading",
    "horizontalRule",
    "listItem",
    "media",
    "orderedList",
    "paragraph",
    "table",
    "tableCell",
    "tableHeader",
    "tableRow",
    "taskItem",
    "taskList",
    "text",
];

/// Every mark a run of text can carry, by name, in order.
pub const MARKS: &[&str] = &["bold", "code", "highlight", "italic", "link", "strike", "underline"];
