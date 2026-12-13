//! A new file's access where there are no modes.

use std::path::Path;

/// Without unix modes a staging file is made with the same access as any
/// other, so there is nothing to give it.
pub(super) fn ordinary(_path: &Path) {}
