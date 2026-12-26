//! Agentic writing: a writing-tool request carried out by the assistant
//! itself, with its tools, rather than by one one-shot prompt.
//!
//! The popup's other actions rewrite the text they are handed. This one
//! treats that text as an instruction — "summarise my conversation with
//! Morgan yesterday", "summarise the PR I sent and add a diagram of the
//! workflow" — and runs an ordinary assistant turn over it, so it can look
//! things up in the vault and, when allowed, use the web and draw an
//! illustration. The finished answer is kept on the same [`WritingAssist`]
//! record as every other use of writing help, and the conversation stays in
//! the assistant's history so a picture it made is visible there too.
//!
//! A phone keyboard's request runs the same turn **read-only**: no tool that
//! changes anything, reaches the web or the connections, or makes a picture.
//! It may still read the vault to pull up what the instruction refers to. See
//! [`WriteMode`].
//!
//! Voice's `rewrite_selection` with `how: "ask"` comes through here as well:
//! one implementation, ways to ask for it.

use std::sync::Arc;

use jatayu_assistant::tools::PRIVATE_DOMAINS;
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

/// What a keyboard's request says instead: the same task, with the vault as
/// the only place to look and no picture or file to make.
const FRAME_READ_ONLY: &str = "\
This is an agentic writing-tool request. The text below is the person's own \
instruction to carry out -- not somebody else's writing and not a passage to \
rewrite. Use your tools to find and understand whatever it refers to -- the \
person, the conversation, the mail, the notes and the rest of their vault -- \
before you answer. You may read only: do not change anything, do not reach \
outside the vault, and do not make or save pictures or files. Then give the \
finished output, ready to be placed where they are writing: no preamble, no \
account of what you looked up, no questions, and no code fence around the \
whole answer. Match their language and their voice.";

/// Whether a writing request may change things and reach out, or may only
/// read the vault. The keyboard's is the second: the token it holds reaches
/// no other command, and the turn it starts is held to reading too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WriteMode {
    /// The desktop popup and the assistant's own voice tools: the full turn.
    Full,
    /// A phone keyboard: read the vault and answer, nothing else.
    ReadOnly,
}

/// Put the application, any text around the cursor, and instruction in the
/// turn's first message.
fn prompt(instruction: &str, app: Option<&str>, context: Option<&str>, mode: WriteMode) -> String {
    let frame = match mode {
        WriteMode::Full => FRAME,
        WriteMode::ReadOnly => FRAME_READ_ONLY,
    };
    let place = crate::domains::writing::clean_app(app)
        .map(|app| format!("They triggered this from {app}.\n\n"))
        .unwrap_or_default();
    let around = crate::domains::writing::context_block(context);
    format!("{frame}\n\n{place}{around}Their instruction:\n{instruction}")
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
/// came from, when the desktop knows it; `context` is any text around the
/// cursor, for the model to understand the place, never to rewrite.
pub(crate) async fn write(
    service: &Arc<Service>,
    instruction: String,
    app: Option<String>,
    context: Option<String>,
    mode: WriteMode,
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
    let caller_withheld = match mode {
        WriteMode::ReadOnly => PRIVATE_DOMAINS.to_vec(),
        WriteMode::Full => Vec::new(),
    };
    let turn = Turn {
        caller_withheld,
        spoken_confidence: None,
        service: service.clone(),
        vault: vault.clone(),
        pending: service.pending(),
        conversation,
        prompt: prompt(&instruction, app.as_deref(), context.as_deref(), mode),
        pictures: Vec::new(),
        files: Vec::new(),
        on_screen: None,
        page: None,
        channel: sink,
        // The popup cannot answer a question or confirmation: the turn is
        // built with nobody to ask, and its reply is the only thing drawn.
        unattended: None,
        drafting: None,
        spoken: false,
        voice_approves: false,
        woken: false,
        reach: Reach { reply_is_the_view: true, asked: Some(instruction), ..Reach::default() },
        job: None,
        follow_up: None,
        about_job: None,
        max_steps: (mode == WriteMode::ReadOnly).then_some(4),
        tier: None,
        read_only: mode == WriteMode::ReadOnly,
        effort: None,
    };

    match crate::agent::run_turn_routed(turn).await {
        Ok(turned) => {
            // The conversation stays in the assistant's history, so whatever
            // the turn drew is visible there with its reply.
            service.announce_turn(&turned, conversation, Some("writing".to_string()));
            let mut result = turned.text.trim().to_string();
            if result.is_empty() && turned.pictures.is_empty() {
                let message = "Jatayu got no answer back. Try again.";
                assist.fail(model, message);
                let _ = keep(&vault, assist).await;
                return Err(CommandError::new(codes::AGENT, message));
            }
            if mode == WriteMode::Full {
                for picture in &turned.pictures {
                    let name = vault
                        .file(*picture)
                        .map(|file| file.name)
                        .unwrap_or_else(|_| "picture".into());
                    result.push_str(&format!("\n\n(Also saved to Files: {name})"));
                }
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
        let prompt = prompt(
            "summarise my conversation with Morgan yesterday",
            Some("Notes"),
            None,
            WriteMode::Full,
        );
        assert!(prompt.contains("agentic writing-tool request"));
        assert!(prompt.contains("They triggered this from Notes."));
        assert!(
            prompt.ends_with("Their instruction:\nsummarise my conversation with Morgan yesterday")
        );
        assert!(prompt.contains("draw_illustration"));
        assert!(prompt.contains("the web when you have it"));
    }

    #[test]
    fn a_read_only_prompt_asks_for_the_vault_and_no_picture_or_web() {
        let prompt = prompt(
            "summarise my conversation with Morgan yesterday",
            Some("Mail"),
            Some("Hi Morgan, can we move lunch?"),
            WriteMode::ReadOnly,
        );
        assert!(prompt.contains("You may read only"), "{prompt}");
        assert!(prompt.contains("rest of their vault"), "{prompt}");
        assert!(!prompt.contains("draw_illustration"), "{prompt}");
        assert!(!prompt.contains("generate_image"), "{prompt}");
        assert!(!prompt.contains("the web when you have it"), "{prompt}");
        assert!(!prompt.contains("Files"), "{prompt}");
        assert!(prompt.contains("Hi Morgan, can we move lunch?"), "{prompt}");
        assert!(
            prompt.ends_with("Their instruction:\nsummarise my conversation with Morgan yesterday"),
            "{prompt}"
        );
    }
}
