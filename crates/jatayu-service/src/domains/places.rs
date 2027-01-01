//! The names of places' commands: reading what somebody calls the places they
//! go to, and forgetting one (`jatayu_core::going::named`). A name is given by
//! voice, while its place is open, so no command here gives one.

use std::sync::Arc;

use jatayu_core::going::named::PlaceNames;
use serde::Deserialize;

use super::Nothing;
use super::writing::said_as_it_is;
use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgetPlaceNameArgs {
    pub says: String,
    /// The application the name is for. Omitted is a page's name.
    #[serde(default)]
    pub app: Option<String>,
}

async fn place_names(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<PlaceNames> {
    let vault = svc.require()?;
    blocking(move || Ok(vault.place_names()?)).await
}

async fn forget_place_name(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ForgetPlaceNameArgs,
) -> CommandResult<PlaceNames> {
    let vault = svc.require()?;
    blocking(move || {
        let (left, ()) = vault
            .update_place_names(|names| {
                if names.forget(&args.says, args.app.as_deref()) {
                    Ok(())
                } else {
                    Err(jatayu_core::Error::Invalid(format!(
                        "There\u{2019}s no name \u{201c}{}\u{201d} to forget.",
                        args.says
                    )))
                }
            })
            .map_err(said_as_it_is)?;
        Ok(left)
    })
    .await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "place_names", scope: All, effect: Read,
        args: Nothing, returns: "PlaceNames",
        signature: &[],
        run: place_names,
    },
    command! {
        name: "forget_place_name", scope: All, effect: Write,
        change: Settings / Updated,
        records: Says("Forgot a name for a place"),
        args: ForgetPlaceNameArgs, returns: "PlaceNames",
        signature: &[("says", "string", true), ("app", "string | null", false)],
        run: forget_place_name,
    },
];
