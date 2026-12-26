//! What has been learned about this person, as a prompt carries it. See
//! [`jatayu_core::learning`].

use jatayu_core::Vault;
use jatayu_core::learning::Learnable;

/// The learned sections of `prompts`, to go after a prompt's own rules and
/// outside any fence around other people's words, each under the name of what
/// it is for when there is more than one. `None` when none has anything, so
/// that the prompt stays byte for byte what it was.
pub fn sections(vault: &Vault, prompts: &[Learnable]) -> Option<String> {
    let found: Vec<(Learnable, String)> = prompts
        .iter()
        .filter_map(|&p| vault.learned_section(p).render(false).map(|text| (p, text)))
        .collect();
    let many = found.len() > 1;
    let blocks: Vec<String> = found
        .into_iter()
        .map(|(p, text)| if many { format!("# {}\n\n{text}", p.spec().name) } else { text })
        .collect();
    (!blocks.is_empty()).then(|| blocks.join("\n\n"))
}
