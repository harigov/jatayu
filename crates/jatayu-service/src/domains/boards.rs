//! The pages of cards' commands: reading every arranged page, saving one,
//! and letting one follow its catalogue default again.

use std::sync::Arc;

use jatayu_core::board::{BoardCard, BoardId, BoardPage, Boards};
use serde::Deserialize;

use super::Nothing;
use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBoardArgs {
    pub board: BoardId,
    pub cards: Vec<BoardCard>,
    /// Which newcomers the page has already been shown. Omitted keeps the
    /// stored page's own list.
    #[serde(default)]
    pub introduced: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardRef {
    pub board: BoardId,
}

/// A refusal from the arranging rules as the command layer's own, without
/// the core error's "invalid data" prefix.
fn refused(e: jatayu_core::Error) -> CommandError {
    match e {
        jatayu_core::Error::Invalid(why) => CommandError::new(codes::INVALID, why),
        other => other.into(),
    }
}

async fn boards(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<Boards> {
    let vault = svc.require()?;
    blocking(move || Ok(vault.boards()?)).await
}

async fn save_board(svc: Arc<Service>, _ctx: Ctx, args: SaveBoardArgs) -> CommandResult<BoardPage> {
    let vault = svc.require()?;
    let now = svc.now();
    let board = args.board;
    let cards = args.cards;
    let introduced = args.introduced;
    blocking(move || {
        let (_, page) = vault
            .update_boards(move |boards| {
                let introduced = introduced
                    .or_else(|| boards.page(board).map(|page| page.introduced.clone()))
                    .unwrap_or_default();
                jatayu_core::board::check_page(&cards, &introduced)?;
                let page = BoardPage { cards, introduced, updated_at: now };
                boards.set_page(board, Some(page.clone()));
                Ok(page)
            })
            .map_err(refused)?;
        Ok(page)
    })
    .await
}

async fn reset_board(svc: Arc<Service>, _ctx: Ctx, args: BoardRef) -> CommandResult<()> {
    let vault = svc.require()?;
    let board = args.board;
    blocking(move || {
        vault.update_boards(|boards| {
            boards.set_page(board, None);
            Ok(())
        })?;
        Ok(())
    })
    .await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "boards", scope: All, effect: Read,
        args: Nothing, returns: "Boards",
        signature: &[],
        run: boards,
    },
    command! {
        name: "save_board", scope: All, effect: Write,
        change: Board / Updated,
        id: |a: &SaveBoardArgs| Some(a.board.as_str().to_string()),
        args: SaveBoardArgs, returns: "BoardPage",
        signature: &[
            ("board", "BoardId", true),
            ("cards", "BoardCard[]", true),
            ("introduced", "string[] | null", false),
        ],
        run: save_board,
    },
    command! {
        name: "reset_board", scope: All, effect: Write,
        change: Board / Updated,
        id: |a: &BoardRef| Some(a.board.as_str().to_string()),
        args: BoardRef, returns: "void",
        signature: &[("board", "BoardId", true)],
        run: reset_board,
    },
];
