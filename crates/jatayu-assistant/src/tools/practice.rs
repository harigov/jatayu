//! Practice through the assistant: what there is to practise, the cards with
//! what is due among them, adding cards and cases, and writing down an answer
//! given in conversation. See [`jatayu_core::practice`] for the records and every
//! rule about them: what is due, how long a session is and when a card comes
//! back are decided there, never here.
//!
//! A tutor uses these at the end of a lesson, a voice session to ask cards
//! away from the screen, and another model over MCP to write them. None of
//! them answers with a case: a case asks its questions of the person, and its
//! guide and hidden facts are nobody's to read back before it is marked.

use serde_json::{Map, Value, json};
use std::collections::HashMap;

use super::files::{kept_back, kept_back_error};
use super::{
    Args, Caller, Hears, Keeps, Tool, ToolContext, flag, limit_arg, list, number, one_of, schema,
    text,
};
use jatayu_core::agent::skill_library::same_name;
use jatayu_core::error::{Error, Result};
use jatayu_core::files::FileStatus;
use jatayu_core::id::{FileId, PracticeItemId, PracticeTopicId};
use jatayu_core::practice::draft::{CardDraft, CaseDraft};
use jatayu_core::practice::set::{MAX_SET_CARDS, MIN_SET_CARDS};
use jatayu_core::practice::view::{self, CardCounts};
use jatayu_core::practice::{
    CardState, PracticeBody, PracticeGrade, PracticeItem, PracticeKind, PracticeOrigin,
    PracticePhase, PracticeSet, PracticeSource, PracticeTopic, Rung, SetFrom, SetStage, session,
};
use jatayu_core::store::practice::PracticeQuery;

/// How many cards one call may add: a lesson ends with a few, and more than
/// that is a set, which is planned and checked before it is added.
const MOST_CARDS: usize = 20;

const SET_FROM: [&str; 3] = ["knowledge", "web", "file"];
const MODES: [&str; 3] = ["decide", "talk", "teach"];
const RUNGS: [&str; 3] = ["recall", "explain", "apply"];
const GRADES: [&str; 3] = ["missed", "partly", "gotIt"];

