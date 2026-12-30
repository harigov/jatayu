//! What somebody is waiting for on the screen.
//!
//! All four ask one question of a model and write nothing until it has
//! answered: what somebody typed stays on their screen until then, so a model
//! that cannot be reached leaves nothing half written. A conversation may go
//! on from another device while a model thinks, and an answer made from how it
//! stood before is not written into how it stands now.

use std::sync::Arc;
use std::time::Duration;

use jatayu_core::PracticeItemId;
use jatayu_core::llm::ModelTier;
use jatayu_core::practice::{
    CaseMode, MAX_CONTENT_BYTES, MAX_SAID_BYTES, PracticeCard, PracticeGrade, PracticeItem,
    PracticePhase, PracticeQuestion, PracticeTurn, Speaker, clip, session, set::SetCardDraft,
    words_of,
};
use serde::{Deserialize, Serialize};

use super::{Asker, Models, Prompt, Subject, WAITING, ask_for, prompts};
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};

/// How much of the talk about one card goes with the next question: the latest
/// turns,
const ASKED_TURNS: usize = 12;
/// and this much of each. The caller keeps that talk, so nothing else bounds
/// what it sends.
const ASKED_TURN_BYTES: usize = 4_000;
/// How many turns of questions about a marked case are kept, the oldest going
/// first. They are stored with the case and sent with every further question.
const AFTER_TURNS: usize = 40;
/// How many facts one answer may turn over.
const FACTS_AT_ONCE: usize = 3;
/// How long the strongest model has to look at a card again: it works things
/// out first.
const LOOKING_AGAIN: Duration = Duration::from_secs(120);

/// What a model makes of an answer: a grade for the person to settle, and the
/// one thing that would most improve it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeCheck {
    pub grade: PracticeGrade,
    #[serde(default)]
    pub missing: String,
}

/// What the strongest model makes of a card somebody thinks is wrong.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeRecheck {
    /// It is right as it is.
    pub stands: bool,
    pub why: String,
    /// The card put right, when it does not stand and there is a better one.
    pub statement: String,
    pub questions: Vec<PracticeQuestion>,
}

#[derive(Deserialize)]
struct Looked {
    stands: bool,
    why: String,
    #[serde(flatten)]
    card: SetCardDraft,
}

/// What a counterpart, or a model asked about something, says.
#[derive(Deserialize)]
struct Reply {
    reply: String,
}

/// What answers a question about a decision: which facts it turns over, by
/// number, and words only when there are none.
#[derive(Deserialize)]
struct Played {
    facts: Vec<i64>,
    #[serde(default)]
    reply: Option<String>,
}

/// Compare what somebody said with the answer to the question they were asked.
/// `place` names the question in a round, and `shown` is what a card asked.
pub async fn check(
    svc: &Arc<Service>,
    id: PracticeItemId,
    place: Option<(usize, usize)>,
    shown: &str,
    said: &str,
) -> CommandResult<PracticeCheck> {
    let models = Models::of(&svc.require()?);
    check_with(svc, &models, id, place, shown, said).await
}

async fn check_with(
    svc: &Arc<Service>,
    asker: &dyn Asker,
    id: PracticeItemId,
    place: Option<(usize, usize)>,
    shown: &str,
    said: &str,
) -> CommandResult<PracticeCheck> {
    let said = session::said(said)?;
    let Subject { item, topic } = read(svc, id).await?;
    let spelling = place.is_none() && topic.is_some_and(|topic| topic.spelling);
    let question = match place {
        None => card_question(&item, shown)?,
        Some((part, question)) => item
            .gaps()
            .ok_or_else(|| refused("that is not a round of questions"))?
            .parts
            .get(part)
            .and_then(|part| part.questions.get(question))
            .ok_or_else(|| refused("there is no such question"))?
            .question
            .clone(),
    };
    if is_the_answer(&question, &said, spelling) {
        return Ok(PracticeCheck { grade: PracticeGrade::GotIt, missing: String::new() });
    }
    let prompt = prompts::check(&item, &question, &said, spelling);
    let mut check: PracticeCheck = ask_for(asker, ModelTier::Medium, prompt, WAITING).await?;
    check.missing = check.missing.trim().to_string();
    Ok(check)
}

