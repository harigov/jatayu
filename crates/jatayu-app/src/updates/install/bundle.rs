//! Which `.app` a Mac's program is in.

use std::path::{Path, PathBuf};

/// The `.app` a Mac's program is in, if it is one that can be replaced.
pub(super) fn bundle_of(program: &Path) -> Result<PathBuf, String> {
    let bundle = program
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .ok_or("This copy of Jatayu is not in an app, so it cannot replace itself.")?;
    // macOS runs a downloaded app that was never moved from a read-only
    // copy somewhere else, and the disk image is read-only itself.
    if bundle.components().any(|c| c.as_os_str() == "AppTranslocation")
        || bundle.starts_with("/Volumes")
    {
        return Err("Move Jatayu to the Applications folder and open it from there, \
                    then update."
            .into());
    }
    Ok(bundle.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mac_app_is_found_from_its_program() {
        let found = bundle_of(Path::new("/Applications/Jatayu.app/Contents/MacOS/jatayu-app"));
        assert_eq!(found.unwrap(), Path::new("/Applications/Jatayu.app"));
        for elsewhere in [
            "/private/var/folders/x/T/AppTranslocation/1-2/d/Jatayu.app/Contents/MacOS/jatayu-app",
            "/Volumes/Jatayu/Jatayu.app/Contents/MacOS/jatayu-app",
        ] {
            assert!(bundle_of(Path::new(elsewhere)).unwrap_err().contains("Applications"));
        }
        assert!(bundle_of(Path::new("/usr/local/bin/jatayu-app")).is_err());
    }
}