const TOPIC_ARG: &str = "A topic's id or name, from list_practice_topics.";
const NEW_TOPIC_ARG: &str = "A topic's id or name. A name is found whatever its case, and the \
                             topic is made when there is none. Omit for no topic.";

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::OriginMarked),
        ..tool!(
            "list_practice_topics",
            Read,
            Practice,
            schema(vec![], &[]),
            "What they are practising: each topic's aim, the skills its cases are judged on, \
             the gaps noticed in `notes`, how many cards it has and how many are due, and what \
             the next session holds today.",
            run_topics
        )
    },
    Tool {
        hears: Some(Hears::OriginMarked),
        ..tool!(
            "list_practice_cards",
            Read,
            Practice,
            schema(
                vec![
                    ("topic", text(TOPIC_ARG)),
                    (
                        "due_only",
                        flag(
                            "Only what Practice would ask next, in the order to ask it: a few \
                             at a time. `due` in the answer counts all that is due."
                        )
                    ),
                    ("search", text("Words to find in a card's statement, passage or question.")),
                    limit_arg(),
                ],
                &[]
            ),
            "Their cards: what each one says, where from, its state, when it is due (never \
             asked has no date), and the question to ask now with its answer and common \
             mistakes. To quiz them, ask with `due_only`, one question at a time, keep the \
             answer to yourself until they have replied, then record_practice_answer.",
            run_cards
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "add_practice_cards",
            Write,
            Practice,
            schema(
                vec![
                    ("topic", text(NEW_TOPIC_ARG)),
                    ("cards", cards_schema()),
                    (
                        "waiting",
                        flag(
                            "True for a long list: the cards are kept, and not asked until they \
                             begin them."
                        )
                    ),
                    (
                        "source",
                        text(
                            "The book, page, mail or document the words come from, when they are \
                             somebody else's. Omit for what you wrote yourself."
                        )
                    ),
                ],
                &["cards"]
            ),
            "Add up to 20 cards, one idea each, that Practice asks again as they fade. In a \
             conversation, add the ones they agreed to. Working on your own, only to a topic \
             that is there, and they wait. For more than about ten on one subject, use \
             make_practice_set.",
            run_add_cards
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "make_practice_set",
            Write,
            Practice,
            schema(
                vec![
                    (
                        "about",
                        text(
                            "What they want to learn and what for, in their words: \"Texas \
                             hold'em, to play well in small live cash games\"."
                        )
                    ),
                    ("known", text("What they know of it already, if they said.")),
                    (
                        "how_many",
                        number(
                            "How many cards, from 5 to 300, only when they named a number. \
                             Otherwise the plan decides."
                        )
                    ),
                    (
                        "from",
                        one_of(
                            "What it is written from. knowledge: what the model knows. web: \
                             pages found on the web, for a subject that changes or when they \
                             ask for sources. file: a book or document of theirs.",
                            &SET_FROM
                        )
                    ),
                    ("file_id", text("With from: file, the file's id, from find_files.")),
                    (
                        "straight_on",
                        flag("True only when they said to go ahead without showing them the plan.")
                    ),
                    (
                        "topic",
                        text(
                            "A topic that is there, by id or name, when it belongs to one. Omit \
                             otherwise: it gets a topic of its own."
                        )
                    ),
                ],
                &["about"]
            ),
            "Make a set of cards on a subject, 5 to 300 of them. The strongest model plans it, \
             one line for each card, and shows them the plan; the cards are then written, \
             checked, and wait for them to look at and add. It takes a few minutes and goes on \
             in Practice by itself. Ask what it is for, or what they know already, only when \
             the plan would be wrong without it.",
            run_make_set
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "add_practice_case",
            Write,
            Practice,
            schema(
                vec![
                    (
                        "mode",
                        one_of(
                            "decide: they find out facts, then make a call. talk: a hard \
                             conversation with somebody you describe. teach: they explain to a \
                             beginner with one wrong idea.",
                            &MODES
                        )
                    ),
                    ("topic", text(NEW_TOPIC_ARG)),
                    ("title", text("A few words.")),
                    ("role", text("Who they are in it, starting \"You are\".")),
                    ("brief", text("The situation as they first hear it, in Markdown.")),
                    ("facts", facts_schema()),
                    ("counterpart", counterpart_schema()),
                    (
                        "guide",
                        text(
                            "What it is marked against: strong reasoning, the traps, the best \
                             case for each side. They do not see it until then."
                        )
                    ),
                    (
                        "judged_on",
                        list(
                            "Teach: the points a good explanation makes. Otherwise the three to \
                             five skills it calls for, needed when the topic has no skills of its \
                             own and left out when it has."
                        )
                    ),
                ],
                &["mode", "title", "brief", "guide"]
            ),
            "Write a case for them to work through in Practice, for a decision or a \
             conversation that reading would not teach. Say that it is there, and never tell \
             them the guide, the hidden facts or what the other side hides.",
            run_add_case
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "record_practice_answer",
            Write,
            Practice,
            schema(
                vec![
                    ("card_id", text("Id of the card, from list_practice_cards.")),
                    (
                        "rung",
                        one_of(
                            "The `rung` of the question you asked. Defaults to the card's \
                             current one.",
                            &RUNGS
                        )
                    ),
                    ("grade", one_of("How it went. Be strict: vague is not gotIt.", &GRADES)),
                    ("said", text("What they answered, in their words.")),
                ],
                &["card_id", "grade"]
            ),
            "Record their answer to a card you asked in this conversation, so that it comes \
             back when it should. Once for each answer, only for one they gave.",
            run_record
        )
    },
];

