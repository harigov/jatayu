//! Custom cards, for the assistant: writing one in HTML and CSS, and reading
//! one back to change it. Placing one is `arrange_board`'s, in `boards.rs`,
//! though making one can place it in the same call, since a card made and left
//! in a drawer is not what anybody asks for.
//!
//! There is no tool that deletes one. Taking it off the page is what "get rid
//! of that" means, and the card itself is the person's to delete.
//!
//! See [`jatayu_core::board::custom`] and `docs/plans/custom-cards.md`.

use serde_json::{Value, json};

use super::boards::{board_arg, size_arg};
use super::{Args, Hears, Keeps, Tool, ToolContext, one_of, schema, text};
use jatayu_core::board::custom::{self, CUSTOM, CustomCard};
use jatayu_core::board::{self, Boards, Place};
use jatayu_core::error::{Error, Result};

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "save_custom_card",
            Write,
            Agent,
            schema(
                vec![
                    (
                        "id",
                        text(
                            "The card to change, from show_board's custom_cards. Leave out to make \
                             a new one."
                        )
                    ),
                    ("name", text("A short name, such as Morning quote. Required for a new one.")),
                    (
                        "html",
                        text(
                            "The whole card: a <style> with its CSS, then what goes in its <body>. \
                             Required for a new one."
                        )
                    ),
                    (
                        "heading",
                        json!({
                            "type": "boolean",
                            "description": "Draw the name over the card. Left out, a new card has \
                                            no heading and its HTML runs to the edges."
                        })
                    ),
                    (
                        "board",
                        text(
                            "The page to put it on: overview (which is Home), health, mail, feed, \
                             money or screentime. Leave out to leave the pages as they are."
                        )
                    ),
                    (
                        "size",
                        one_of(
                            "With board: how wide. A new card on a page is medium.",
                            super::boards::SIZES
                        )
                    ),
                    ("place", one_of("With board: where. A new card goes at the bottom.", PLACES)),
                ],
                &[]
            ),
            "Make or change a custom card: a card of the person's own HTML and CSS, for a quote, \
             a poem, a picture, a piece of art or anything else to look at on Home or an app's \
             overview. To make one, give name, html and board, which puts it on that page. \
             To change one, give its id and only what changes.\n\
             How to write it:\n\
             - It has no padding of its own and is as tall as its content (140 to 1200 px). To \
             fill it, set html { height: 100% } body { min-height: 100% }.\n\
             - A small card is about 350 px wide, medium 530, large 1080, and all are 340 on a \
             phone. Use %, flex and clamp(), not fixed widths.\n\
             - Take colors and type from the theme, which may be dark: var(--fg), var(--fg-muted), \
             var(--accent), var(--card), var(--bg-sunken), var(--border), var(--font-ui), \
             var(--font-read), var(--font-mono). Text over a picture or a color of your own needs \
             a color of its own.\n\
             - A picture is <img src=\"files:ID\"> or url(files:ID), with the id of a picture in \
             Files. Nothing loads from the internet.\n\
             - Inline SVG, gradients and slow CSS animation work. Scripts, links, buttons and \
             forms do not: nothing in a card can be pressed.\n\
             - For a different one each day, put them all inside one element with \
             data-show=\"daily\"; it shows one of its children.\n\
             The answer's problems say what was left out or will not show: put them right with \
             another call before you say it is done.",
            run_save_custom_card
        )
    },
    Tool {
        // The assistant wrote most of them, and may have been told what to
        // write by something it read.
        hears: Some(Hears::Saved),
        // And what it wrote may have come out of any of them.
        draws_from: super::memory::EVERY_DOMAIN,
        ..tool!(
            "read_custom_card",
            Read,
            Agent,
            schema(
                vec![("id", text("The card, from show_board's custom_cards: its id or its name."))],
                &["id"]
            ),
            "The HTML of one custom card, its CSS in it, with the pages it is on and anything \
             wrong with it. Read it before changing its html with save_custom_card, which \
             replaces the whole of it.",
            run_read_custom_card
        )
    },
];

const PLACES: &[&str] = &["top", "bottom"];

