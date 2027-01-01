//! Real verification of the decision models that run on this computer: the
//! actual GGUF files, downloaded through the catalogue the app uses, run
//! through llama.cpp -- not a mock.
//!
//! `#[ignore]`, and gated a second time by `JATAYU_TEST_DECISIONS=1`, for
//! the same reason as `speech_real.rs`: the first run downloads one to
//! three models of one to four gigabytes each into the real
//! [`files::models_dir`], and then runs them. Both have to be asked for.
//!
//! `JATAYU_TEST_DECISION_MODELS` picks which (`d3Lite,d3Nano`; all three
//! by default).
//!
//! `JATAYU_TEST_DECISION_EVAL` may name a JSON Lines file of labelled
//! messages to score each model on -- one object a line, with `category`
//! (one of the starting categories), `from`, `to` (`to`, `cc` or
//! `neither`), `subject`, `body` and `known` (whether you have written to the
//! sender). Nothing in this repository; the scores are printed, not checked.

#![cfg(feature = "decisions")]

use jatayu_core::llm::LocalDecisionModel;
use jatayu_service::decision::Content;
use jatayu_service::local::decide::{self, run::Weighed, samples};
use jatayu_service::local::files;
use std::io::Write;
use std::time::{Duration, Instant};

fn enabled() -> bool {
    std::env::var("JATAYU_TEST_DECISIONS").as_deref() == Ok("1")
}

fn models() -> Vec<LocalDecisionModel> {
    match std::env::var("JATAYU_TEST_DECISION_MODELS") {
        Ok(list) => list
            .split(',')
            .map(|id| {
                LocalDecisionModel::from_id(id).unwrap_or_else(|| panic!("{id} is not a model"))
            })
            .collect(),
        Err(_) => LocalDecisionModel::ALL.to_vec(),
    }
}

