//! Ctrl-C only: there is no `SIGTERM` to send.

pub(super) async fn stop_requested() {
    tokio::signal::ctrl_c().await.ok();
}
