//! Asking whichever decision model Settings names a question: one on this
//! computer (`jatayu-models`), or a provider's
//! ([`jatayu_service_engines::decision`], whose module doc says what a
//! decision model is).

use crate::error::{CommandError, CommandResult, codes};
use jatayu_core::llm::DecisionAccess;

pub use jatayu_service_engines::decision::*;

/// Ask `access`'s model which of `options` fits `content`.
pub async fn choose(
    access: &DecisionAccess,
    content: &Content,
    instructions: &str,
    options: &[ChoiceOption],
) -> CommandResult<Choice> {
    if !access.config.is_local() {
        return jatayu_service_engines::decision::choose(access, content, instructions, options)
            .await;
    }
    let model = access.config.local_model().ok_or_else(|| {
        CommandError::new(codes::INVALID, "that is not a model this build can run")
    })?;
    crate::local::decide::choose(model, content, instructions, options).await
}