/// Whether what was said is the answer word for word, which takes no model to
/// see. Letters and marks count only where spelling does.
fn is_the_answer(question: &PracticeQuestion, said: &str, spelling: bool) -> bool {
    let answer = &question.answer;
    if !answer.media.is_empty() || answer.text.trim().is_empty() {
        return false;
    }
    if spelling {
        // An exclamation mark after anything but a letter says something: 5!
        let bare = |text: &str| {
            let text = text.trim().trim_end_matches(['.', '。']);
            let less = text.trim_end_matches(['!', '?']);
            let kept = if less.ends_with(char::is_alphabetic) { less } else { text };
            kept.to_string()
        };
        return bare(&answer.text) == bare(said);
    }
    words_of(&answer.text) == words_of(said)
}

/// Have the strongest model look again at a card that seems wrong. Nothing is
/// written.
pub async fn recheck(svc: &Arc<Service>, id: PracticeItemId) -> CommandResult<PracticeRecheck> {
    let models = Models::of(&svc.require()?);
    recheck_with(svc, &models, id).await
}

async fn recheck_with(
    svc: &Arc<Service>,
    asker: &dyn Asker,
    id: PracticeItemId,
) -> CommandResult<PracticeRecheck> {
    let item = read(svc, id).await?.item;
    let card = item.card().ok_or_else(|| refused("that is not a card"))?;
    let prompt = prompts::sets::recheck(&item, card);
    let looked: Looked = ask_for(asker, ModelTier::Large, prompt, LOOKING_AGAIN).await?;
    let why = looked.why.trim().to_string();
    let better = if looked.stands { None } else { looked.card.into_words() };
    Ok(match better {
        Some((statement, mut questions)) => {
            keep_media(card, &mut questions);
            PracticeRecheck { stands: false, why, statement, questions }
        }
        None => PracticeRecheck {
            stands: looked.stands,
            why,
            statement: String::new(),
            questions: Vec::new(),
        },
    })
}

/// Put the pictures and the sound of `card` on the questions that are to take
/// the place of its own. A model is told of them and cannot give them back.
fn keep_media(card: &PracticeCard, questions: &mut [PracticeQuestion]) {
    let only = questions.len() == 1 && card.questions.len() == 1;
    for question in questions {
        let own = card.questions.iter().find(|own| only || own.rung == question.rung);
        if let Some(own) = own {
            question.ask.media.clone_from(&own.ask.media);
            question.answer.media.clone_from(&own.answer.media);
        }
    }
}

/// Answer a question about the card just answered. `turns` is what has been
/// asked about it already; nothing of it is kept here.
pub async fn about_card(
    svc: &Arc<Service>,
    id: PracticeItemId,
    shown: &str,
    said: &str,
    turns: &[PracticeTurn],
    text: &str,
) -> CommandResult<String> {
    let models = Models::of(&svc.require()?);
    about_card_with(svc, &models, id, shown, said, turns, text).await
}

async fn about_card_with(
    svc: &Arc<Service>,
    asker: &dyn Asker,
    id: PracticeItemId,
    shown: &str,
    said: &str,
    turns: &[PracticeTurn],
    text: &str,
) -> CommandResult<String> {
    let text = session::said(text)?;
    let item = read(svc, id).await?.item;
    let question = card_question(&item, shown)?;
    let mut said = said.to_string();
    clip(&mut said, MAX_SAID_BYTES);
    let latest: Vec<PracticeTurn> = turns[turns.len().saturating_sub(ASKED_TURNS)..]
        .iter()
        .map(|turn| {
            let mut turn = turn.clone();
            clip(&mut turn.text, ASKED_TURN_BYTES);
            turn
        })
        .collect();
    let prompt = prompts::about_card(&item, &question, &said, &latest, &text);
    reply_to(asker, ModelTier::Medium, prompt).await
}

/// Say or ask something in an open case, and keep both it and the answer.
pub async fn say(
    svc: &Arc<Service>,
    id: PracticeItemId,
    text: &str,
) -> CommandResult<PracticeItem> {
    let models = Models::of(&svc.require()?);
    say_with(svc, &models, id, text).await
}

