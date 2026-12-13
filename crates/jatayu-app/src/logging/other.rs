//! Standard output, as the formatter writes it.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::SubscriberBuilder;
use tracing_subscriber::fmt::format::{DefaultFields, Format};

pub(super) fn init(log: SubscriberBuilder<DefaultFields, Format, EnvFilter>) {
    log.init();
}
