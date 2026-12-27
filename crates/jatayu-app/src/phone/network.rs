//! Whether an episode nobody asked for should wait for a network the person
//! doesn't pay for by the byte: what `jatayu_service::host::network` asks a
//! phone.

use futures_util::future::BoxFuture;
use jatayu_phone::PhoneExt;
use jatayu_service::host::network::Network;
use tauri::{AppHandle, Manager};

use super::native::{NATIVE_LIMIT, ask};
use super::sync::Shell;

pub(crate) struct PhoneNetwork(pub(crate) AppHandle);

impl Network for PhoneNetwork {
    fn hold_downloads(&self) -> BoxFuture<'static, bool> {
        let app = self.0.clone();
        Box::pin(async move {
            let allowed = app
                .try_state::<Shell>()
                .is_some_and(|shell| shell.snapshot().download_on_mobile_data);
            // A phone that can't say is not held back: an episode that never
            // comes is worse than one paid for.
            !allowed
                && ask(&app, Some(NATIVE_LIMIT), |app| async move {
                    app.phone().network_metered().await
                })
                .await
                .unwrap_or(false)
        })
    }
}