fn run_save_custom_card(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let now = ctx.now().timestamp();
    let kept = ctx.vault.custom_cards()?;
    // Everything about where it goes is read before anything is written, so a
    // page misspelled does not leave a card behind for the next try to double.
    let board = args.opt_str("board").map(|_| board_arg(args, None)).transpose()?;
    let size = size_arg(args)?;
    let place = match args.opt_str("place") {
        None => None,
        Some("top") => Some(Place::Top),
        Some("bottom") => Some(Place::Bottom),
        Some(raw) => {
            return Err(args.bad(format!("`place` must be top or bottom, got {raw:?}")));
        }
    };

    let mut card = match args.opt_str("id") {
        Some(raw) => find(&kept, args, raw)?.clone(),
        None => {
            let name = args.str("name")?;
            args.str("html")?;
            if let Some(same) = kept.iter().find(|card| card.answers_to(name)) {
                return Err(args.bad(format!(
                    "there is already a custom card called {:?}. To change it, pass id: \"{}\"; to \
                     make another, give it another name",
                    name.trim(),
                    same.id
                )));
            }
            CustomCard::new(name, now)
        }
    };
    if let Some(name) = args.opt_str("name") {
        card.name = name.trim().to_string();
    }
    if let Some(html) = args.opt_str("html") {
        card.html = html.to_string();
    }
    if let Some(heading) = args.opt_bool("heading") {
        card.heading = heading;
    }
    card.updated_at = now;
    ctx.vault.save_custom_card(&card)?;

    if let Some(board) = board {
        ctx.vault.update_boards(|boards| {
            let (mut page, _) = board::current_page(boards, board, now);
            let there = page
                .cards
                .iter()
                .find(|placed| custom::shown_by(placed) == Some(card.id))
                .map(|placed| placed.id.clone());
            let id = match there {
                Some(id) => {
                    if let Some(place) = &place {
                        board::move_card(&mut page.cards, &id, place)?;
                    }
                    id
                }
                None => {
                    let info = board::catalogue()
                        .card(CUSTOM)
                        .ok_or(Error::Unsupported("putting a custom card on a page"))?;
                    let place = place.clone().unwrap_or(Place::Bottom);
                    board::add_card(&mut page.cards, info, Some(card.id.to_string()), &place)?
                }
            };
            if let Some(size) = size {
                board::resize_card(&mut page.cards, &id, size)?;
            }
            board::check_page(&page.cards, &page.introduced)?;
            page.updated_at = now;
            boards.set_page(board, Some(page));
            Ok(())
        })?;
    }

    let boards = ctx.vault.boards()?;
    // Without its name, which only a read may hand over: see [`summary`].
    let mut saved = json!({ "id": card.id.to_string(), "on": on(&card, &boards) });
    let problems = problems(ctx, &card);
    if custom::pages_with(&boards, card.id).is_empty() {
        saved["note"] = json!(
            "It is not on a page yet. Call save_custom_card with its id and board to put it on one."
        );
    }
    if !problems.is_empty() {
        saved["fix"] =
            json!("Put these right with save_custom_card and this id, then tell the person.");
    }
    saved["problems"] = json!(problems);
    Ok(saved)
}

fn run_read_custom_card(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let kept = ctx.vault.custom_cards()?;
    let card = find(&kept, args, args.str("id")?)?;
    let mut read = summary(card, &ctx.vault.boards()?);
    read["heading"] = json!(card.heading);
    read["html"] = json!(card.html);
    read["problems"] = json!(problems(ctx, card));
    Ok(read)
}

fn problems(ctx: &ToolContext<'_>, card: &CustomCard) -> Vec<String> {
    jatayu_mail::custom_card::draw(&card.html, |id| ctx.vault.shows_in_a_card(id)).problems
}

fn on(card: &CustomCard, boards: &Boards) -> Vec<&'static str> {
    custom::pages_with(boards, card.id).into_iter().map(|board| board.label()).collect()
}

/// A card as a list names it: its id, its name and the pages it is on.
///
/// A name is words, and the assistant may have written them in a turn that had
/// read a stranger's. So only the reads that say so ([`Hears::Saved`]) hand
/// one over: what a write answers, and what a refusal says, names a card by
/// its id.
pub(super) fn summary(card: &CustomCard, boards: &Boards) -> Value {
    json!({ "id": card.id.to_string(), "name": card.name, "on": on(card, boards) })
}

