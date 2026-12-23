//! An iPhone's fonts.

use resvg::usvg::fontdb;

pub(crate) fn load_more(db: &mut fontdb::Database) {
    db.load_fonts_dir("/System/Library/Fonts");
}
