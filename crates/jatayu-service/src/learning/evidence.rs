//! What a pass reads that nothing has kept yet. Most cases are kept by the
//! vault as they happen; these are the ones that have to be looked for.

use std::collections::HashSet;
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::learning::Learnable;
use jiff::Timestamp;

use crate::error::CommandResult;
use crate::service::{Service, blocking};

/// Keep what is to be read out of the vault for `prompt`: the replies sent
/// since last time, or, before a first pass, the suggestions answered before
/// any case was kept.
pub(super) async fn gather(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    prompt: Learnable,
) -> CommandResult<()> {
    let (service, vault) = (service.clone(), vault.clone());
    let now = service.now();
    blocking(move || {
        match prompt {
            Learnable::MailReplies => {
                let (accounts, _) = crate::mail::voicelearn::readers(&vault)?;
                crate::mail::voicelearn::keep_cases(&service, &vault, &accounts, now)?;
                vault.forget_cases_of_gone_mail()?;
            }
            // A week's first draft is kept as it is written, and there is no
            // older one to be had.
            Learnable::WeekPlan => {}
            _ => {
                if vault.learned(prompt)?.last_pass.is_none() {
                    // An answer given since is a case already, dated by when it
                    // was given.
                    let have: HashSet<Timestamp> =
                        vault.learning_cases(prompt, None)?.iter().map(|c| c.at).collect();
                    let so_far = vault.cases_so_far(prompt)?;
                    for case in so_far.into_iter().filter(|c| !have.contains(&c.at)) {
                        vault.keep_case(case)?;
                    }
                }
            }
        }
        Ok(())
    })
    .await
}
