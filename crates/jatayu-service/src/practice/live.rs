//! What somebody is waiting for on the screen.

use std::sync::Arc;

use jatayu_core::PracticeItemId;
use jatayu_core::practice::{PracticeGrade, PracticeItem, PracticeTurn};
use serde::{Deserialize, Serialize};

use crate::error::CommandResult;
use crate::service::Service;

/// What a model makes of an answer: a grade for the person to settle, and the
/// one thing that would most improve it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PracticeCheck {
    pub grade: PracticeGrade,
    #[serde(default)]
    pub missing: String,
}

pub async fn check(
    _svc: &Arc<Service>,
    _id: PracticeItemId,
    _place: Option<(usize, usize)>,
    _said: &str,
) -> CommandResult<PracticeCheck> {
    unimplemented!()
}

pub async fn about_card(
    _svc: &Arc<Service>,
    _id: PracticeItemId,
    _said: &str,
    _turns: &[PracticeTurn],
    _text: &str,
) -> CommandResult<String> {
    unimplemented!()
}

pub async fn say(
    _svc: &Arc<Service>,
    _id: PracticeItemId,
    _text: &str,
) -> CommandResult<PracticeItem> {
    unimplemented!()
}

pub async fn after(
    _svc: &Arc<Service>,
    _id: PracticeItemId,
    _text: &str,
) -> CommandResult<PracticeItem> {
    unimplemented!()
}
