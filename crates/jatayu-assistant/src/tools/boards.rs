//! The pages of cards, for the assistant: seeing what is on the Overview,
//! Health's dashboard, the mail home, the Feed's home, Money's overview and
//! Screen time's summary, and arranging them.
//!
//! `arrange_board` changes only the page the person sees, never a record:
//! the cards themselves are the interface's own, and the catalogue decides
//! which card a page offers, its sizes and its day windows. Both tools stay
//! out of MCP: the pages are the person's own screen, and an outside client
//! has no business reading or rearranging them. See
//! [`jatayu_core::board`] and `docs/plans/layouts-in-vault.md`.

use serde_json::{Value, json};

use super::{
    Args, Domain, Hears, Keeps, Tool, ToolContext, custom_cards, number, one_of, schema, text,
};
use jatayu_core::board::custom::{self, CUSTOM, CustomCard};
use jatayu_core::board::{
    self, BoardCard, BoardId, BoardPage, CardInfo, CardSize, Catalogue, Place,
};
use jatayu_core::error::{Error, Result};

const ACTIONS: &[&str] = &["add", "move", "remove", "resize", "set_days", "restore_default"];
const PLACES: &[&str] = &["top", "bottom", "before", "after"];
pub(super) const SIZES: &[&str] = &["small", "medium", "large"];

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        // The names of custom cards, which the assistant may have written after
        // reading somebody else's words. `count` is how many there are, so a
        // page with none of them hears nobody.
        hears: Some(Hears::Saved),
        // A page can hold cards for every app, and each card's id names its
        // type; a caller kept from one of those apps is not offered it.
        draws_from: super::memory::EVERY_DOMAIN,
        ..tool!(
            "show_board",
            Read,
            Agent,
            schema(
                vec![(
                    "board",
                    text(
                        "Which page: overview (the default, which is Home), health, mail, feed, money \
                         or screentime."
                    )
                )],
                &[]
            ),
            "What is on one of the app's pages of cards and what can be added to it: Home \
             (the default), or the overview of Health, Mail, the Feed, Money or Screen time. \
             Answers \
             the page's cards in drawn order, each with the id arrange_board needs, its type, \
             label, size, the sizes and day windows it may take, and any subject it is about; \
             can_add, every card the page offers with its label, note and what it asks for; and \
             custom_cards, the cards of their own HTML and CSS that save_custom_card makes, with \
             the pages each is on, and count, how many of those there are. \
             Call this before arrange_board for card ids, card types and the sizes and windows \
             each card may take.",
            run_show_board
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "arrange_board",
            Write,
            Agent,
            schema(
                vec![
                    (
                        "board",
                        text(
                            "Which page: overview (which is Home), health, mail, feed, money or \
                             screentime."
                        )
                    ),
                    (
                        "action",
                        one_of(
                            "What to do: add a card, move one, remove one, resize one, set its \
                             day window, or put the page back to its default.",
                            ACTIONS
                        )
                    ),
                    (
                        "card",
                        text(
                            "For add: a card type from show_board's can_add. Otherwise: a card id \
                             from show_board, or a card type when exactly one card of that type is \
                             on the page. A custom card may be named by its own name."
                        )
                    ),
                    (
                        "place",
                        one_of(
                            "Where the card goes. top puts it above every other card, bottom \
                             below every other. add defaults to bottom; move requires it; \
                             before and after need relative_to.",
                            PLACES
                        )
                    ),
                    (
                        "relative_to",
                        text(
                            "For before or after: the card to place it next to, as a card id from \
                             show_board or a card type with exactly one card of that type on the page."
                        )
                    ),
                    ("size", one_of("The width on the page's grid. Required for resize.", SIZES)),
                    (
                        "days",
                        number(
                            "The day window, from show_board's windows for the card. Required for set_days."
                        )
                    ),
                    (
                        "subject",
                        text(
                            "For add, when the card asks for one (show_board's asks_for): for \
                             tracker, the tracker's id or name; for stock, a followed stock's id \
                             or symbol; for customCard, the custom card's id or name."
                        )
                    ),
                ],
                &["board", "action"]
            ),
            "Change one of the app's pages of cards: add a card, move one, remove one, resize \
             one, set a card's day window, or put the page back to its default. Call show_board \
             first for the page's card ids, its can_add card types, and the sizes and windows \
             each card may take. In move, place \"top\" puts the card above every other card, \
             \"bottom\" below every other, and \"before\"/\"after\" need relative_to. This \
             rearranges the page the person sees, not their records.",
            run_arrange_board
        )
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Add,
    Move,
    Remove,
    Resize,
    SetDays,
    RestoreDefault,
}

