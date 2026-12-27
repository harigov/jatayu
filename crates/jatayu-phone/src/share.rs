//! **Files given out**: what the app wrote into its private cache folder, put
//! up in the system's share sheet. A phone has no save dialog, so this is how
//! an export, an attachment or a copy of a file leaves the app. An iPhone's
//! sheet has Save to Files; Android's has no "save to this phone", so there the
//! native side asks first: share, open in another app, or save.

use std::path::PathBuf;

use serde::Serialize;
use serde_json::Value;
use tauri::Runtime;

use crate::{Phone, Result};

#[derive(Serialize)]
struct ShareFiles {
    paths: Vec<String>,
    /// Whether "open in another app" may be offered. Never for a file that
    /// would run when opened.
    open: bool,
}

impl ShareFiles {
    fn new(paths: &[PathBuf], open: bool) -> Self {
        Self { paths: paths.iter().map(|p| p.to_string_lossy().into_owned()).collect(), open }
    }
}

impl<R: Runtime> Phone<R> {
    /// Share the files at `paths`, each under `share/` in the app's cache
    /// folder; the native side refuses any other. An iPhone answers once the
    /// sheet is up and removes the files when it is done with them; Android
    /// answers once the person has chosen or backed out.
    pub async fn share_files(&self, paths: &[PathBuf], open: bool) -> Result<()> {
        let _: Value = self.run("shareFiles", ShareFiles::new(paths, open)).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_to_share_are_sent_in_the_shape_the_native_side_reads() {
        let sent = ShareFiles::new(&[PathBuf::from("/cache/share/3/report.pdf")], true);
        assert_eq!(
            serde_json::to_value(&sent).unwrap(),
            serde_json::json!({ "paths": ["/cache/share/3/report.pdf"], "open": true })
        );
    }
}
