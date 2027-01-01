//! A question with a fixed set of answers, and the answer: what every decision
//! model is asked and gives, whether it runs on this computer or at a provider.

use serde_json::{Map, Value};

/// One of the answers a choice question offers.
#[derive(Debug, Clone)]
pub struct ChoiceOption {
    /// What it is called -- the answer the model gives back.
    pub name: String,
    /// When it applies, in the asker's words. Empty is fine: the model then
    /// goes by the name alone.
    pub description: String,
}

/// The model's answer: one of the options' names, and how sure it was if
/// it said.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub name: String,
    /// The model's own measure of how sure it is. Not one scale: a provider's
    /// reads like a probability, a model on this computer's is one minus the
    /// answers' normalised entropy, which is far stricter.
    pub confidence: Option<f64>,
    /// The probability it gave the answer it chose, which is one scale
    /// everywhere -- what a threshold is held against. A provider that gives
    /// no probabilities leaves its confidence here.
    pub probability: Option<f64>,
}

/// What the content is, twice: as fields, for TypeSafe's `state` (which takes
/// an object and is documented to do better with one), and as text, for
/// OpenAI's `input`.
pub struct Content {
    pub fields: Map<String, Value>,
    pub text: String,
}