fn cards_schema() -> Value {
    json!({
        "type": "array",
        "maxItems": MOST_CARDS,
        "description": "The cards.",
        "items": {
            "type": "object",
            "properties": {
                "statement": {
                    "type": "string",
                    "description": "What to remember, in a sentence or two."
                },
                "passage": {
                    "type": "string",
                    "description": "The words around it, when they help."
                },
                "questions": {
                    "type": "array",
                    "description": "Up to one for each rung. Practice writes the ones left out.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "rung": { "type": "string", "enum": RUNGS },
                            "ask": { "type": "string" },
                            "answer": { "type": "string", "description": "A strong answer." },
                            "mistakes": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "What people commonly get wrong."
                            }
                        },
                        "required": ["rung", "ask", "answer"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["statement"],
            "additionalProperties": false
        }
    })
}

fn facts_schema() -> Value {
    json!({
        "type": "array",
        "description": "decide: what there is to find out, one fact each. Each is told only \
                        when asked about.",
        "items": {
            "type": "object",
            "properties": {
                "label": {
                    "type": "string",
                    "description": "What it is about, never the fact itself: \"how much money \
                                    is left\"."
                },
                "body": { "type": "string", "description": "The fact." }
            },
            "required": ["label", "body"],
            "additionalProperties": false
        }
    })
}

fn counterpart_schema() -> Value {
    json!({
        "type": "object",
        "description": "talk and teach: who is across the table.",
        "properties": {
            "name": { "type": "string" },
            "who": {
                "type": "string",
                "description": "Who they are and how they come across. They are told this."
            },
            "wants": { "type": "string", "description": "What they are after. Hidden." },
            "hides": {
                "type": "string",
                "description": "What they will not say unprompted; in teach, their wrong idea."
            }
        },
        "required": ["name", "who"],
        "additionalProperties": false
    })
}

/// Is nobody here: a routine, a job or what follows one, or a dream?
fn alone(ctx: &ToolContext<'_>) -> bool {
    ctx.unattended || ctx.follow_up || ctx.drafting.is_some()
}

/// Who wrote an item, in the words the trust code reads off a record. What
/// was kept or brought in is somebody else's, which it knows as "web".
fn origin_word(origin: &PracticeOrigin) -> &'static str {
    match origin {
        // Questions a model added to it were written from their words alone.
        PracticeOrigin::Written => "own",
        PracticeOrigin::Kept | PracticeOrigin::Imported { .. } => "web",
        PracticeOrigin::Prepared | PracticeOrigin::Again { .. } => "assistant",
    }
}

/// Is this item's text left out for this caller? Only what they wrote
/// themselves can be trusted to quote nothing the caller may not see.
fn hidden(ctx: &ToolContext<'_>, item: &PracticeItem) -> bool {
    item.origin != PracticeOrigin::Written && ctx.hides_assistants_writing()
}

/// The topic `wanted` names, by id or by name. Two of one name are the
/// person's doing, and the older one is meant.
fn find_topic<'a>(topics: &'a [PracticeTopic], wanted: &str) -> Option<&'a PracticeTopic> {
    match wanted.trim().parse::<PracticeTopicId>() {
        Ok(id) => topics.iter().find(|t| t.id == id),
        Err(_) => topics.iter().find(|t| same_name(&t.name, wanted)),
    }
}

fn no_topic(args: &Args<'_>, wanted: &str) -> Error {
    args.bad(format!(
        "there is no topic {wanted:?}. list_practice_topics names the ones there are."
    ))
}

/// Where new items are to go: a topic that is there, or one still to be saved,
/// so that nothing is made for a call that is then refused.
struct Place {
    topic: Option<PracticeTopic>,
    new: bool,
}

