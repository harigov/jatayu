//! The background pass.

use std::sync::Arc;

use jatayu_core::Vault;

use crate::service::Service;

pub fn wake(svc: &Service) {
    svc.state.practice_wake.notify_one();
}

pub fn ensure_task(_svc: &Arc<Service>, _vault: &Arc<Vault>) {}
