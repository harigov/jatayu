//! A question with a fixed set of answers.

use crate::Shared;
use crate::pick::{self, answered_by};
use crate::refuse::{Answer, Refused};
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Json, Response};
use jatayu_core::llm::LocalDecisionModel;
use jatayu_models::decision::ChoiceOption;
use jatayu_models::local::decide;
use jatayu_models::remote::wire;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const MAX_QUESTIONS: usize = 16;

#[derive(Deserialize)]
pub(crate) struct Ask {
    #[serde(default)]
    model: Option<String>,
    /// What the questions are about: text, or anything else, which is read as JSON.
    #[serde(default)]
    input: Value,
    questions: Vec<Question>,
    #[serde(default)]
    jatayu: wire::Decide,
}

#[derive(Deserialize)]
struct Question {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    instructions: String,
    #[serde(default)]
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Choice {
    Name(String),
    Described {
        value: String,
        #[serde(default)]
        description: Option<String>,
    },
}

impl Question {
    /// Its choices, each with a name of its own.
    fn options(&self) -> Answer<Vec<ChoiceOption>> {
        if self.kind.as_deref().is_some_and(|kind| kind != "choice") {
            return Err(Refused::invalid(
                "questions",
                "Only questions of type “choice” are answered.",
            ));
        }
        let options: Vec<ChoiceOption> = self
            .choices
            .iter()
            .map(|choice| match choice {
                Choice::Name(name) => (name.trim(), None),
                Choice::Described { value, description } => (value.trim(), description.as_deref()),
            })
            .map(|(name, description)| ChoiceOption {
                name: name.into(),
                description: description.unwrap_or("").trim().into(),
            })
            .collect();
        let named = |o: &ChoiceOption| !o.name.is_empty();
        let once =
            (1..options.len()).all(|i| options[..i].iter().all(|o| o.name != options[i].name));
        if options.len() < 2 || options.len() > decide::MAX_OPTIONS {
            return Err(Refused::invalid(
                "questions",
                format!("A question has between 2 and {} choices.", decide::MAX_OPTIONS),
            ));
        }
        if !options.iter().all(named) || !once {
            return Err(Refused::invalid("questions", "Each choice needs a value of its own."));
        }
        Ok(options)
    }
}

pub(crate) async fn decide(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    ask: Result<Json<Ask>, JsonRejection>,
) -> Answer<Response> {
    let _place = shared.lines.choose.join()?;
    let Json(ask) = ask.map_err(|e| Refused::invalid("questions", e.body_text()))?;
    if ask.questions.is_empty() || ask.questions.len() > MAX_QUESTIONS {
        return Err(Refused::invalid(
            "questions",
            format!("Between 1 and {MAX_QUESTIONS} questions can be asked at once."),
        ));
    }
    let asked: Vec<(&Question, Vec<ChoiceOption>)> =
        ask.questions.iter().map(|q| Ok((q, q.options()?))).collect::<Answer<_>>()?;
    let state = match &ask.input {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let model = pick::pick::<LocalDecisionModel>(
        ask.model.as_deref(),
        pick::is_exact(&headers),
        None,
        &shared.defaults().await,
    )?;
    let mut answers = Vec::with_capacity(asked.len());
    for (question, options) in &asked {
        let weighing = decide::weigh(model, &state, &question.instructions, options);
        let likely = match ask.jatayu.interactive {
            true => decide::interactive(weighing).await?,
            false => weighing.await?,
        };
        let best = decide::choice_of(options, &likely)?;
        let each = options.iter().zip(&likely);
        answers.push(json!({
            "type": "choice",
            "name": question.name,
            "choice": best.name,
            "confidence": best.confidence,
            "probabilities": each
                .map(|(o, p)| json!({ "value": o.name, "probability": p }))
                .collect::<Vec<_>>(),
        }));
    }
    let body = json!({ "object": "decision", "model": model.id(), "answers": answers });
    Ok((answered_by(model), Json(body)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(choices: Value) -> Option<Vec<(String, String)>> {
        let question = json!({ "type": "choice", "name": "q", "choices": choices });
        let question: Question = serde_json::from_value(question).unwrap();
        let options = question.options().ok()?;
        Some(options.into_iter().map(|o| (o.name, o.description)).collect())
    }

    #[test]
    fn choices_are_names_or_names_with_what_they_mean() {
        let said = options(json!(["now", { "value": " later ", "description": "Not today." }]));
        let pair = |name: &str, description: &str| (name.to_string(), description.to_string());
        assert_eq!(said, Some(vec![pair("now", ""), pair("later", "Not today.")]));
    }

    #[test]
    fn a_question_that_has_no_answer_is_refused() {
        for choices in [json!([]), json!(["only"]), json!(["a", "a"]), json!(["a", " "])] {
            assert_eq!(options(choices.clone()), None, "{choices}");
        }
    }
}