impl Place {
    fn of(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Self> {
        let Some(wanted) = args.opt_str("topic") else {
            return Ok(Self { topic: None, new: false });
        };
        let topics = ctx.vault.practice_topics()?;
        if let Some(topic) = find_topic(&topics, wanted) {
            return Ok(Self { topic: Some(topic.clone()), new: false });
        }
        // An id that names nothing is a mistake, not a name for a new topic.
        if wanted.trim().parse::<PracticeTopicId>().is_ok() {
            return Err(no_topic(args, wanted));
        }
        let topic = PracticeTopic::new(wanted.trim(), ctx.now().timestamp());
        topic.validate()?;
        Ok(Self { topic: Some(topic), new: true })
    }

    fn id(&self) -> Option<PracticeTopicId> {
        self.topic.as_ref().map(|t| t.id)
    }

    fn save(&self, ctx: &ToolContext<'_>) -> Result<()> {
        match &self.topic {
            Some(topic) if self.new => ctx.vault.save_practice_topic(topic),
            _ => Ok(()),
        }
    }

    fn json(&self) -> Value {
        match &self.topic {
            Some(t) => json!({ "id": t.id.to_string(), "name": t.name, "created": self.new }),
            None => Value::Null,
        }
    }
}

/// How many cards of one topic, or of none, are due today.
fn due_in(ctx: &ToolContext<'_>, items: &[PracticeItem], topic: Option<PracticeTopicId>) -> usize {
    items
        .iter()
        .filter(|i| i.topic_id == topic)
        .filter_map(PracticeItem::card)
        .filter(|c| c.state == CardState::Learning)
        .filter(|c| c.memory.is_some_and(|m| m.is_due(ctx.today)))
        .count()
}

fn counts_json(counts: CardCounts, due: usize) -> Value {
    json!({
        "cards": counts.cards,
        "waiting": counts.waiting,
        "stuck": counts.stuck,
        "due": due,
    })
}

fn run_topics(ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    let items = ctx.vault.practice_items(&PracticeQuery::default())?;
    let home = view::home(ctx.vault.practice_topics()?, &items, ctx.today);
    let topics: Vec<Value> = home
        .topics
        .iter()
        .map(|summary| {
            let topic = &summary.topic;
            let mut out = counts_json(summary.counts, due_in(ctx, &items, Some(topic.id)));
            out["id"] = json!(topic.id.to_string());
            out["name"] = json!(topic.name);
            out["aim"] = json!(topic.aim);
            out["skills"] = json!(topic.skills);
            out["paused"] = json!(topic.paused);
            out["cases_open"] = json!(
                home.open
                    .iter()
                    .filter(|row| row.topic_id == Some(topic.id) && row.kind == PracticeKind::Case)
                    .filter(|row| {
                        matches!(row.phase, Some(PracticePhase::Ready | PracticePhase::Open))
                    })
                    .count()
            );
            // The notes are what the assistant noticed; the rest is theirs.
            out["origin"] = json!(if topic.notes.is_empty() { "own" } else { "assistant" });
            if !topic.notes.is_empty() {
                if ctx.hides_assistants_writing() {
                    out["withheld"] = json!(ctx.withheld_note());
                } else {
                    out["notes"] = json!(topic.notes);
                }
            }
            out
        })
        .collect();
    Ok(json!({
        "count": topics.len(),
        "topics": topics,
        "unsorted": counts_json(home.unsorted, due_in(ctx, &items, None)),
        "today": home.session,
        "sets_under_way": sets_under_way(ctx, &items),
    }))
}

/// The sets of cards that are being made, and what each waits for.
fn sets_under_way(ctx: &ToolContext<'_>, items: &[PracticeItem]) -> Vec<Value> {
    let under_way = items.iter().filter_map(|item| {
        let set = item.set().filter(|set| set.stage != SetStage::Added)?;
        let stage = match set.stage {
            _ if item.failure.is_some() => "stopped: they can press Try again",
            SetStage::Planned => "the plan waits for them to look at",
            SetStage::Ready => "the cards wait for them to look at and add",
            SetStage::Research | SetStage::Plan | SetStage::Lines => "being planned",
            _ => "being written",
        };
        let name = if hidden(ctx, item) { Value::Null } else { json!(item.title()) };
        Some(json!({
            "id": item.id.to_string(),
            "name": name,
            "stage": stage,
            "planned": set.planned(),
            "written": set.written(),
        }))
    });
    under_way.collect()
}

fn card_json(ctx: &ToolContext<'_>, item: &PracticeItem, topic: Option<&str>) -> Option<Value> {
    let card = item.card()?;
    let mut out = json!({
        "id": item.id.to_string(),
        "state": card.state,
        "origin": origin_word(&item.origin),
    });
    if let Some(topic) = topic {
        out["topic"] = json!(topic);
    }
    if let Some(memory) = card.memory {
        out["due"] = json!(memory.due.to_string());
    }
    if hidden(ctx, item) {
        out["withheld"] = json!(ctx.withheld_note());
        return Some(out);
    }
    out["statement"] = json!(card.statement);
    if let Some(source) = card.source.as_ref().filter(|s| !s.label.is_empty()) {
        out["source"] = json!(source.label);
    }
    let question = card.question();
    out["question"] = json!({
        "rung": question.rung,
        "ask": question.ask.in_words(),
        "answer": question.answer.in_words(),
        "mistakes": question.mistakes,
    });
    Some(out)
}

/// Does the card say `words`, which are lowercase, anywhere it may be read?
fn says(item: &PracticeItem, words: &str) -> bool {
    item.card().is_some_and(|card| {
        [&card.statement, &card.passage]
            .into_iter()
            .chain(card.questions.iter().map(|q| &q.ask.text))
            .any(|text| text.to_lowercase().contains(words))
    })
}

fn run_cards(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let topics = ctx.vault.practice_topics()?;
    let only = args
        .opt_str("topic")
        .map(|wanted| {
            find_topic(&topics, wanted).map(|t| t.id).ok_or_else(|| no_topic(args, wanted))
        })
        .transpose()?;
    let mut items = ctx.vault.practice_items(&PracticeQuery {
        kinds: vec![PracticeKind::Card],
        ..PracticeQuery::default()
    })?;
    // The day is settled before a search narrows it: a search does not make
    // room for more, nor for another card of a note.
    let day = session::queue(&items, &topics, only, ctx.today);
    let a_session = day.next.len();
    let today: Vec<PracticeItemId> = day.today.iter().map(|item| item.id).collect();
    items.retain(|item| only.is_none() || item.topic_id == only);
    if let Some(words) = args.opt_str("search") {
        let words = words.trim().to_lowercase();
        // Matching a withheld card would tell what it says.
        items.retain(|item| !hidden(ctx, item) && says(item, &words));
    }
    let due = session::queue(&items, &topics, only, ctx.today).due;
    let asked: Vec<&PracticeItem> = if args.bool_or("due_only", false) {
        let left: HashMap<PracticeItemId, &PracticeItem> =
            items.iter().map(|item| (item.id, item)).collect();
        today.iter().filter_map(|id| left.get(id).copied()).take(a_session).collect()
    } else {
        items.iter().collect()
    };
    let cards: Vec<Value> = asked
        .iter()
        .take(args.limit() as usize)
        .filter_map(|item| {
            let topic = topics.iter().find(|t| Some(t.id) == item.topic_id);
            card_json(ctx, item, topic.map(|t| t.name.as_str()))
        })
        .collect();
    Ok(json!({
        "count": cards.len(),
        "matching": asked.len(),
        "due": due,
        "cards": cards,
    }))
}

/// `value` with every `null` in an object taken out: models write them for
/// what they have nothing to say about, and a draft's text fields do not take
/// them.
fn without_nulls(value: &Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k.clone(), without_nulls(v)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(without_nulls).collect()),
        other => other.clone(),
    }
}

