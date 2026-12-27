//! What the network this host is on costs. Only a phone knows: its mobile
//! data is metered, and what Jatayu fetches by its own choice waits for a
//! network that isn't. The phone shell hands in the means at start; no other
//! host has one, and holds nothing back.

use std::sync::{Arc, RwLock};

use futures::future::BoxFuture;

/// See the module doc.
pub trait Network: Send + Sync + 'static {
    /// Whether what nobody asked for should wait, for now.
    fn hold_downloads(&self) -> BoxFuture<'static, bool>;
}

static NETWORK: RwLock<Option<Arc<dyn Network>>> = RwLock::new(None);

/// Hand in the host's network. The phone shell's `setup`.
pub fn set_network(network: Arc<dyn Network>) {
    *NETWORK.write().unwrap_or_else(|e| e.into_inner()) = Some(network);
}

/// [`Network::hold_downloads`], and `false` where no host said.
pub async fn hold_downloads() -> bool {
    let network = NETWORK.read().unwrap_or_else(|e| e.into_inner()).clone();
    match network {
        Some(network) => network.hold_downloads().await,
        None => false,
    }
}
