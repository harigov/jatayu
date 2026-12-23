//! The pass over meetings already recorded: working out how the owner spoke in
//! those that have no figures, or old ones. See
//! `Vault::project_past_meetings`.

use std::sync::Arc;

use jatayu_core::Vault;

use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};

/// How many meetings are looked at between looks at whether the vault is
/// still open.
const BITE: usize = 50;

/// Start the pass, once for each time `vault` is opened, on a task of its own
/// so that nothing waits for it. Called from the scheduler's tick.
pub(crate) fn sweep(service: &Arc<Service>, vault: &Arc<Vault>) {
    if !vault.supports_meetings() || !vault.supports_observations() {
        return;
    }
    if !service.state.sched.past_meetings_due(vault) {
        return;
    }
    let (service, vault) = (service.clone(), vault.clone());
    tokio::spawn(async move { run(&service, &vault).await });
}

async fn run(service: &Arc<Service>, vault: &Arc<Vault>) {
    let (mut done, mut after) = (0, None);
    loop {
        let open = service.get().is_some_and(|now| Arc::ptr_eq(&now, vault))
            && vault.is_unlocked()
            && vault.is_writable();
        if !open {
            // Carried on the next time it is open.
            service.state.sched.forget_past_meetings();
            break;
        }
        let bite = vault.clone();
        match blocking(move || Ok(bite.project_past_meetings(after, BITE)?)).await {
            Ok(past) => {
                done += past.done;
                after = past.next;
                if after.is_none() {
                    break;
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "could not work out past meetings");
                break;
            }
        }
    }
    if done > 0 {
        tracing::info!(meetings = done, "worked out past meetings");
        service.events().changed(Change::new(Kind::Observation, Op::Updated));
    }
}
