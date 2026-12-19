//! The Screener's tables: its one sealed record and the clear ids of the
//! threads it holds.

use std::collections::HashSet;

use jatayu_core::error::Result;
use jatayu_core::id::{AccountId, MailboxId, ThreadId};
use jatayu_core::mail::{Screener, ScreenerHeld};

use crate::conn::{Sql, SqlExt, Value};
use jatayu_core::store::mail::screener_aad;
use crate::{SqlStore, from_us, placeholders, to_us, vals};

/// See [`jatayu_core::store::mail::MailStore::screener`].
pub(super) fn screener(store: &SqlStore) -> Result<Screener> {
    let sealed = store.read().sealed("SELECT data FROM mail_screener WHERE id = 1", &[])?;
    match sealed {
        Some(sealed) => store.unseal(&screener_aad(), &sealed),
        None => Ok(Screener::default()),
    }
}

/// See [`jatayu_core::store::mail::MailStore::put_screener`].
pub(super) fn put_screener(store: &SqlStore, screener: &Screener) -> Result<()> {
    let data = store.seal(&screener_aad(), screener)?;
    store.write().execute(
        "INSERT INTO mail_screener (id, data) VALUES (1, ?1)
         ON CONFLICT (id) DO UPDATE SET data = ?1",
        &vals![data],
    )?;
    Ok(())
}

/// See [`jatayu_core::store::mail::MailStore::hold_screener_thread`].
///
/// The hide marker is the same one [`super::write::hide_thread_from_mailbox`]
/// writes: the thread leaves `mailbox`'s own list and a later flag change's
/// recompute cannot bring it back, while `message_mailboxes` stays untouched
/// so every other mail app still sees it where the server has it.
pub(super) fn hold_screener_thread(
    store: &SqlStore,
    thread: ThreadId,
    account: AccountId,
    mailbox: MailboxId,
    held: jiff::Timestamp,
) -> Result<()> {
    let mut conn = store.write();
    let mut tx = conn.begin()?;
    tx.execute(
        "INSERT INTO screener_held (thread_id, account_id, held_us) VALUES (?1, ?2, ?3)
         ON CONFLICT (thread_id) DO NOTHING",
        &vals![thread.to_string(), account.to_string(), to_us(held)],
    )?;
    tx.execute(
        "INSERT INTO hidden_thread_mailboxes (thread_id, mailbox_id) VALUES (?1, ?2)
         ON CONFLICT (thread_id, mailbox_id) DO NOTHING",
        &vals![thread.to_string(), mailbox.to_string()],
    )?;
    tx.execute(
        "DELETE FROM thread_mailboxes WHERE thread_id = ?1 AND mailbox_id = ?2",
        &vals![thread.to_string(), mailbox.to_string()],
    )?;
    tx.commit()
}

/// See [`jatayu_core::store::mail::MailStore::release_screener_thread`].
pub(super) fn release_screener_thread(
    store: &SqlStore,
    thread: ThreadId,
) -> Result<Option<AccountId>> {
    let mut conn = store.write();
    let mut tx = conn.begin()?;
    let account = tx
        .query_opt(
            "SELECT account_id FROM screener_held WHERE thread_id = ?1",
            &vals![thread.to_string()],
        )?
        .map(|row| {
            row.text(0)?
                .parse::<AccountId>()
                .map_err(|e: <AccountId as std::str::FromStr>::Err| {
                    jatayu_core::error::Error::Invalid(format!("bad account id in screener_held: {e}"))
                })
        })
        .transpose()?;
    tx.execute("DELETE FROM screener_held WHERE thread_id = ?1", &vals![thread.to_string()])?;
    tx.commit()?;
    Ok(account)
}

/// See [`jatayu_core::store::mail::MailStore::screener_held`].
pub(super) fn screener_held(
    store: &SqlStore,
    account: Option<AccountId>,
) -> Result<Vec<ScreenerHeld>> {
    let mut conn = store.read();
    let rows = match account {
        Some(account) => conn.query(
            "SELECT thread_id, account_id, held_us FROM screener_held WHERE account_id = ?1 \
             ORDER BY held_us DESC, thread_id DESC",
            &vals![account.to_string()],
        )?,
        None => conn.query(
            "SELECT thread_id, account_id, held_us FROM screener_held \
             ORDER BY held_us DESC, thread_id DESC",
            &[],
        )?,
    };
    rows.into_iter()
        .map(|row| {
            Ok(ScreenerHeld {
                thread: row.text(0)?.parse().map_err(|e: <ThreadId as std::str::FromStr>::Err| {
                    jatayu_core::error::Error::Invalid(format!(
                        "bad thread id in screener_held: {e}"
                    ))
                })?,
                account: row.text(1)?.parse().map_err(
                    |e: <AccountId as std::str::FromStr>::Err| {
                        jatayu_core::error::Error::Invalid(format!(
                            "bad account id in screener_held: {e}"
                        ))
                    },
                )?,
                held: from_us(row.i64(2)?),
            })
        })
        .collect()
}

/// See [`jatayu_core::store::mail::MailStore::is_screener_held`].
pub(super) fn is_screener_held(store: &SqlStore, thread: ThreadId) -> Result<bool> {
    let row = store.read().query_opt(
        "SELECT 1 FROM screener_held WHERE thread_id = ?1",
        &vals![thread.to_string()],
    )?;
    Ok(row.is_some())
}

/// See [`jatayu_core::store::mail::MailStore::screener_held_threads`].
pub(super) fn screener_held_threads(
    store: &SqlStore,
    threads: &[ThreadId],
) -> Result<HashSet<ThreadId>> {
    if threads.is_empty() {
        return Ok(HashSet::new());
    }
    let mut conn = store.read();
    let mut held = HashSet::new();
    for chunk in threads.chunks(500) {
        let holes = placeholders(1, chunk.len());
        let sql = format!("SELECT thread_id FROM screener_held WHERE thread_id IN ({holes})");
        let args: Vec<Value> = chunk.iter().map(|t| Value::Text(t.to_string())).collect();
        let rows = conn.query(&sql, &args)?;
        for row in rows {
            let id: ThreadId = row.text(0)?.parse().map_err(
                |e: <ThreadId as std::str::FromStr>::Err| {
                    jatayu_core::error::Error::Invalid(format!(
                        "bad thread id in screener_held: {e}"
                    ))
                },
            )?;
            held.insert(id);
        }
    }
    Ok(held)
}