async fn say_with(
    svc: &Arc<Service>,
    asker: &dyn Asker,
    id: PracticeItemId,
    text: &str,
) -> CommandResult<PracticeItem> {
    let text = session::said(text)?;
    let item = read(svc, id).await?.item;
    let case = item.case().ok_or_else(|| refused("that is not a case"))?;
    case.check_open()?;
    let heard = case.turns.len();
    let prompt = prompts::play(&item, case, &text);
    let (reply, facts) = match case.mode {
        CaseMode::Decide => {
            let played: Played = ask_for(asker, ModelTier::Medium, prompt, WAITING).await?;
            let mut reply = played.reply.unwrap_or_default();
            clip(&mut reply, MAX_CONTENT_BYTES);
            (reply, turned_over(&played.facts, case.facts.len()))
        }
        CaseMode::Talk | CaseMode::Teach => {
            (reply_to(asker, ModelTier::Medium, prompt).await?, Vec::new())
        }
    };
    let now = svc.now();
    let written = svc
        .on_vault(move |vault| {
            vault.update_practice_item(id, now, |item| {
                let case = item.case_mut()?;
                if case.turns.len() != heard {
                    return Ok(false);
                }
                case.exchange(&text, &reply, &facts, now)?;
                Ok(true)
            })
        })
        .await?;
    match written {
        (item, true) => Ok(item.for_person()),
        (_, false) => Err(moved_on()),
    }
}

/// Ask about a case that has been marked. The large model answers, not the one
/// that played it.
pub async fn after(
    svc: &Arc<Service>,
    id: PracticeItemId,
    text: &str,
) -> CommandResult<PracticeItem> {
    let models = Models::of(&svc.require()?);
    after_with(svc, &models, id, text).await
}

async fn after_with(
    svc: &Arc<Service>,
    asker: &dyn Asker,
    id: PracticeItemId,
    text: &str,
) -> CommandResult<PracticeItem> {
    let text = session::said(text)?;
    let item = read(svc, id).await?.item;
    let case = item.case().ok_or_else(|| refused("that is not a case"))?;
    let heard = match &case.result {
        Some(result) if case.phase == PracticePhase::Done => result.after.clone(),
        _ => return Err(refused("that case has not been marked yet")),
    };
    let prompt = prompts::after(&item, case, &text);
    let reply = reply_to(asker, ModelTier::Large, prompt).await?;
    let now = svc.now();
    let written = svc
        .on_vault(move |vault| {
            vault.update_practice_item(id, now, |item| {
                // The whole list is compared and not its length, which stops
                // growing once the oldest turns are being dropped.
                let Some(result) = item.case_mut()?.result.as_mut().filter(|r| r.after == heard)
                else {
                    return Ok(false);
                };
                for (who, text) in [(Speaker::Me, text), (Speaker::Them, reply)] {
                    result.after.push(PracticeTurn { who, text, facts: Vec::new(), at: now });
                }
                let over = result.after.len().saturating_sub(AFTER_TURNS);
                result.after.drain(..over);
                Ok(true)
            })
        })
        .await?;
    match written {
        (item, true) => Ok(item.for_person()),
        (_, false) => Err(moved_on()),
    }
}

// ---- pieces ----------------------------------------------------------------

async fn read(svc: &Arc<Service>, id: PracticeItemId) -> CommandResult<Subject> {
    let vault = svc.require()?;
    blocking(move || Subject::read(&vault, id)).await
}

/// The question that was on the screen, whose words were `shown`.
fn card_question(item: &PracticeItem, shown: &str) -> CommandResult<PracticeQuestion> {
    Ok(item.card().ok_or_else(|| refused("that is not a card"))?.question_shown(shown))
}

/// What a model said, where words are all that was asked of it. Saying nothing
/// is a failure, to be tried again.
async fn reply_to(asker: &dyn Asker, tier: ModelTier, prompt: Prompt) -> CommandResult<String> {
    let answer: Reply = ask_for(asker, tier, prompt, WAITING).await?;
    let mut reply = answer.reply.trim().to_string();
    if reply.is_empty() {
        return Err(CommandError::new(codes::QUICK, "nothing came back; try again"));
    }
    clip(&mut reply, MAX_CONTENT_BYTES);
    Ok(reply)
}

/// The facts a model named, as places in a list of `count`: those that are
/// there, each once, and no more than one answer may turn over.
fn turned_over(named: &[i64], count: usize) -> Vec<u32> {
    let mut facts: Vec<u32> = Vec::new();
    for index in named.iter().filter_map(|n| u32::try_from(*n).ok()) {
        if (index as usize) < count && !facts.contains(&index) && facts.len() < FACTS_AT_ONCE {
            facts.push(index);
        }
    }
    facts
}

fn refused(why: &str) -> CommandError {
    CommandError::new(codes::INVALID, why)
}