impl Action {
    fn parse(raw: &str) -> Option<Action> {
        match raw.trim().to_lowercase().as_str() {
            "add" => Some(Action::Add),
            "move" => Some(Action::Move),
            "remove" => Some(Action::Remove),
            "resize" => Some(Action::Resize),
            "set_days" => Some(Action::SetDays),
            "restore_default" => Some(Action::RestoreDefault),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Action::Add => "add",
            Action::Move => "move",
            Action::Remove => "remove",
            Action::Resize => "resize",
            Action::SetDays => "set_days",
            Action::RestoreDefault => "restore_default",
        }
    }
}

fn run_show_board(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let board = board_arg(args, Some(BoardId::Overview))?;
    let now = ctx.now().timestamp();
    let boards = ctx.vault.boards()?;
    let kept = ctx.vault.custom_cards()?;
    let (page, arranged) = board::current_page(&boards, board, now);
    let mut shown = show_board_json(board, &page, arranged, &kept);
    shown["custom_cards"] =
        kept.iter().map(|card| custom_cards::summary(card, &boards)).collect::<Vec<_>>().into();
    shown["count"] = kept.len().into();
    Ok(shown)
}

fn run_arrange_board(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let board = board_arg(args, None)?;
    let raw_action = args.str("action")?;
    let action = Action::parse(raw_action).ok_or_else(|| {
        args.bad(format!("`action` must be one of {}, got {raw_action:?}", ACTIONS.join(", ")))
    })?;
    // Looked up before the page is, so the vault is not read for a tracker
    // while the page is held for changing.
    let kept = ctx.vault.custom_cards()?;
    let adding = match action {
        Action::Add => Some(card_to_add(ctx, args, &kept)?),
        _ => None,
    };
    let now = ctx.now().timestamp();
    let (_, (page, _)) = ctx.vault.update_boards(|boards| {
        if action == Action::RestoreDefault {
            boards.set_page(board, None);
            return Ok(board::current_page(boards, board, now));
        }
        let (mut page, _) = board::current_page(boards, board, now);
        apply_card_action(args, board, action, adding, &mut page, &kept)?;
        board::check_page(&page.cards, &page.introduced)?;
        page.updated_at = now;
        boards.set_page(board, Some(page));
        Ok(board::current_page(boards, board, now))
    })?;
    Ok(json!({
        "ok": true,
        "action": action.as_str(),
        "board": board.as_str(),
        "cards": arrange_cards_json(&page.cards),
    }))
}

pub(super) fn board_arg(args: &Args<'_>, default: Option<BoardId>) -> Result<BoardId> {
    let raw = match args.opt_str("board") {
        Some(raw) => raw,
        None => match default {
            Some(board) => return Ok(board),
            None => return Err(args.bad("`board` is required")),
        },
    };
    BoardId::parse(raw).ok_or_else(|| {
        let pages = BoardId::ALL
            .iter()
            .map(|board| format!("{} ({})", board.label(), board.as_str()))
            .collect::<Vec<_>>()
            .join(", ");
        args.bad(format!("there is no page called {raw:?}. The pages are {pages}."))
    })
}

