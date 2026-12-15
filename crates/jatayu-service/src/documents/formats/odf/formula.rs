//! CONTRACT STUB -- see docs/plans/making-documents.md. Replace this line
//! with the module's own documentation.

/// An Excel-spelled formula (`SUM(B2:B9)`, no leading `=`) in
/// OpenFormula's spelling for `table:formula`: `of:=SUM([.B2:.B9])`.
pub fn to_odf(formula: &str) -> String {
    format!("of:={formula}")
}

/// An OpenDocument `table:formula` back in Excel's spelling, without the
/// leading `=`. `None` for one in a namespace this does not read.
pub fn from_odf(formula: &str) -> Option<String> {
    formula.strip_prefix("of:=").map(str::to_string)
}