fn moved_on() -> CommandError {
    CommandError::new(
        codes::CONFLICT,
        "more was said here while that was being answered; read it, then say it again",
    )
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use jatayu_core::practice::case::CASE_IS_SILENT;
    use jatayu_core::practice::{
        CaseFact, CaseResult, Counterpart, GapPart, GapQuestion, PracticeBody, PracticeCard,
        PracticeCase, PracticeContent, PracticeGaps, PracticeOrigin, Rung,
    };
    use jiff::Timestamp;
    use serde_json::{Value, json};

    use super::*;
    use crate::speech::transcribe::BoxFuture;

    type Meanwhile = Box<dyn FnOnce() + Send>;

    /// A model that gives the answers it was handed, in order, and remembers
    /// what it was asked.
    #[derive(Default)]
    struct Scripted {
        answers: Mutex<VecDeque<CommandResult<Value>>>,
        asked: Mutex<Vec<(ModelTier, Prompt, Duration)>>,
        /// Run while it is thinking, once.
        meanwhile: Mutex<Option<Meanwhile>>,
    }

    impl Scripted {
        fn saying(answers: impl IntoIterator<Item = Value>) -> Self {
            Self { answers: Mutex::new(answers.into_iter().map(Ok).collect()), ..Self::default() }
        }

        fn failing() -> Self {
            let error = CommandError::new(codes::QUICK, "no model");
            Self { answers: Mutex::new([Err(error)].into()), ..Self::default() }
        }

        fn asked(&self) -> Vec<(ModelTier, Prompt, Duration)> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl Asker for Scripted {
        fn ask<'a>(
            &'a self,
            tier: ModelTier,
            prompt: Prompt,
            within: Duration,
        ) -> BoxFuture<'a, CommandResult<Value>> {
            Box::pin(async move {
                self.asked.lock().unwrap().push((tier, prompt, within));
                let meanwhile = self.meanwhile.lock().unwrap().take();
                if let Some(meanwhile) = meanwhile {
                    meanwhile();
                }
                self.answers.lock().unwrap().pop_front().expect("one question too many")
            })
        }
    }

    fn service() -> (Arc<Service>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let config = jatayu_core::VaultConfig {
            name: "Test".into(),
            backend: "sqlite".into(),
            settings: Default::default(),
            password: None,
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            auto_lock_seconds: 900,
            forget_key_seconds: 0,
        };
        let svc = Arc::new(Service::new());
        svc.set(jatayu_vault::create(dir.path(), config).unwrap());
        (svc, dir)
    }

    fn keep(svc: &Service, body: PracticeBody) -> PracticeItemId {
        let item = PracticeItem::new(None, PracticeOrigin::Written, body, Timestamp::now());
        svc.require().unwrap().add_practice_item(&item).unwrap();
        item.id
    }

    fn stored(svc: &Service, id: PracticeItemId) -> PracticeItem {
        svc.require().unwrap().practice_item(id).unwrap()
    }

    fn question(ask: &str) -> PracticeQuestion {
        PracticeQuestion {
            rung: Rung::Recall,
            ask: PracticeContent::text(ask),
            answer: PracticeContent::text("Destructors run."),
            mistakes: Vec::new(),
        }
    }

    fn card(svc: &Service) -> PracticeItemId {
        let mut card = PracticeCard::new("A dropped future runs its destructors.");
        card.questions = vec![question("What happens on drop?")];
        keep(svc, PracticeBody::Card(card))
    }

    fn decision() -> PracticeCase {
        let fact = |label: &str, body: &str| CaseFact {
            label: label.into(),
            body: PracticeContent::text(body),
            revealed: false,
        };
        let mut case = PracticeCase::new(CaseMode::Decide, "selling");
        case.title = "The offer".into();
        case.brief = PracticeContent::text("Somebody wants to buy the company.");
        case.facts = vec![
            fact("money left", "Nine months."),
            fact("other bidders", "None."),
            fact("the team", "Two would leave."),
            fact("the buyer", "Pays in shares."),
        ];
        case.guide = PracticeContent::text("Ask about the runway first.");
        case.judged_on = vec!["Asks before deciding".into()];
        case.phase = PracticePhase::Ready;
        case
    }

    fn talk() -> PracticeCase {
        let mut case = decision();
        case.mode = CaseMode::Talk;
        case.facts.clear();
        case.counterpart = Some(Counterpart {
            name: "Sam".into(),
            who: "An engineer".into(),
            wants: "A raise".into(),
            hides: "Another offer".into(),
        });
        case
    }

    fn marked() -> PracticeCase {
        let mut case = decision();
        case.finish("Decline.").unwrap();
        case.mark(CaseResult {
            summary: "You asked little.".into(),
            marks: Vec::new(),
            counter: String::new(),
            lines: Vec::new(),
            by_self: false,
            after: Vec::new(),
            at: Timestamp::UNIX_EPOCH,
        });
        case
    }

    #[tokio::test]
    async fn an_answer_is_checked_against_the_cards_own_question() {
        let (svc, _dir) = service();
        let id = card(&svc);
        let model = Scripted::saying([json!({ "grade": "partly", "missing": " When. " })]);
        let check = check_with(&svc, &model, id, None, "", " They run. ").await.unwrap();
        assert_eq!(check, PracticeCheck { grade: PracticeGrade::Partly, missing: "When.".into() });
        let (tier, prompt, within) = model.asked().remove(0);
        assert_eq!((tier, within), (ModelTier::Medium, WAITING));
        assert!(prompt.user.contains("What happens on drop?"), "{}", prompt.user);
        assert!(prompt.user.ends_with("They run."), "{}", prompt.user);

        // One whose questions were written while the one that stood in for
        // them was being answered.
        let stood_in = PracticeCard::new("A dropped future runs its destructors.").question();
        let model = Scripted::saying([json!({ "grade": "gotIt" })]);
        check_with(&svc, &model, id, None, &stood_in.ask.text, "They run.").await.unwrap();
        let (_, prompt, _) = model.asked().remove(0);
        assert!(prompt.user.contains(&stood_in.ask.text), "{}", prompt.user);
        assert!(!prompt.user.contains("What happens on drop?"), "{}", prompt.user);

        let silent = Scripted::default();
        assert!(check_with(&svc, &silent, id, None, "", "  ").await.is_err());
        assert!(check_with(&svc, &silent, id, Some((0, 0)), "", "x").await.is_err());
        assert!(silent.asked().is_empty());
    }

    #[tokio::test]
    async fn the_answer_word_for_word_takes_no_model() {
        let (svc, _dir) = service();
        let id = card(&svc);
        let silent = Scripted::default();
        for said in ["Destructors run.", "destructors run", "  “Destructors run”  "] {
            let check = check_with(&svc, &silent, id, None, "", said).await.unwrap();
            assert_eq!(check.grade, PracticeGrade::GotIt, "{said}");
        }
        assert!(silent.asked().is_empty());
        let answer =
            |text: &str| PracticeQuestion { answer: PracticeContent::text(text), ..question("?") };
        assert!(!is_the_answer(&answer("C++"), "C", false));
        assert!(!is_the_answer(&answer("=="), "!=", false));
        assert!(!is_the_answer(&answer(""), "", false));
        for (right, wrong) in [
            ("C#", "C"),
            ("f'(x)", "f(x)"),
            ("5!", "5"),
            (".5", "5"),
            ("a.b", "a b"),
            ("&x", "x"),
            ("(a, b]", "[a, b)"),
            ("String?", "String"),
        ] {
            assert!(!is_the_answer(&answer(right), wrong, false), "{right} is not {wrong}");
            assert!(is_the_answer(&answer(right), right, false), "{right}");
        }
        assert!(is_the_answer(&answer("`Vec<T>`, on the heap."), "vec<t> on the heap", false));
        assert!(is_the_answer(&answer("The player’s, always"), "The player's always", false));
        assert!(is_the_answer(&answer("¡Hola!"), "¡Hola", true));
        assert!(!is_the_answer(&answer("5!"), "5", true));
        // Where the spelling is what is learned, a capital is a letter too.
        assert!(is_the_answer(&answer("Das Haus."), "Das Haus", true));
        assert!(!is_the_answer(&answer("Das Haus."), "das haus", true));
        assert!(!is_the_answer(&answer("mañana"), "manana", false));
    }

    #[tokio::test]
    async fn looking_again_says_what_is_wrong_and_writes_nothing() {
        let (svc, _dir) = service();
        let id = card(&svc);
        let before = stored(&svc, id);
        let model = Scripted::saying([
            json!({ "stands": true, "why": " It is right. " }),
            json!({ "stands": false, "why": "Only when polled.", "statement": "A better one.",
                "questions": [{ "rung": "recall", "ask": "When?", "answer": "When polled." }] }),
            json!({ "stands": false, "why": "It is wrong.", "statement": "", "questions": [] }),
        ]);
        let look = || recheck_with(&svc, &model, id);
        let first = look().await.unwrap();
        assert_eq!((first.stands, first.why.as_str()), (true, "It is right."));
        let second = look().await.unwrap();
        assert_eq!((second.stands, second.questions.len()), (false, 1));
        assert_eq!(second.statement, "A better one.");
        let third = look().await.unwrap();
        assert!(!third.stands && third.questions.is_empty(), "wrong, with nothing better");
        let (tier, prompt, within) = model.asked().remove(0);
        assert_eq!((tier, within), (ModelTier::Large, LOOKING_AGAIN));
        assert!(prompt.user.contains("Destructors run."), "{}", prompt.user);
        assert_eq!(stored(&svc, id), before);
    }

    #[tokio::test]
    async fn an_answer_in_a_round_is_checked_against_the_question_at_its_place() {
        let (svc, _dir) = service();
        let mut gaps = PracticeGaps::new("Rust");
        gaps.phase = PracticePhase::Ready;
        gaps.parts = vec![GapPart {
            name: "Ownership".into(),
            questions: ["first?", "second?"]
                .map(|ask| GapQuestion {
                    question: question(ask),
                    statement: "s".into(),
                    said: String::new(),
                    grade: None,
                })
                .to_vec(),
        }];
        let id = keep(&svc, PracticeBody::Gaps(gaps));
        let model = Scripted::saying([json!({ "grade": "gotIt" })]);
        let check = check_with(&svc, &model, id, Some((0, 1)), "", "yes").await.unwrap();
        assert_eq!(check.grade, PracticeGrade::GotIt);
        assert!(model.asked()[0].1.user.contains("second?"));

        let silent = Scripted::default();
        assert!(check_with(&svc, &silent, id, Some((0, 2)), "", "x").await.is_err());
        assert!(check_with(&svc, &silent, id, Some((1, 0)), "", "x").await.is_err());
        assert!(check_with(&svc, &silent, id, None, "", "x").await.is_err());
    }

    #[tokio::test]
    async fn only_the_latest_talk_about_a_card_is_sent() {
        let (svc, _dir) = service();
        let id = card(&svc);
        let turns: Vec<PracticeTurn> = (0..30)
            .map(|n| PracticeTurn {
                who: Speaker::Me,
                text: format!("turn-{n} {}", "x".repeat(2 * ASKED_TURN_BYTES)),
                facts: Vec::new(),
                at: Timestamp::UNIX_EPOCH,
            })
            .collect();
        let model = Scripted::saying([json!({ "reply": " Because. " })]);
        let reply = about_card_with(&svc, &model, id, "", "", &turns, "Why?").await.unwrap();
        assert_eq!(reply, "Because.");
        let (tier, prompt, _) = model.asked().remove(0);
        assert_eq!(tier, ModelTier::Medium);
        assert!(prompt.user.contains("turn-29 ") && prompt.user.contains("turn-18 "));
        assert!(!prompt.user.contains("turn-17 "));
        assert!(prompt.user.len() < (ASKED_TURNS + 1) * ASKED_TURN_BYTES);
    }

    #[tokio::test]
    async fn code_turns_over_the_facts_a_model_names() {
        let (svc, _dir) = service();
        let id = keep(&svc, PracticeBody::Case(decision()));
        let model = Scripted::saying([
            json!({ "facts": [9, -1, 0, 0, 1, 2, 3], "reply": "Twelve months." }),
            json!({ "facts": [], "reply": "" }),
        ]);
        let item = say_with(&svc, &model, id, " What's the runway? ").await.unwrap();
        let case = item.case().unwrap();
        assert_eq!(case.phase, PracticePhase::Open);
        assert_eq!(case.turns[0].text, "What's the runway?");
        assert_eq!((case.turns[1].text.as_str(), &case.turns[1].facts[..]), ("", &[0, 1, 2][..]));
        assert!(case.guide.is_empty() && case.facts[3].body.is_empty(), "for the person");
        assert!(!stored(&svc, id).case().unwrap().guide.is_empty(), "kept in the vault");
        assert_eq!(model.asked()[0].0, ModelTier::Medium);

        let item = say_with(&svc, &model, id, "And the weather?").await.unwrap();
        assert_eq!(item.case().unwrap().turns[3].text, CASE_IS_SILENT);
    }

    #[tokio::test]
    async fn nothing_is_stored_without_an_answer() {
        let (svc, _dir) = service();
        let id = keep(&svc, PracticeBody::Case(talk()));
        let before = stored(&svc, id);

        assert!(say_with(&svc, &Scripted::failing(), id, "Hello").await.is_err());
        let empty = Scripted::saying([json!({ "reply": "  " })]);
        let error = say_with(&svc, &empty, id, "Hello").await.unwrap_err();
        assert!(error.message.contains("try again"), "{error}");
        let silent = Scripted::default();
        assert!(say_with(&svc, &silent, id, "  ").await.is_err());
        let long = "x".repeat(MAX_SAID_BYTES + 1);
        assert!(say_with(&svc, &silent, id, &long).await.is_err());
        assert!(silent.asked().is_empty());
        assert_eq!(stored(&svc, id), before);
    }

    #[tokio::test]
    async fn only_an_open_case_is_talked_in_and_only_a_marked_one_asked_about() {
        let (svc, _dir) = service();
        let silent = Scripted::default();
        let finished = keep(&svc, PracticeBody::Case(marked()));
        assert!(say_with(&svc, &silent, finished, "Hello").await.is_err());
        let unwritten =
            keep(&svc, PracticeBody::Case(PracticeCase::new(CaseMode::Talk, "a raise")));
        assert!(say_with(&svc, &silent, unwritten, "Hello").await.is_err());
        assert!(after_with(&svc, &silent, unwritten, "Why?").await.is_err());
        let open = keep(&svc, PracticeBody::Case(decision()));
        assert!(after_with(&svc, &silent, open, "Why?").await.is_err());
        assert!(say_with(&svc, &silent, card(&svc), "Hello").await.is_err());
        assert!(silent.asked().is_empty());
    }

    #[tokio::test]
    async fn an_answer_to_an_older_conversation_is_not_written() {
        let (svc, _dir) = service();
        let id = keep(&svc, PracticeBody::Case(talk()));
        let model = Scripted::saying([json!({ "reply": "Hi." })]);
        let vault = svc.require().unwrap();
        *model.meanwhile.lock().unwrap() = Some(Box::new(move || {
            vault
                .update_practice_item(id, Timestamp::now(), |item| {
                    item.case_mut()?.exchange("From the phone", "Yes?", &[], Timestamp::now())
                })
                .unwrap();
        }));
        let error = say_with(&svc, &model, id, "Hello").await.unwrap_err();
        assert_eq!(error.code, codes::CONFLICT);
        let kept = stored(&svc, id);
        let turns = &kept.case().unwrap().turns;
        assert_eq!((turns.len(), turns[0].text.as_str()), (2, "From the phone"));
    }

    #[tokio::test]
    async fn questions_about_a_marked_case_go_to_the_large_model_and_are_capped() {
        let (svc, _dir) = service();
        let id = keep(&svc, PracticeBody::Case(marked()));
        let asked = AFTER_TURNS / 2 + 2;
        let model = Scripted::saying((0..asked).map(|n| json!({ "reply": format!("a{n}") })));
        for n in 0..asked {
            after_with(&svc, &model, id, &format!("q{n}")).await.unwrap();
        }
        let (tier, prompt, within) = model.asked().pop().unwrap();
        assert_eq!((tier, within), (ModelTier::Large, WAITING));
        assert!(prompt.user.contains("Ask about the runway first."));
        let kept = stored(&svc, id);
        let after = &kept.case().unwrap().result.as_ref().unwrap().after;
        assert_eq!(after.len(), AFTER_TURNS);
        assert_eq!((after[0].who, after[0].text.as_str()), (Speaker::Me, "q2"));
        assert_eq!(after.last().unwrap().who, Speaker::Them);

        // Full, so the list is as long afterwards as it was before.
        let model = Scripted::saying([json!({ "reply": "late" })]);
        let vault = svc.require().unwrap();
        *model.meanwhile.lock().unwrap() = Some(Box::new(move || {
            vault
                .update_practice_item(id, Timestamp::now(), |item| {
                    item.case_mut()?.result.as_mut().unwrap().after.rotate_left(2);
                    Ok(())
                })
                .unwrap();
        }));
        let error = after_with(&svc, &model, id, "Why?").await.unwrap_err();
        assert_eq!(error.code, codes::CONFLICT);
    }
}