/// `size`, when one was given.
pub(super) fn size_arg(args: &Args<'_>) -> Result<Option<CardSize>> {
    let Some(raw) = args.opt_str("size") else { return Ok(None) };
    CardSize::parse(raw)
        .map(Some)
        .ok_or_else(|| args.bad(format!("`size` must be one of {}, got {raw:?}", SIZES.join(", "))))
}

/// A card about to be added: its catalogue entry, and what it is about.
struct Adding {
    info: &'static CardInfo,
    subject: Option<String>,
}

/// What `card` names for an add: a card type of the catalogue's, or a custom
/// card by its own name.
fn card_to_add(ctx: &ToolContext<'_>, args: &Args<'_>, kept: &[CustomCard]) -> Result<Adding> {
    let raw = args.str("card")?;
    let cat = board::catalogue();
    if let Some(info) = cat.card(raw) {
        return Ok(Adding { info, subject: parse_subject(ctx, args, info, kept)? });
    }
    let own = kept.iter().any(|card| card.answers_to(raw));
    match cat.card(CUSTOM) {
        Some(info) if own => {
            let subject = Some(custom_cards::find(kept, args, raw)?.id.to_string());
            Ok(Adding { info, subject })
        }
        _ => Err(args.bad(format!(
            "there is no card called {raw:?}. Call show_board for the cards this page can add \
             (its can_add)."
        ))),
    }
}

/// `adding` is what [`card_to_add`] found for an add, and `None` otherwise.
fn apply_card_action(
    args: &Args<'_>,
    board: BoardId,
    action: Action,
    adding: Option<Adding>,
    page: &mut BoardPage,
    kept: &[CustomCard],
) -> Result<()> {
    match action {
        // Handled before this by the caller, which clears the page.
        Action::RestoreDefault => Ok(()),
        Action::Add => {
            let Some(Adding { info, subject }) = adding else {
                return Err(args.bad("`card` is required"));
            };
            if !info.boards.contains(&board) {
                return Err(args.bad(format!(
                    "{} does not offer the card {:?} ({}). Call show_board for this page's \
                     can_add.",
                    board.label(),
                    info.key,
                    info.label
                )));
            }
            let place = parse_place(args, &page.cards, Some(Place::Bottom), kept)?;
            board::add_card(&mut page.cards, info, subject, &place)?;
            Ok(())
        }
        Action::Move => {
            let id = resolve_card(&page.cards, args.str("card")?, args, kept)?;
            let place = parse_place(args, &page.cards, None, kept)?;
            board::move_card(&mut page.cards, &id, &place)
        }
        Action::Remove => {
            let id = resolve_card(&page.cards, args.str("card")?, args, kept)?;
            board::remove_card(&mut page.cards, &id)?;
            Ok(())
        }
        Action::Resize => {
            let id = resolve_card(&page.cards, args.str("card")?, args, kept)?;
            args.str("size")?;
            let size = size_arg(args)?.ok_or_else(|| args.bad("`size` is required"))?;
            board::resize_card(&mut page.cards, &id, size)
        }
        Action::SetDays => {
            let id = resolve_card(&page.cards, args.str("card")?, args, kept)?;
            let days = args.opt_u32("days").ok_or_else(|| {
                args.bad("`days` is required for set_days: the day window to set")
            })?;
            board::set_card_days(&mut page.cards, &id, days)
        }
    }
}

