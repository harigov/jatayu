//! One server per schema: the writer holds an advisory lock, and a second
//! writer on the same schema is refused.
//!
//! Needs a Postgres server, named by `JATAYU_TEST_DATABASE_URL` (or
//! `JATAYU_DATABASE_URL`). Without one each test prints why it did nothing and
//! passes, like the conformance suite.

use jatayu_core::crypto::{Cipher, NullCipher};
use jatayu_core::store::{BackendSettings, StoreContext};
use jatayu_store_postgres::{PostgresStore, SCHEMA_KEY};
use std::sync::Arc;

fn database_url() -> Option<String> {
    ["JATAYU_TEST_DATABASE_URL", "JATAYU_DATABASE_URL"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|u| !u.trim().is_empty()))
}

fn context(url: &str, schema: &str, dir: &std::path::Path, exclusive: bool) -> StoreContext {
    let cipher: Arc<dyn Cipher> = Arc::new(NullCipher);
    let mut settings = BackendSettings::with_url(url);
    settings.set(SCHEMA_KEY, schema);
    StoreContext::new(dir, cipher).with_settings(settings).exclusive(exclusive)
}

#[test]
fn a_second_writer_on_one_schema_is_refused_and_a_reader_is_not() {
    let Some(url) = database_url() else {
        eprintln!("skipping: set JATAYU_TEST_DATABASE_URL to run the advisory-lock test");
        return;
    };
    let schema = "jatayu_lock_test_a";
    let (one, two, three) =
        (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let first = PostgresStore::open(context(&url, schema, one.path(), true)).expect("first writer");

    let Err(refused) = PostgresStore::open(context(&url, schema, two.path(), true)) else {
        panic!("a second writer on the same schema must be refused");
    };
    let said = refused.to_string();
    assert!(said.contains("another Jatayu server is using the database schema"), "{said}");
    assert!(said.contains(schema), "{said}");

    // A read-only open does not ask for the lock.
    PostgresStore::open(context(&url, schema, three.path(), false)).expect("a reader is let in");

    // Another schema is another lock.
    let other = tempfile::tempdir().unwrap();
    PostgresStore::open(context(&url, "jatayu_lock_test_b", other.path(), true))
        .expect("a different schema is free");

    // Dropping the store ends its session, and with it the lock.
    drop(first);
    // The server notices a closed connection a moment later, so try a few times.
    let again = tempfile::tempdir().unwrap();
    let mut freed = false;
    for _ in 0..50 {
        if PostgresStore::open(context(&url, schema, again.path(), true)).is_ok() {
            freed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(freed, "the lock should end with the store");
}