/// What another model wrote is brought in, like a file; so is what the
/// assistant took from somebody else's words.
fn written_origin(ctx: &ToolContext<'_>, source: Option<&str>) -> PracticeOrigin {
    match source {
        Some(from) => PracticeOrigin::Imported { from: from.to_string() },
        None if matches!(ctx.caller, Some(Caller::Mcp { .. })) => {
            PracticeOrigin::Imported { from: "another program".to_string() }
        }
        None => PracticeOrigin::Prepared,
    }
}

fn run_add_cards(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let given = args.get("cards").ok_or_else(|| args.bad("`cards` is required"))?;
    let drafts: Vec<CardDraft> = serde_json::from_value(without_nulls(given))
        .map_err(|e| args.bad(format!("`cards` must be a list of cards: {e}")))?;
    if drafts.is_empty() || drafts.len() > MOST_CARDS {
        return Err(args.bad(format!("give between 1 and {MOST_CARDS} cards")));
    }
    let place = Place::of(ctx, args)?;
    let alone = alone(ctx);
    if alone && (place.topic.is_none() || place.new) {
        return Err(args.bad(
            "working on your own, add cards only to a topic that is already there. \
             list_practice_topics names them.",
        ));
    }
    let waiting = alone || args.bool_or("waiting", false);
    let source = args.opt_str("source").map(str::trim);
    let origin = written_origin(ctx, source);
    let now = ctx.now().timestamp();

    // All of them are made and checked before any is saved, so that a call is
    // never half done.
    let mut items = Vec::with_capacity(drafts.len());
    for (n, mut draft) in drafts.into_iter().enumerate() {
        // A page is drawn from what Practice's own preparing asks for.
        draft.picture.clear();
        let mut card = draft.into_card().map_err(|e| args.bad(format!("card {}: {e}", n + 1)))?;
        card.source = source.map(|label| PracticeSource { label: label.to_string(), link: None });
        if waiting {
            card.state = CardState::Waiting;
        }
        let mut item = PracticeItem::new(place.id(), origin.clone(), PracticeBody::Card(card), now);
        if !waiting {
            item.begin_card()?;
        }
        item.validate()?;
        items.push(item);
    }
    place.save(ctx)?;
    for item in &items {
        ctx.vault.add_practice_item(item)?;
    }
    let ids: Vec<String> = items.iter().map(|i| i.id.to_string()).collect();
    Ok(json!({
        "ok": true,
        "action": "created",
        "kind": "practice card",
        "ids": ids,
        "topic": place.json(),
        "waiting": waiting,
    }))
}

