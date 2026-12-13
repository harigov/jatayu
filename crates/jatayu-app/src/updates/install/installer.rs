//! How Tauri's two Windows installers are run.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Kind;

/// How Tauri's two Windows installers are asked to update and start the app
/// again: showing how far they have got, and asking nothing.
pub(super) fn windows_command(kind: Kind, file: &Path) -> (PathBuf, Vec<OsString>) {
    if kind == Kind::Msi {
        let root = std::env::var_os("SYSTEMROOT").unwrap_or_else(|| r"C:\Windows".into());
        let program = PathBuf::from(root).join("System32").join("msiexec.exe");
        let arguments = vec![
            "/i".into(),
            file.into(),
            "/passive".into(),
            "/promptrestart".into(),
            "AUTOLAUNCHAPP=True".into(),
        ];
        return (program, arguments);
    }
    (file.to_path_buf(), vec!["/P".into(), "/UPDATE".into(), "/R".into()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_installers_are_told_to_start_the_app_again() {
        let file = Path::new("Jatayu.exe");
        let (program, arguments) = windows_command(Kind::Nsis, file);
        assert_eq!(program, file);
        assert!(arguments.contains(&"/R".into()));
        let (program, arguments) = windows_command(Kind::Msi, Path::new("Jatayu.msi"));
        assert!(program.ends_with("msiexec.exe"));
        assert!(arguments.contains(&"AUTOLAUNCHAPP=True".into()));
    }
}
