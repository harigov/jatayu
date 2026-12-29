//! The pages of cards' commands: reading every arranged page, saving one,
//! and letting one follow its catalogue default again. And the custom cards'
//! (`jatayu_core::board::custom`): reading them all, saving one, deleting one,
//! and trying one that is being written.
//!
//! A custom card is cleaned here, each time it is read, by the one set of rules
//! there is (`jatayu_mail::custom_card`). The interface gets what was written,
//! to edit, and what may be drawn, and never cleans anything itself.

use std::sync::Arc;

use jatayu_core::CustomCardId;
use jatayu_core::board::custom::CustomCard;
use jatayu_core::board::{BoardCard, BoardId, BoardPage, Boards};
use jatayu_mail::custom_card::draw;
use serde::{Deserialize, Serialize};

use super::Nothing;
use super::writing::said_as_it_is;
use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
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
            .map_err(said_as_it_is)?;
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

/// A custom card, and what of it may be put in its frame.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomCardDrawn {
    /// As it was written.
    pub card: CustomCard,
    /// Its HTML, cleaned. A picture is still `files:` and its id.
    pub body: String,
    /// Its CSS: what was in each `<style>`.
    pub style: String,
}

impl CustomCardDrawn {
    fn of(card: CustomCard) -> Self {
        // What is wrong with it is for whoever is writing it.
        let drawn = draw(&card.html, |_| true);
        Self { card, body: drawn.body, style: drawn.style }
    }
}

/// A custom card being written, and what is wrong with it so far.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomCardTry {
    pub body: String,
    pub style: String,
    /// What was left out or will not show, a sentence each.
    pub problems: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCustomCardArgs {
    /// The card to change. Omitted makes one.
    #[serde(default)]
    pub id: Option<CustomCardId>,
    pub name: String,
    pub html: String,
    pub heading: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomCardRef {
    pub id: CustomCardId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawCustomCardArgs {
    pub html: String,
}

async fn custom_cards(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<CustomCardDrawn>> {
    svc.on_vault_listing(move |vault| {
        Ok(vault.custom_cards()?.into_iter().map(CustomCardDrawn::of).collect())
    })
    .await
}

async fn save_custom_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveCustomCardArgs,
) -> CommandResult<CustomCardDrawn> {
    let vault = svc.require()?;
    let now = svc.now();
    blocking(move || {
        let mut card = match args.id {
            Some(id) => vault.custom_card(id)?,
            None => CustomCard::new(String::new(), now),
        };
        card.name = args.name.trim().to_string();
        card.html = args.html;
        card.heading = args.heading;
        card.updated_at = now;
        vault.save_custom_card(&card).map_err(said_as_it_is)?;
        Ok(CustomCardDrawn::of(card))
    })
    .await
}

async fn delete_custom_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: CustomCardRef,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_custom_card(args.id)).await
}

async fn draw_custom_card(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DrawCustomCardArgs,
) -> CommandResult<CustomCardTry> {
    svc.on_vault(move |vault| {
        let drawn = draw(&args.html, |id| vault.shows_in_a_card(id));
        Ok(CustomCardTry { body: drawn.body, style: drawn.style, problems: drawn.problems })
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
    command! {
        name: "custom_cards", scope: All, effect: Read,
        args: Nothing, returns: "CustomCardDrawn[]",
        signature: &[],
        run: custom_cards,
    },
    command! {
        name: "save_custom_card", scope: All, effect: Write,
        change: CustomCard / Updated,
        id: |a: &SaveCustomCardArgs| a.id.map(|id| id.to_string()),
        records: Says("Saved a custom card"),
        args: SaveCustomCardArgs, returns: "CustomCardDrawn",
        signature: &[
            ("id", "CustomCardId | null", false),
            ("name", "string", true),
            ("html", "string", true),
            ("heading", "boolean", true),
        ],
        run: save_custom_card,
    },
    command! {
        name: "delete_custom_card", scope: All, effect: Destructive,
        change: CustomCard / Deleted,
        id: |a: &CustomCardRef| Some(a.id.to_string()),
        records: Deletes("a custom card", "custom cards", CustomCard),
        args: CustomCardRef, returns: "void",
        signature: &[("id", "CustomCardId", true)],
        run: delete_custom_card,
    },
    command! {
        name: "draw_custom_card", scope: All, effect: Read,
        args: DrawCustomCardArgs, returns: "CustomCardTry",
        signature: &[("html", "string", true)],
        run: draw_custom_card,
    },
];