/// What a new card is about, for a card that asks for something: a tracker
/// is looked up by id or by name, and a stock by id or symbol, so a card is
/// never put on the page about one that is not there -- or one this caller may
/// not see, which is answered as not there.
fn parse_subject(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    info: &CardInfo,
    kept: &[CustomCard],
) -> Result<Option<String>> {
    match (args.opt_str("subject"), info.subject.as_deref()) {
        (Some(raw), Some("tracker")) => {
            Ok(Some(super::trackers::lookup_tracker(ctx, args, raw)?.id.to_string()))
        }
        (Some(raw), Some("stock")) => {
            // Before the lookup, whose refusal lists what they follow.
            if ctx.withholds(Domain::Money) {
                return Err(Error::NotFound { kind: "stock", id: raw.trim().to_string() });
            }
            Ok(Some(super::stocks::find_stock(ctx, args, raw)?.id.to_string()))
        }
        (Some(raw), Some("customCard")) => {
            Ok(Some(custom_cards::find(kept, args, raw)?.id.to_string()))
        }
        // A kind of subject this build has nothing to look up in.
        (Some(subject), Some(_)) => Ok(Some(subject.trim().to_string())),
        (Some(_), None) => {
            Err(args.bad(format!("the card {:?} does not take a subject", info.key)))
        }
        (None, Some(asks)) => Err(args.bad(format!(
            "the card {:?} asks for a subject ({}): pass `subject` with its id or name",
            info.key, asks
        ))),
        (None, None) => Ok(None),
    }
}

fn parse_place(
    args: &Args<'_>,
    cards: &[BoardCard],
    default: Option<Place>,
    kept: &[CustomCard],
) -> Result<Place> {
    let Some(raw) = args.opt_str("place") else {
        return default
            .ok_or_else(|| args.bad("`place` is required: top, bottom, before or after"));
    };
    let name = raw.trim().to_lowercase();
    match name.as_str() {
        "top" | "bottom" => {
            if args.opt_str("relative_to").is_some() {
                return Err(args.bad("`relative_to` is only for before or after"));
            }
            Ok(if name == "top" { Place::Top } else { Place::Bottom })
        }
        "before" | "after" => {
            let relative = args.opt_str("relative_to").ok_or_else(|| {
                args.bad(
                    "`relative_to` is required for before and after: a card id from show_board \
                     or a card type with one card of that type on the page",
                )
            })?;
            let target = resolve_card(cards, relative, args, kept)?;
            Ok(if name == "before" { Place::Before(target) } else { Place::After(target) })
        }
        _ => Err(args.bad(format!("`place` must be one of {}, got {raw:?}", PLACES.join(", ")))),
    }
}

/// The card on the page a caller means: by its id there, by its type when one
/// card has it, or by the name of the custom card it shows -- two custom cards
/// are one type, and nobody calls either of them "custom".
fn resolve_card(
    cards: &[BoardCard],
    raw: &str,
    args: &Args<'_>,
    kept: &[CustomCard],
) -> Result<String> {
    let raw = raw.trim();
    if cards.iter().any(|card| card.id.as_str() == raw) {
        return Ok(raw.to_string());
    }
    let matching: Vec<&BoardCard> = cards
        .iter()
        .filter(|card| {
            card.kind.as_str() == raw || shown(card, kept).is_some_and(|own| own.answers_to(raw))
        })
        .collect();
    match matching.len() {
        1 => Ok(matching[0].id.clone()),
        0 => Err(args.bad(format!(
            "there is no card {raw:?} on this page. Call show_board to see the page's cards and \
             their ids."
        ))),
        _ => {
            let ids = matching.iter().map(|card| card.id.as_str()).collect::<Vec<_>>().join(", ");
            Err(args.bad(format!(
                "{raw:?} matches {} cards on this page ({ids}); call show_board for their ids \
                 and pass the id you mean.",
                matching.len()
            )))
        }
    }
}

/// The custom card a card on the page shows, if it shows one that is there.
fn shown<'c>(card: &BoardCard, kept: &'c [CustomCard]) -> Option<&'c CustomCard> {
    let id = custom::shown_by(card)?;
    kept.iter().find(|own| own.id == id)
}

