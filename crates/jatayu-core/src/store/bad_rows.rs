//! Rows that will not open or decode, and the reads that go round them.
//!
//! A read of the store is strict: the first row it cannot read fails it. That
//! is what anything that deletes, rebuilds or copies by what it read relies
//! on, since a row it did not see looks like a row that is not there.
//!
//! The reads a person is waiting on -- unlocking, the search index, the lists
//! on screen, an export -- are better with the one row left out than with
//! nothing at all. They ask for that by running inside [`skipping`], which
//! answers what was left out. Nothing else is ever read that way, and nothing
//! left out is changed or removed.

use std::cell::RefCell;
use std::collections::BTreeSet;

/// Where a row that could not be read is: never anything that is in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BadRow {
    pub table: String,
    pub id: String,
}

impl BadRow {
    pub fn new(table: impl Into<String>, id: impl Into<String>) -> Self {
        Self { table: table.into(), id: id.into() }
    }
}

impl std::fmt::Display for BadRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.table, self.id)
    }
}

thread_local! {
    /// `Some` for as long as a [`skipping`] call is running on this thread.
    static LEFT_OUT: RefCell<Option<BTreeSet<BadRow>>> = const { RefCell::new(None) };
}

/// Puts back what [`skipping`] found, however it ends: a thread that is used
/// again after a panic must be strict again.
struct Restore(Option<BTreeSet<BadRow>>);

impl Restore {
    /// Close the scope and answer what it left out, telling the scope around
    /// it, if there is one, as well.
    fn close(&mut self) -> BTreeSet<BadRow> {
        let outer = self.0.take();
        let inner = LEFT_OUT.with(|cell| cell.replace(outer)).unwrap_or_default();
        LEFT_OUT.with(|cell| {
            if let Some(outer) = cell.borrow_mut().as_mut() {
                outer.extend(inner.iter().cloned());
            }
        });
        inner
    }
}

/// Run `read` leaving out, rather than failing on, the rows it cannot read,
/// and answer them beside what it read.
///
/// For one synchronous call on this thread. Only ever around a read: what is
/// saved or deleted from a list with rows missing would treat them as gone.
pub fn skipping<T>(read: impl FnOnce() -> T) -> (T, Vec<BadRow>) {
    struct Guard(Option<Restore>);
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(mut restore) = self.0.take() {
                restore.close();
            }
        }
    }
    let previous = LEFT_OUT.with(|cell| cell.replace(Some(BTreeSet::new())));
    let mut guard = Guard(Some(Restore(previous)));
    let out = read();
    let left = guard.0.take().map(|mut restore| restore.close()).unwrap_or_default();
    (out, left.into_iter().collect())
}

/// Run `write` strict, whatever its caller chose: nothing that changes the
/// vault works from a list with rows missing.
pub fn strictly<T>(write: impl FnOnce() -> T) -> T {
    struct Resume(Option<BTreeSet<BadRow>>);
    impl Drop for Resume {
        fn drop(&mut self) {
            LEFT_OUT.with(|cell| *cell.borrow_mut() = self.0.take());
        }
    }
    let _resume = Resume(LEFT_OUT.with(|cell| cell.borrow_mut().take()));
    write()
}

/// Whether a read on this thread is going round bad rows. For a store.
pub fn is_skipping() -> bool {
    LEFT_OUT.with(|cell| cell.borrow().is_some())
}

/// Note a row a store has left out. Does nothing outside [`skipping`].
pub fn leave_out(row: BadRow) {
    LEFT_OUT.with(|cell| {
        if let Some(rows) = cell.borrow_mut().as_mut() {
            rows.insert(row);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_is_strict_again_once_the_scope_is_over() {
        assert!(!is_skipping());
        let (inside, left) = skipping(|| {
            leave_out(BadRow::new("notes", "a"));
            is_skipping()
        });
        assert!(inside);
        assert_eq!(left, vec![BadRow::new("notes", "a")]);
        assert!(!is_skipping());
    }

    #[test]
    fn an_outer_scope_hears_what_an_inner_one_left_out() {
        let (inner, outer) = skipping(|| skipping(|| leave_out(BadRow::new("tasks", "b"))).1);
        assert_eq!(inner, outer);
        assert_eq!(outer.len(), 1);
    }

    #[test]
    fn a_write_inside_a_lenient_read_is_strict() {
        let (strict, left) = skipping(|| {
            let strict = strictly(|| !is_skipping());
            leave_out(BadRow::new("notes", "c"));
            strict
        });
        assert!(strict);
        assert_eq!(left.len(), 1);
    }

    #[test]
    fn a_read_that_panics_does_not_leave_the_thread_skipping() {
        let panicked = std::panic::catch_unwind(|| skipping(|| -> () { panic!("in a read") }));
        assert!(panicked.is_err());
        assert!(!is_skipping());
    }
}
