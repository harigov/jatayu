//! The assistant's tools for making and changing documents, presentations
//! and spreadsheets in the person's Files -- see [`crate::authoring`].
//!
//! CONTRACT STUB: the tools are registered with their names, effects and
//! gates fixed; their schemas, descriptions and bodies are filled in per
//! `docs/plans/making-documents.md` (agent "core").

use serde_json::Value;

use super::{Args, Hears, Keeps, Recoverable, Tool, ToolContext, schema};
use crate::error::{Error, Result};

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::Strangers),
        ..tool!(
            "read_for_editing",
            Read,
            Files,
            schema(vec![], &[]),
            "Contract stub.",
            run_read_for_editing
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        destructive_when: Some(replaces_what_it_cannot_keep),
        recoverable: Recoverable::Yes,
        ..tool!(
            "make_document",
            Write,
            Files,
            schema(vec![], &[]),
            "Contract stub.",
            run_make_document,
            Some(describe_change)
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        destructive_when: Some(replaces_what_it_cannot_keep),
        recoverable: Recoverable::Yes,
        ..tool!(
            "make_presentation",
            Write,
            Files,
            schema(vec![], &[]),
            "Contract stub.",
            run_make_presentation,
            Some(describe_change)
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        destructive_when: Some(replaces_what_it_cannot_keep),
        recoverable: Recoverable::Yes,
        ..tool!(
            "make_spreadsheet",
            Write,
            Files,
            schema(vec![], &[]),
            "Contract stub.",
            run_make_spreadsheet,
            Some(describe_change)
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        destructive_when: Some(replaces_what_it_cannot_keep),
        recoverable: Recoverable::Yes,
        ..tool!(
            "edit_document",
            Write,
            Files,
            schema(vec![], &[]),
            "Contract stub.",
            run_edit_document,
            Some(describe_change)
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        destructive_when: Some(replaces_what_it_cannot_keep),
        recoverable: Recoverable::Yes,
        ..tool!(
            "edit_spreadsheet",
            Write,
            Files,
            schema(vec![], &[]),
            "Contract stub.",
            run_edit_spreadsheet,
            Some(describe_change)
        )
    },
];

fn stub(tool: &str) -> Error {
    Error::Invalid(format!("{tool} is not built yet"))
}

/// Whether this call writes over a file this app did not make, losing what
/// the file held that its family's source cannot.
fn replaces_what_it_cannot_keep(ctx: &ToolContext<'_>, args: &Args<'_>) -> bool {
    let _ = (ctx, args);
    false
}

/// The confirmation card's words for a call that changes a file.
fn describe_change(ctx: &ToolContext<'_>, args: &Args<'_>) -> Option<String> {
    let _ = (ctx, args);
    None
}

fn run_read_for_editing(_ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    Err(stub("read_for_editing"))
}

fn run_make_document(_ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    Err(stub("make_document"))
}

fn run_make_presentation(_ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    Err(stub("make_presentation"))
}

fn run_make_spreadsheet(_ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    Err(stub("make_spreadsheet"))
}

fn run_edit_document(_ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    Err(stub("edit_document"))
}

fn run_edit_spreadsheet(_ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    Err(stub("edit_spreadsheet"))
}