fn run_make_set(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    if alone(ctx) {
        return Err(args.bad(
            "a set of cards is made when they ask for one, in a conversation. Working on your \
             own, leave the idea for that conversation.",
        ));
    }
    let about = args.str("about")?.trim();
    let wanted = args.opt_u32("how_many");
    if wanted.is_some_and(|n| !(MIN_SET_CARDS..=MAX_SET_CARDS).contains(&(n as usize))) {
        return Err(args.bad(format!(
            "a set has between {MIN_SET_CARDS} and {MAX_SET_CARDS} cards; leave `how_many` out \
             to let the plan decide"
        )));
    }
    let from = match args.opt_str("from").map_or("knowledge", str::trim) {
        "knowledge" => SetFrom::Nothing,
        "web" if !ctx.vault.agent_settings()?.web => {
            return Err(args.bad(
                "the web is turned off. Work from what you know, or have them turn on “Let \
                 Jatayu use the web” in Settings → Web search",
            ));
        }
        "web" => SetFrom::Web,
        "file" => {
            let file = ctx.vault.file(args.id::<FileId>("file_id", "file")?)?;
            if kept_back(ctx.withheld, file.origin) {
                return Err(kept_back_error(args.tool(), file.origin));
            }
            if !matches!(file.status, FileStatus::Present) {
                return Err(args.bad(format!("{:?} is not in Files at the moment", file.name)));
            }
            SetFrom::File { file_id: file.id, section: None, label: file.name }
        }
        _ => return Err(args.bad("`from` must be one of knowledge, web, file")),
    };
    // Only a topic that is there: a set gets one of its own when it is added,
    // and one made now would stand empty if it never is.
    let topic = match args.opt_str("topic") {
        None => None,
        Some(wanted) => {
            let topics = ctx.vault.practice_topics()?;
            Some(find_topic(&topics, wanted).ok_or_else(|| no_topic(args, wanted))?.clone())
        }
    };
    let set = PracticeSet {
        known: args.opt_str("known").map(str::trim).unwrap_or_default().to_string(),
        wanted,
        straight_on: args.bool_or("straight_on", false),
        ..PracticeSet::new(about, from)
    };
    let straight_on = set.straight_on;
    let item = set.into_item(topic.as_ref().map(|topic| topic.id), ctx.now().timestamp());
    ctx.vault.add_practice_item(&item)?;
    Ok(json!({
        "ok": true,
        "action": "started",
        "kind": "practice set",
        "id": item.id.to_string(),
        "name": item.title(),
        "topic": topic.map(|topic| topic.name),
        "note": if straight_on {
            "It is being planned and written, which takes a few minutes. The cards then wait in \
             Practice for them to look at and add."
        } else {
            "It is being planned, which takes a minute or two. The plan then waits in Practice \
             for them to look at before anything is written, and a notice says so."
        },
    }))
}