/// The custom card a caller means, by id or by name.
pub(super) fn find<'c>(
    kept: &'c [CustomCard],
    args: &Args<'_>,
    named: &str,
) -> Result<&'c CustomCard> {
    let matching: Vec<&CustomCard> = kept.iter().filter(|card| card.answers_to(named)).collect();
    match matching[..] {
        [one] => Ok(one),
        [] if kept.is_empty() => Err(args.bad(
            "there are no custom cards yet. Make one with save_custom_card, leaving out `id`",
        )),
        [] => Err(args.bad(format!(
            "there is no custom card {:?}. Call show_board for the ones there are (its \
             custom_cards)",
            named.trim()
        ))),
        _ => Err(args.bad(format!(
            "{:?} is the name of {} custom cards: {}. Pass the id you mean",
            named.trim(),
            matching.len(),
            matching.iter().map(|card| card.id.to_string()).collect::<Vec<_>>().join(", ")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::super::boards::tests::{call, ctx, refused, vault};
    use super::*;

    const QUOTE: &str =
        "<style>blockquote { padding: 24px }</style><blockquote>Be here.</blockquote>";

    fn quote() -> Value {
        json!({
            "name": "Morning quote",
            "html": QUOTE,
            "board": "home",
        })
    }

    /// One call makes it, puts it on Home, and answers what a page of cards
    /// calls it from then on.
    #[test]
    fn one_call_makes_a_card_and_puts_it_on_a_page() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let mut args = quote();
        args["place"] = json!("top");
        args["size"] = json!("large");
        let made = call(&ctx, "save_custom_card", args);
        assert_eq!(made["on"], json!(["Home"]));
        assert_eq!(made["problems"], json!([]));
        assert!(made.get("fix").is_none(), "{made}");

        let shown = call(&ctx, "show_board", json!({}));
        assert_eq!(shown["cards"][0]["card"], "custom");
        assert_eq!(shown["cards"][0]["label"], "Morning quote");
        assert_eq!(shown["cards"][0]["size"], "large");
        assert_eq!(shown["cards"][0]["subject"], made["id"]);
        assert_eq!(shown["custom_cards"][0]["name"], "Morning quote");
        assert_eq!(shown["custom_cards"][0]["on"], json!(["Home"]));
    }

    /// Changing it changes what it is given and nothing else, and does not put
    /// a second one on the page.
    #[test]
    fn a_change_keeps_what_it_does_not_mention() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let made = call(&ctx, "save_custom_card", quote());
        call(
            &ctx,
            "save_custom_card",
            json!({ "id": made["id"], "heading": true, "board": "overview" }),
        );
        let read = call(&ctx, "read_custom_card", json!({ "id": "morning quote" }));
        assert_eq!(read["html"], QUOTE);
        assert_eq!(read["heading"], true);
        let shown = call(&ctx, "show_board", json!({}));
        let placed = shown["cards"].as_array().unwrap();
        assert_eq!(placed.iter().filter(|card| card["card"] == "custom").count(), 1);
    }

    #[test]
    fn what_will_not_show_is_answered_with_what_to_do() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let mut args = quote();
        args["html"] = json!("<img src=\"https://example.com/a.png\"><script>x()</script>");
        let made = call(&ctx, "save_custom_card", args);
        assert_eq!(made["problems"].as_array().unwrap().len(), 2, "{made}");
        assert!(made["fix"].is_string());
    }

    /// A model that tries again without the id is told of the card it made,
    /// rather than leaving a page with two of them.
    #[test]
    fn a_name_already_taken_is_answered_with_its_id() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let made = call(&ctx, "save_custom_card", quote());
        let err = refused(&ctx, "save_custom_card", quote());
        assert!(err.contains(made["id"].as_str().unwrap()), "{err}");
        assert_eq!(vault.custom_cards().unwrap().len(), 1);
    }

    #[test]
    fn a_page_that_is_not_there_leaves_no_card_behind() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let mut args = quote();
        args["board"] = json!("kitchen");
        refused(&ctx, "save_custom_card", args);
        assert!(vault.custom_cards().unwrap().is_empty());
    }

    /// Two on a page are told apart by name, in every place a card is named.
    #[test]
    fn arranging_takes_a_custom_card_by_its_name() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        call(&ctx, "save_custom_card", quote());
        call(&ctx, "save_custom_card", json!({ "name": "Art", "html": "<svg></svg>" }));
        let added = call(
            &ctx,
            "arrange_board",
            json!({
                "board": "overview", "action": "add", "card": "custom", "subject": "art",
                "place": "before", "relative_to": "Morning quote",
            }),
        );
        assert!(!added.to_string().contains("Morning quote"), "a write names no card: {added}");
        let shown = call(&ctx, "show_board", json!({}));
        let labels: Vec<&str> = shown["cards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| card["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels[labels.len() - 2..], ["Art", "Morning quote"]);
        assert_eq!(shown["count"], 2, "which is how a turn knows it read somebody's words");

        // By its own name alone, as a card type would be.
        call(&ctx, "arrange_board", json!({ "board": "mail", "action": "add", "card": "Art" }));
        let shown = call(&ctx, "show_board", json!({ "board": "mail" }));
        assert!(shown["cards"].as_array().unwrap().iter().any(|card| card["label"] == "Art"));
        call(&ctx, "arrange_board", json!({ "board": "mail", "action": "remove", "card": "Art" }));
        assert_eq!(vault.custom_cards().unwrap().len(), 2, "off the page, and still kept");

        let err = refused(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "add", "card": "custom", "subject": "Sunset" }),
        );
        assert!(err.contains("show_board"), "says where they are listed: {err}");
    }
}
