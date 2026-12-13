//! What a content type, as GLib names one, says about whether it runs.

/// Whether a content type (a MIME type, as the system names one) is something
/// that runs or that a browser opens with scripts.
pub(super) fn content_type_runs(kind: &str) -> bool {
    const KINDS: &[&str] = &[
        "application/x-executable",
        "application/x-pie-executable",
        "application/x-sharedlib",
        "application/x-shellscript",
        "application/x-sh",
        "application/x-csh",
        "application/x-desktop",
        "application/x-ms-dos-executable",
        "application/x-msdos-program",
        "application/x-dosexec",
        "application/x-msdownload",
        "application/vnd.microsoft.portable-executable",
        "application/x-mach-binary",
        "application/x-ms-shortcut",
        "application/x-msi",
        "application/x-java-archive",
        "application/x-java-jnlp-file",
        "application/x-apple-diskimage",
        "application/x-iso9660-image",
        "application/x-bat",
        "application/x-php",
        "application/javascript",
        "application/x-javascript",
        "text/javascript",
        "text/html",
        "application/xhtml+xml",
        "image/svg+xml",
        "image/svg+xml-compressed",
        "message/rfc822-html",
        "multipart/related",
        "application/x-mimearchive",
        "application/x-appimage",
        "application/vnd.appimage",
        "application/x-ms-ie-shortcut",
        "application/x-mswinurl",
    ];
    let kind = kind.to_ascii_lowercase();
    KINDS.contains(&kind.as_str())
        || matches!(
            kind.as_str(),
            "text/x-python" | "text/x-python3" | "text/x-perl" | "text/x-ruby" | "text/x-lua"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_is_known_by_its_content_type() {
        for kind in
            ["application/x-desktop", "text/html", "IMAGE/SVG+XML", "application/x-shellscript"]
        {
            assert!(content_type_runs(kind), "{kind}");
        }
        for kind in ["image/jpeg", "application/pdf", "text/plain", "application/zip"] {
            assert!(!content_type_runs(kind), "{kind}");
        }
    }
}