async fn ensure_installed(model: LocalDecisionModel) {
    let id = model.id();
    if files::decision_installed(model) {
        return;
    }
    files::start_download(id).unwrap_or_else(|e| panic!("{id}: {e}"));
    let deadline = Instant::now() + Duration::from_secs(60 * 60);
    loop {
        let status = files::status(id).unwrap_or_else(|| panic!("{id} is not in the catalogue"));
        if status.installed {
            return;
        }
        if let Some(e) = status.error {
            panic!("{id} did not download: {e}");
        }
        assert!(Instant::now() < deadline, "{id} took over an hour to download");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn content(text: String) -> Content {
    Content { fields: Default::default(), text }
}

/// Every model sorts the five sample messages, one a category, and says how
/// long it took.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "downloads gigabytes of models; set JATAYU_TEST_DECISIONS=1"]
async fn each_model_sorts_the_sample_mail() {
    if !enabled() {
        eprintln!("JATAYU_TEST_DECISIONS is not 1; skipping");
        return;
    }
    let options = samples::categories();
    for model in models() {
        ensure_installed(model).await;
        let bench = decide::benchmark(model, samples::timing()).await.unwrap();
        eprintln!(
            "{}: loaded in {:?} ms, {} ms a message, on {}",
            model.name(),
            bench.load_ms,
            bench.ms_per_message,
            bench.gpu.as_deref().unwrap_or("the processor")
        );
        let mut right = 0;
        for (want, text) in samples::labelled() {
            let choice = decide::choose(model, &content(text), samples::INSTRUCTIONS, &options)
                .await
                .unwrap();
            eprintln!("  {want:>13} -> {} ({:.2})", choice.name, choice.confidence.unwrap_or(0.0));
            assert!(options.iter().any(|o| o.name == choice.name), "{} is no option", choice.name);
            right += usize::from(choice.name == want);
        }
        assert!(right >= 5, "{} sorted only {right} of 6 sample messages right", model.name());
    }
}

/// A prompt too long for the room left on a graphics card is still
/// answered -- on the processor, from a copy loaded for it -- and the model
/// goes back to the card for the next. About 2,300 tokens of categories
/// described at length: more than d3-nano had room to read beside itself on
/// an 8 GB card with a desktop on it. On a computer without a card, or with
/// a large one, both are simply answered where the model is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "downloads gigabytes of models; set JATAYU_TEST_DECISIONS=1"]
async fn a_prompt_too_long_for_the_card_is_still_answered() {
    if !enabled() {
        eprintln!("JATAYU_TEST_DECISIONS is not 1; skipping");
        return;
    }
    let mut options = samples::categories();
    for o in &mut options {
        o.description = format!(
            "{} {}",
            o.description,
            "Mail like this, from anyone at all, about anything of the kind, goes here. "
                .repeat(25)
        );
    }
    let (want, text) = samples::labelled().remove(0);
    for model in models() {
        ensure_installed(model).await;
        let started = Instant::now();
        let choice = decide::choose(model, &content(text.clone()), samples::INSTRUCTIONS, &options)
            .await
            .unwrap();
        eprintln!("{}: a long prompt took {:?}", model.name(), started.elapsed());
        assert!(options.iter().any(|o| o.name == choice.name), "{} is no option", choice.name);
        assert_eq!(choice.name, want, "{}", model.name());
        let bench = decide::benchmark(model, samples::timing()).await.unwrap();
        eprintln!(
            "{}: then {} ms a message, on {}",
            model.name(),
            bench.ms_per_message,
            bench.gpu.as_deref().unwrap_or("the processor")
        );
    }
}

/// Scores each model on `JATAYU_TEST_DECISION_EVAL`'s messages, if given:
/// accuracy, where it went wrong, and time a message.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "downloads gigabytes of models; set JATAYU_TEST_DECISIONS=1"]
async fn each_model_is_scored_on_an_evaluation_set() {
    if !enabled() {
        eprintln!("JATAYU_TEST_DECISIONS is not 1; skipping");
        return;
    }
    let Ok(path) = std::env::var("JATAYU_TEST_DECISION_EVAL") else {
        eprintln!("JATAYU_TEST_DECISION_EVAL is not set; skipping");
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let set: Vec<(String, String)> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            let message = samples::message(
                &s("from"),
                &s("to"),
                &s("subject"),
                &s("body"),
                v["known"].as_bool().unwrap_or(false),
            );
            (s("category"), message)
        })
        .collect();
    let options = samples::categories();
    for model in models() {
        ensure_installed(model).await;
        decide::benchmark(model, samples::timing()).await.unwrap();
        let started = Instant::now();
        let mut right = 0;
        let mut wrong = Vec::new();
        for (want, message) in &set {
            let choice =
                decide::choose(model, &content(message.clone()), samples::INSTRUCTIONS, &options)
                    .await
                    .unwrap();
            if &choice.name == want {
                right += 1;
            } else {
                let subject = message.lines().nth(2).unwrap_or_default().to_string();
                wrong.push(format!("{want} -> {} ({subject})", choice.name));
            }
        }
        let ms = started.elapsed().as_millis() / set.len().max(1) as u128;
        eprintln!(
            "{}: {right}/{} right ({:.0}%), {ms} ms a message",
            model.name(),
            set.len(),
            100.0 * right as f64 / set.len().max(1) as f64
        );
        for w in wrong {
            eprintln!("    {w}");
        }
    }
}

/// Each option's probability for the samples, and for the JSON Lines
/// set this file reads when `JATAYU_TEST_DECISION_EVAL` names one, from the GGUF `JATAYU_TEST_DECISION_GGUF` names. Each
/// question goes as a JSON line to `JATAYU_TEST_DECISION_OUT`: the
/// category it belongs in, the state, the options, the prompt's
/// tokens as read (`first`, then `rest`) and the probabilities. With
/// `JATAYU_TEST_DECISION_WHOLE=1`, a model that reads its state first
/// is asked a second time as one batch, for what that changes.
/// `#[ignore]`, and does nothing without the file.
#[test]
#[ignore = "needs a GGUF of your own; set JATAYU_TEST_DECISION_GGUF"]
fn probabilities_of_a_gguf_named_by_env() {
    let Ok(path) = std::env::var("JATAYU_TEST_DECISION_GGUF") else { return };
    let out = std::env::var("JATAYU_TEST_DECISION_OUT")
        .expect("JATAYU_TEST_DECISION_OUT names where the answers go");
    let mut model = decide::run::Opened::open(path.into()).expect("the GGUF opens");
    let both = std::env::var("JATAYU_TEST_DECISION_WHOLE").as_deref() == Ok("1");
    let mut asked: Vec<(String, bool, String)> = samples::labelled()
        .into_iter()
        .map(|(category, message)| (category.to_string(), false, message))
        .collect();
    if let Ok(eval) = std::env::var("JATAYU_TEST_DECISION_EVAL") {
        let set = std::fs::read_to_string(eval).expect("the eval set reads");
        for line in set.lines().filter(|l| !l.trim().is_empty()) {
            let v: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            let known = v["known"].as_bool().unwrap_or(false);
            let message = samples::message(&s("from"), &s("to"), &s("subject"), &s("body"), known);
            let ambiguous = v["ambiguous"].as_bool().unwrap_or(false);
            asked.push((s("category"), ambiguous, message));
        }
    }
    let options = samples::categories();
    let names: Vec<&str> = options.iter().map(|o| o.name.as_str()).collect();
    let best = |probs: &[f64]| {
        let i = probs.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        names[i]
    };
    let mut file = std::fs::File::create(out).expect("the output file");
    let (mut right, mut clear, mut ms, mut gpu) = (0, 0, 0u128, true);
    for (category, ambiguous, state) in &asked {
        let instructions = samples::INSTRUCTIONS;
        let Weighed { first, rest, probs, whole, took, on_gpu } =
            model.weigh(instructions, state, &options, both).unwrap();
        ms += took.as_millis();
        gpu &= on_gpu;
        if !ambiguous {
            clear += 1;
            right += usize::from(best(&probs) == category);
        }
        let line = serde_json::json!({
            "category": category,
            "ambiguous": ambiguous,
            "state": state,
            "instructions": instructions,
            "options": options.iter().map(|o| serde_json::json!({
                "name": o.name, "description": o.description,
            })).collect::<Vec<_>>(),
            "first": first,
            "rest": rest,
            "probs": probs,
            "whole": whole,
            "ms": took.as_millis() as u64,
        });
        writeln!(file, "{line}").unwrap();
    }
    eprintln!(
        "{right} of {clear} clear-cut messages right, {} ms a message, on {}",
        ms / asked.len() as u128,
        model.gpu().filter(|_| gpu).unwrap_or("the processor")
    );
}