fn run_add_case(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    if alone(ctx) {
        return Err(args.bad(
            "a case is written when they ask for one, in a conversation. Working on your own, \
             leave the idea for that conversation.",
        ));
    }
    let mode = args.str("mode")?.trim().to_lowercase();
    if !MODES.contains(&mode.as_str()) {
        return Err(args.bad("`mode` must be one of decide, talk, teach"));
    }
    let mut given = without_nulls(args.value);
    // `judged_on` is how this tool spells its arguments, `judgedOn` how a
    // draft is read.
    given["judgedOn"] = json!(args.strings("judged_on"));
    let mut draft: CaseDraft =
        serde_json::from_value(given).map_err(|e| args.bad(format!("that is not a case: {e}")))?;
    draft.mode = mode.clone();
    draft.picture.clear();

    let place = Place::of(ctx, args)?;
    let skills = place.topic.as_ref().map_or(&[][..], |t| t.skills.as_slice());
    let case = draft.into_case(skills).map_err(|e| args.bad(e))?;
    let mut item = PracticeItem::new(
        place.id(),
        written_origin(ctx, None),
        PracticeBody::Case(case),
        ctx.now().timestamp(),
    );
    // Written while they were looking elsewhere: Practice marks it as new.
    item.unseen = true;
    item.validate()?;
    place.save(ctx)?;
    ctx.vault.add_practice_item(&item)?;
    Ok(json!({
        "ok": true,
        "action": "created",
        "kind": "practice case",
        "id": item.id.to_string(),
        "name": item.title(),
        "mode": mode,
        "topic": place.json(),
        "note": "They work through it in Practice. Do not tell them the guide, the facts they \
                 have not asked about, or what the other side hides.",
    }))
}

fn grade(args: &Args<'_>) -> Result<PracticeGrade> {
    match args.str("grade")?.trim().to_lowercase().as_str() {
        "missed" => Ok(PracticeGrade::Missed),
        "partly" => Ok(PracticeGrade::Partly),
        "gotit" => Ok(PracticeGrade::GotIt),
        _ => Err(args.bad("`grade` must be one of missed, partly, gotIt")),
    }
}

fn run_record(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    if alone(ctx) {
        return Err(args.bad(
            "only an answer they gave you in a conversation is recorded. Working on your own, \
             there is none.",
        ));
    }
    let id: PracticeItemId = args.id("card_id", "practice card")?;
    let rung: Option<Rung> = args.opt_enum("rung", &RUNGS)?;
    let grade = grade(args)?;
    let said = args.opt_str("said").map(str::trim).unwrap_or_default();
    let (item, ()) = ctx.vault.update_practice_item(id, ctx.now().timestamp(), |item| {
        let card = item.card_mut()?;
        let rung = rung.unwrap_or_else(|| card.question().rung);
        card.settle(rung, grade, said, ctx.today)
    })?;
    let mut out = json!({
        "ok": true,
        "action": "recorded",
        "kind": "practice card",
        "id": item.id.to_string(),
    });
    if !hidden(ctx, &item) {
        out["name"] = json!(item.title());
    }
    if let Some(card) = item.card() {
        if card.state == CardState::Stuck {
            out["note"] = json!(
                "Missed too many times in a row, so it is not asked again until they rewrite, \
                 split or drop it in Practice."
            );
        } else if let Some(memory) = card.memory {
            out["due"] = json!(memory.due.to_string());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grade_is_read_whatever_its_case_and_nothing_else_is_taken_for_one() {
        for (word, is) in [("gotIt", PracticeGrade::GotIt), (" Partly ", PracticeGrade::Partly)] {
            let v = json!({ "grade": word });
            assert_eq!(grade(&Args::new("record_practice_answer", &v)).unwrap(), is);
        }
        let v = json!({ "grade": "nearly" });
        assert!(grade(&Args::new("record_practice_answer", &v)).is_err());
    }

    #[test]
    fn nulls_a_model_writes_are_as_if_left_out() {
        let v = json!([{ "statement": "x", "passage": null }]);
        assert_eq!(without_nulls(&v), json!([{ "statement": "x" }]));
    }

    #[test]
    fn a_topic_is_found_by_its_id_or_its_name_in_any_case() {
        let now = jiff::Timestamp::UNIX_EPOCH;
        let topics = [PracticeTopic::new("Rust async", now)];
        assert!(find_topic(&topics, " rust ASYNC ").is_some());
        assert!(find_topic(&topics, &topics[0].id.to_string()).is_some());
        assert!(find_topic(&topics, "Rust").is_none());
    }
}
