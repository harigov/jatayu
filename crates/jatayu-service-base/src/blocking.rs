//! Vault work, run off the async runtime.

use crate::error::{CommandError, CommandResult, codes};

/// Run blocking vault work off the async runtime.
///
/// Every command that touches storage goes through here. Vault operations
/// touch disk and, when unlocking, deliberately burn ~64 MiB of memory in
/// Argon2; doing that on the runtime's async threads would stall every other
/// task, and in the desktop shell doing it inline would freeze the window
/// mid-keystroke.
///
/// What stays off it is only what never touches storage -- reading a status
/// word, stamping activity against an atomic, or minting a record in memory
/// for a caller to fill in -- where a hop to another thread and back would cost
/// more than the work.
///
/// Also where every [`jatayu_core::vault::touched::touch`] call `f` makes
/// is collected and handed to [`crate::touched::merge`] -- see that module's
/// doc for why the collecting has to happen here, on the blocking-pool
/// thread, rather than around the `.await` below.
///
/// The closure and its return value are both boxed before they reach
/// [`spawn_erased`]. `spawn_blocking` is generic over the closure it runs,
/// and Tokio's task type brings a drop glue -- and a mangled name the length
/// of that type -- for every distinct closure. This function is the one path
/// a command takes to the vault, so that was one copy per call site,
/// hundreds of them, and erasing only the closure still left one copy per
/// return type, which is most of them. The string tables and the incremental
/// query cache, not the machine code, were most of a debug build of this
/// crate, and a few days of those builds is what fills `target/` by the
/// hundred gigabytes. One shared instantiation, and two allocations, against
/// a call that was already crossing onto another thread.
pub async fn blocking<T, F>(f: F) -> CommandResult<T>
where
    F: FnOnce() -> CommandResult<T> + Send + 'static,
    T: Send + 'static,
{
    let work: Box<dyn FnOnce() -> BlockingProduct + Send> = Box::new(move || {
        let (result, touched) = jatayu_core::vault::touched::collect(f);
        (
            match result {
                Ok(value) => Ok(Box::new(value)),
                Err(error) => Err(error),
            },
            touched,
        )
    });
    let (result, touched) = spawn_erased(work)
        .await
        .map_err(|e| CommandError::new(codes::PANIC, format!("background task failed: {e}")))?;
    crate::touched::merge(touched);
    match result {
        Ok(value) => match value.downcast::<T>() {
            Ok(value) => Ok(*value),
            // Boxed as `T` just above. A miss means this function boxed one
            // type and asked for another, which is a bug here.
            Err(_) => {
                Err(CommandError::new(codes::PANIC, "background task returned an unexpected type"))
            }
        },
        Err(error) => Err(error),
    }
}

/// What [`spawn_erased`] carries back: the closure's result with its `Ok`
/// type erased, and whatever the vault reported it had written.
type BlockingProduct =
    (CommandResult<Box<dyn std::any::Any + Send>>, Vec<(jatayu_core::record::RecordKind, String)>);

/// The one `spawn_blocking` this crate's vault calls compile.
///
/// Not generic, and not inlined. A generic caller that inlined this would
/// build the task type again for every closure, which is the cost the box
/// was meant to remove.
#[inline(never)]
fn spawn_erased(
    f: Box<dyn FnOnce() -> BlockingProduct + Send>,
) -> tokio::task::JoinHandle<BlockingProduct> {
    tokio::task::spawn_blocking(f)
}
