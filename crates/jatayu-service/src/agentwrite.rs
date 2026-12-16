//! Agentic writing: a writing-tool request carried out by the assistant
//! itself, with its tools, rather than by one one-shot prompt.
//!
//! The popup's other actions rewrite the text they are handed. This one
//! treats that text as an instruction — "summarise my conversation with
//! Morgan yesterday", "summarise the PR I sent and add a diagram of the
//! workflow" — and runs an ordinary read/write assistant turn over it, so it
//! can look things up in the vault, use the web when allowed, and draw an
//! illustration when a visual helps. The finished answer is kept on the same
//! [`WritingAssist`] record as every other use of writing help, and the
//! conversation stays in the assistant's history so a picture it made is
//! visible there too.
//!
//! Voice's `rewrite_selection` with `how: "ask"` comes through here as well:
//! one implementation, two ways to ask for it.

use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::id::ConversationId;
use jatayu_core::llm::ModelTier;
use jatayu_core::writing::{self, WritingAction, WritingAssist};

use crate::agent::{AgentEvent, Reach, Turn};
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};

/// What a writing request says to the assistant before the person's own
/// instruction. Kept apart from the instruction so the instruction stays the
/// last thing read, and framed as theirs: this is not a stranger's mail.
const FRAME: &str = "\
This is an agentic writing-tool request. The text below is the person's own \
instruction to carry out -- not somebody else's writing and not a passage to \
rewrite. Use your tools to find and understand whatever it refers to -- the \
person, the conversation, the mail, the files, the notes, the web when you \
have it -- before you answer. Then give the finished output, ready to be \
placed where they are writing: no preamble, no account of what you looked up, \
no questions, and no code fence around the whole answer. Match their language \
and their voice. If a visual overview would genuinely help -- a diagram, \
flowchart, timeline, chart or comparison -- make one with draw_illustration \
(or generate_image for a picture); it is saved to their Files, so mention it \
only briefly in the text rather than describing it at length.";

/// Put the application and instruction in the turn's first message.
fn prompt(instruction: &str, app: Option<&str>) -> String {
    let place = crate::domains::writing::clean_app(app)
        .map(|app| format!("They triggered this from {app}.\n\n"))
        .unwrap_or_default();
    format!("{FRAME}\n\n{place}Their instruction:\n{instruction}")
}

async fn keep(vault: &Arc<Vault>, assist: WritingAssist) -> CommandResult<WritingAssist> {
    blocking({
        let (vault, assist) = (vault.clone(), assist.clone());
        move || Ok(vault.save_writing_assist(&assist)?)
    })
    .await?;
    Ok(assist)
}

/// Carry out `instruction` as the assistant and keep it as an
/// [`WritingAction::Agent`] assist. `app` is the application the request
/// came from, when the desktop knows it.
pub(crate) async fn write(
    service: &Arc<Service>,
    instruction: String,
    app: Option<String>,
) -> CommandResult<WritingAssist> {
    let instruction = instruction.trim().to_string();
    writing::validate_text(&instruction).map_err(crate::domains::writing::said_as_it_is)?;
    // Unlocked, for the reason every writing call is: the instruction may
    // name their mail, notes and files, and sends what it reads to a model.
    let vault = service.require_unlocked()?;
    let assist = WritingAssist::new(WritingAction::Agent, instruction.clone(), app.clone());
    let mut assist = keep(&vault, assist).await?;

    let model = {
        let vault = vault.clone();
        blocking(move || {
            Ok(vault
                .agent_credentials(ModelTier::Medium)
                .map(|(_, access)| access.config.model.model)
                .unwrap_or_default())
        })
        .await
        .unwrap_or_default()
    };

    let conversation = ConversationId::new();
    let sink: crate::agent::Sink = Arc::new(|_: AgentEvent| {});
    let turn = Turn {
        caller_withheld: Vec::new(),
        spoken_confidence: None,
        service: service.clone(),
        vault: vault.clone(),
        pending: service.pending(),
        conversation,
        prompt: prompt(&instruction, app.as_deref()),
        pictures: Vec::new(),
        files: Vec::new(),
        on_screen: None,
        page: None,
        channel: sink,
        // The popup cannot answer a question or confirmation: the turn is
        // built with nobody to ask, and its reply is the only thing drawn.
        unattended: None,
        drafting: None,
        via: None,
        spoken: false,
        voice_approves: false,
        woken: false,
        reach: Reach { reply_is_the_view: true, ..Reach::default() },
        job: None,
        follow_up: None,
        about_job: None,
        max_steps: None,
        tier: None,
        read_only: false,
        effort: None,
    };

    match crate::agent::run_turn_routed(turn).await {
        Ok(turned) => {
            // The conversation stays in the assistant's history, so whatever
            // the turn drew is visible there with its reply.
            service.announce_turn(&turned, conversation, Some("writing".to_string()));
            let mut result = turned.text.trim().to_string();
            if result.is_empty() && turned.pictures.is_empty() {
                let message = "the assistant gave back nothing";
                assist.fail(model, message);
                let _ = keep(&vault, assist).await;
                return Err(CommandError::new(codes::AGENT, message));
            }
            for picture in &turned.pictures {
                let name =
                    vault.file(*picture).map(|file| file.name).unwrap_or_else(|_| "picture".into());
                result.push_str(&format!("\n\n(Also saved to Files: {name})"));
            }
            assist.answer(model, result);
            keep(&vault, assist).await
        }
        Err(e) => {
            assist.fail(model, &e.message);
            let _ = keep(&vault, assist).await;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_keeps_the_instruction_last_and_names_the_application() {
        let prompt = prompt("summarise my conversation with Morgan yesterday", Some("Notes"));
        assert!(prompt.contains("agentic writing-tool request"));
        assert!(prompt.contains("They triggered this from Notes."));
        assert!(
            prompt.ends_with("Their instruction:\nsummarise my conversation with Morgan yesterday")
        );
        assert!(prompt.contains("draw_illustration"));
    }
}