fn show_board_json(board: BoardId, page: &BoardPage, arranged: bool, kept: &[CustomCard]) -> Value {
    let cat = board::catalogue();
    let cards: Vec<Value> = page.cards.iter().map(|card| card_json(cat, card, kept)).collect();
    let can_add: Vec<Value> = cat
        .offered_on(board)
        .into_iter()
        .map(|info| {
            json!({
                "card": info.key,
                "label": info.label,
                "note": info.note,
                "asks_for": info.subject,
            })
        })
        .collect();
    json!({
        "board": board.as_str(),
        "name": board.label(),
        "arranged": arranged,
        "cards": cards,
        "can_add": can_add,
    })
}

fn card_json(cat: &Catalogue, card: &BoardCard, kept: &[CustomCard]) -> Value {
    let info = cat.card(&card.kind);
    let sizes: Vec<&str> = match info {
        Some(info) => info.sizes.iter().map(|size| size.as_str()).collect(),
        None => vec![card.size.as_str()],
    };
    let windows: Vec<u32> = info.map(|info| info.windows.clone()).unwrap_or_default();
    json!({
        "id": card.id,
        "card": card.kind,
        "label": label_of(cat, card, kept),
        "size": card.size.as_str(),
        "sizes": sizes,
        "days": card.days,
        "windows": windows,
        "subject": card.subject,
    })
}

/// What an arranged page is answered with. A custom card is only that, by its
/// type and its subject: see [`custom_cards::summary`].
fn arrange_cards_json(cards: &[BoardCard]) -> Vec<Value> {
    let cat = board::catalogue();
    cards
        .iter()
        .map(|card| {
            json!({
                "id": card.id,
                "label": label_of(cat, card, &[]),
                "size": card.size.as_str(),
                "subject": card.subject,
            })
        })
        .collect()
}

