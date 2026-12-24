//! GNOME on Wayland: words shown in the field that has the keyboard, and then
//! put in it, by our own extension (`extensions/gnome`), which serves
//! `app.jatayu.Typing` on the Shell's connection to the session bus.
//!
//! Without the extension, or with one from before it did, nobody answers.

use std::time::Duration;

use tokio::sync::OnceCell;

use super::Put;

const BUS: &str = "org.gnome.Shell";
const PATH: &str = "/app/jatayu/Typing";
const INTERFACE: &str = "app.jatayu.Typing";

/// The Shell answers at once unless it is busy, and the words are worth
/// waiting a moment for.
const TIMEOUT: Duration = Duration::from_secs(2);

async fn proxy() -> zbus::Result<&'static zbus::Proxy<'static>> {
    static PROXY: OnceCell<zbus::Proxy<'static>> = OnceCell::const_new();
    PROXY
        .get_or_try_init(|| async {
            let connection = zbus::Connection::session().await?;
            zbus::Proxy::new(&connection, BUS, PATH, INTERFACE).await
        })
        .await
}

/// Why a call came to nothing.
enum Unanswered {
    /// Nobody is there, or it would not.
    Refused,
    /// No answer in time. It may still be done.
    Late,
}

async fn call<B, R>(method: &'static str, body: &B) -> Result<R, Unanswered>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: serde::de::DeserializeOwned + zbus::zvariant::Type,
{
    let asked = async { proxy().await?.call::<_, _, R>(method, body).await };
    match tokio::time::timeout(TIMEOUT, asked).await {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(e)) => {
            tracing::debug!(error = %e, method, "GNOME Shell does not show what is dictated");
            Err(Unanswered::Refused)
        }
        Err(_) => {
            tracing::info!(method, "GNOME Shell is too busy to show what is dictated");
            Err(Unanswered::Late)
        }
    }
}

/// Show `text` in the field, in place of what was shown: whether there is one
/// it can be shown in, or `None` when there is nobody to ask.
pub async fn compose(text: &str) -> Option<bool> {
    let token = crate::screentime::gnome_token()?;
    match call("Compose", &(token, text)).await {
        Ok(shown) => Some(shown),
        // The next words may find it less busy.
        Err(Unanswered::Late) => Some(true),
        Err(Unanswered::Refused) => None,
    }
}

/// Put `text` in the field, in place of what was shown.
pub async fn commit(text: &str) -> Put {
    let Some(token) = crate::screentime::gnome_token() else { return Put::Refused };
    match call("Commit", &(token, text)).await {
        Ok(true) => Put::Typed,
        Ok(false) | Err(Unanswered::Refused) => Put::Refused,
        Err(Unanswered::Late) => Put::Unknown,
    }
}

/// Take away what was shown.
pub async fn cancel() {
    if let Some(token) = crate::screentime::gnome_token() {
        let _: Result<(), _> = call("Cancel", &(token,)).await;
    }
}