/// A card's heading: a custom card's own name, or its type for a card this
/// build's catalogue does not have (a newer interface may have put it there).
fn label_of(cat: &Catalogue, card: &BoardCard, kept: &[CustomCard]) -> String {
    if let Some(own) = shown(card, kept) {
        return own.name.clone();
    }
    cat.card(&card.kind).map_or_else(|| card.kind.clone(), |info| info.label.clone())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use jiff::civil::Date;

    pub(in super::super) fn vault() -> (tempfile::TempDir, jatayu_core::vault::Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = jatayu_core::vault::Vault::create(
            dir.path(),
            jatayu_core::vault::VaultConfig {
                name: "Test".into(),
                backend: "memory".into(),
                password: None,
                ..Default::default()
            },
            jatayu_core::testing::registry(),
        )
        .unwrap();
        (dir, vault)
    }

    pub(in super::super) fn ctx(vault: &jatayu_core::vault::Vault) -> ToolContext<'_> {
        ToolContext::new(vault, Date::constant(2026, 12, 20), "UTC")
    }

    /// Runs the tool itself rather than through `dispatch`, which offers no
    /// `Domain::Agent` tool on the in-memory backend these tests use -- as
    /// `memory.rs`'s tests do.
    fn run(ctx: &ToolContext<'_>, tool: &'static str, args: &Value) -> Result<Value> {
        let found = TOOLS
            .iter()
            .chain(custom_cards::TOOLS)
            .find(|t| t.name == tool)
            .expect("a tool of this module or of the custom cards'");
        (found.run)(ctx, &Args::new(tool, args))
    }

    pub(in super::super) fn call(ctx: &ToolContext<'_>, tool: &'static str, args: Value) -> Value {
        run(ctx, tool, &args).unwrap_or_else(|e| panic!("{tool} failed: {e}"))
    }

    pub(in super::super) fn refused(
        ctx: &ToolContext<'_>,
        tool: &'static str,
        args: Value,
    ) -> String {
        run(ctx, tool, &args)
            .map(|v| panic!("{tool} unexpectedly succeeded: {v}"))
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_new_vault_shows_the_default_overview_unarranged() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let shown = call(&ctx, "show_board", json!({}));
        assert_eq!(shown["board"], "overview");
        assert_eq!(shown["name"], "Home");
        assert_eq!(shown["arranged"], false);
        let cards = shown["cards"].as_array().unwrap();
        assert_eq!(cards[0]["id"], "brief:1");
        assert_eq!(cards[0]["card"], "brief");
        assert_eq!(cards[0]["label"], "Brief");
        assert_eq!(cards[0]["size"], "large");
        assert_eq!(cards[0]["sizes"], json!(["medium", "large"]));
        assert_eq!(cards[0]["windows"], json!([]));
        assert!(cards[0]["days"].is_null());
        assert!(cards[0]["subject"].is_null());
        assert_eq!(cards.len(), board::catalogue().default_page(BoardId::Overview).len());

        let can_add = shown["can_add"].as_array().unwrap();
        // The person's own cards are offered first, on every page.
        assert_eq!(can_add[0]["card"], "custom");
        assert_eq!(can_add[0]["asks_for"], "customCard");
        assert_eq!(can_add[1]["card"], "brief");
        assert_eq!(can_add[1]["label"], "Brief");
        assert!(can_add[1]["note"].is_string());
        assert!(can_add[1]["asks_for"].is_null());
        let chart = can_add
            .iter()
            .find(|card| card["card"] == "trackerChart")
            .expect("the tracker chart can be added to Home");
        assert_eq!(chart["asks_for"], "tracker");

        // An alias for the same page.
        let alias = call(&ctx, "show_board", json!({ "board": "home" }));
        assert_eq!(alias["board"], "overview");
    }

    #[test]
    fn moving_the_brief_to_the_bottom_then_top_arranges_the_page() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);

        let moved = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "move", "card": "brief", "place": "bottom" }),
        );
        assert_eq!(moved["ok"], true);
        assert_eq!(moved["action"], "move");
        assert_eq!(moved["board"], "overview");
        let cards = moved["cards"].as_array().unwrap();
        assert_eq!(cards.last().unwrap()["id"], "brief:1");
        assert_eq!(cards.last().unwrap()["label"], "Brief");
        assert_eq!(cards.last().unwrap()["size"], "large");
        let shown = call(&ctx, "show_board", json!({ "board": "overview" }));
        assert_eq!(shown["arranged"], true);
        assert_eq!(shown["cards"].as_array().unwrap().last().unwrap()["id"], "brief:1");

        let top = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "move", "card": "brief:1", "place": "top" }),
        );
        assert_eq!(top["cards"][0]["id"], "brief:1");
        assert_eq!(top["cards"][0]["label"], "Brief");
    }

    #[test]
    fn an_app_card_can_be_added_to_its_apps_page() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let added = call(
            &ctx,
            "arrange_board",
            json!({ "board": "feed", "action": "add", "card": "reading" }),
        );
        assert_eq!(added["ok"], true);
        assert_eq!(added["action"], "add");
        assert_eq!(added["board"], "feed");
        let cards = added["cards"].as_array().unwrap();
        let new = cards
            .iter()
            .find(|card| card["id"] == "reading:1")
            .expect("reading was added to the Feed's home");
        assert_eq!(new["label"], "Unread in the Feed");
        assert_eq!(new["size"], "medium");

        let shown = call(&ctx, "show_board", json!({ "board": "feed" }));
        assert_eq!(shown["arranged"], true);
        assert!(
            shown["cards"]
                .as_array()
                .unwrap()
                .iter()
                .any(|card| card["id"] == "reading:1" && card["card"] == "reading")
        );
    }

    #[test]
    fn a_card_the_page_does_not_offer_is_refused() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let err = refused(
            &ctx,
            "arrange_board",
            json!({ "board": "mail", "action": "add", "card": "healthSleep" }),
        );
        assert!(err.contains("show_board"), "should point at show_board's can_add: {err}");
        assert!(err.contains("can_add"), "{err}");
        assert!(vault.boards().unwrap().page(BoardId::Mail).is_none());
    }

    #[test]
    fn restoring_the_default_makes_the_page_unarranged_again() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "move", "card": "brief", "place": "bottom" }),
        );
        assert!(vault.boards().unwrap().page(BoardId::Overview).is_some());

        let restored = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "restore_default" }),
        );
        assert_eq!(restored["ok"], true);
        assert_eq!(restored["action"], "restore_default");
        assert_eq!(restored["cards"][0]["id"], "brief:1");
        assert!(vault.boards().unwrap().page(BoardId::Overview).is_none());
        let shown = call(&ctx, "show_board", json!({ "board": "overview" }));
        assert_eq!(shown["arranged"], false);
        assert_eq!(shown["cards"][0]["id"], "brief:1");
    }

    #[test]
    fn a_card_type_with_two_cards_on_the_page_is_ambiguous() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "add", "card": "brief" }),
        );
        let err = refused(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "move", "card": "brief", "place": "top" }),
        );
        assert!(err.contains("show_board"), "{err}");
        assert!(err.contains("brief:1") && err.contains("brief:2"), "{err}");

        // The id resolves the one meant.
        let moved = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "move", "card": "brief:2", "place": "top" }),
        );
        assert_eq!(moved["cards"][0]["id"], "brief:2");
    }

    #[test]
    fn a_card_that_asks_for_a_subject_needs_one_that_is_there() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let err = refused(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "add", "card": "trackerChart" }),
        );
        assert!(err.contains("subject"), "{err}");
        // This backend keeps no trackers, so no subject names one: refused,
        // rather than a chart about nothing. Naming a tracker that is there,
        // by id or by name, is `jatayu-service`'s `tests/boards.rs`.
        refused(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "add", "card": "trackerChart", "subject": "Weight" }),
        );
        let shown = call(&ctx, "show_board", json!({ "board": "overview" }));
        assert!(
            !shown["cards"].as_array().unwrap().iter().any(|card| card["card"] == "trackerChart")
        );
    }

    #[test]
    fn a_chart_on_the_page_keeps_its_window_and_takes_a_resize() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let now = ctx.now().timestamp();
        vault
            .update_boards(|boards| {
                let (mut page, _) = board::current_page(boards, BoardId::Overview, now);
                let info = board::catalogue().card("trackerChart").expect("in the catalogue");
                let chart =
                    board::new_card(info, Some("tracker-1".into()), "trackerChart:1".into());
                page.cards.push(chart);
                boards.set_page(BoardId::Overview, Some(page));
                Ok(())
            })
            .unwrap();

        let shown = call(&ctx, "show_board", json!({ "board": "overview" }));
        let chart = shown["cards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|card| card["id"] == "trackerChart:1")
            .expect("the chart was added");
        assert_eq!(chart["subject"], "tracker-1");
        assert_eq!(chart["days"], 90);
        assert_eq!(chart["windows"], json!([14, 30, 90]));

        let resized = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "resize", "card": "trackerChart", "size": "large" }),
        );
        assert!(
            resized["cards"]
                .as_array()
                .unwrap()
                .iter()
                .any(|card| card["id"] == "trackerChart:1" && card["size"] == "large")
        );
        let days = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "set_days", "card": "trackerChart", "days": 14 }),
        );
        assert!(days["ok"].as_bool().unwrap());

        let removed = call(
            &ctx,
            "arrange_board",
            json!({ "board": "overview", "action": "remove", "card": "trackerChart" }),
        );
        assert!(
            !removed["cards"].as_array().unwrap().iter().any(|card| card["id"] == "trackerChart:1")
        );
    }

    #[test]
    fn an_unknown_board_names_the_pages() {
        let (_dir, vault) = vault();
        let ctx = ctx(&vault);
        let err = refused(&ctx, "show_board", json!({ "board": "kitchen" }));
        for page in ["overview", "health", "mail", "feed", "money", "screentime"] {
            assert!(err.contains(page), "should list {page}: {err}");
        }
    }
}
