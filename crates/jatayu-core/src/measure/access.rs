//! Who is asking for a number, and whether anybody did.

use super::MeasureInfo;
use crate::agent::tools::Domain;
use crate::tracker::{Tracker, TrackerSource};

/// What a caller may read of what is measured: the domains kept from them,
/// and whether the assistant is speaking without having been asked.
///
/// Made at the edge -- by the service from a connection's scopes, by a tool
/// from its [`ToolContext`](crate::agent::tools::ToolContext) -- and checked
/// here and nowhere else, so a new kind of source cannot be opened to
/// somebody by a caller that forgot to ask.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Access {
    withheld: Vec<Domain>,
    unprompted: bool,
}

impl Access {
    /// The person's own: everything, and they asked.
    pub fn everything() -> Self {
        Self::default()
    }

    /// Everything but these domains.
    pub fn withholding(domains: impl IntoIterator<Item = Domain>) -> Self {
        Self { withheld: domains.into_iter().collect(), unprompted: false }
    }

    /// For what the assistant says by itself: a brief, a digest, the dream,
    /// feedback nobody asked for. Leaves out every measure whose
    /// [`MeasureInfo::unprompted`] is false.
    #[must_use]
    pub fn unprompted(mut self) -> Self {
        self.unprompted = true;
        self
    }

    pub fn is_unprompted(&self) -> bool {
        self.unprompted
    }

    /// May they read this domain's records?
    pub fn reads(&self, domain: Domain) -> bool {
        !self.withheld.contains(&domain)
    }

    pub fn measure(&self, info: &MeasureInfo) -> bool {
        self.reads(info.domain) && (info.unprompted || !self.unprompted)
    }

    /// May they see a tracker counting this? A tracker's name says as much as
    /// its number, so the answer covers the tracker and not only its values.
    ///
    /// One filled in by hand is its own measure and is a Trackers record,
    /// which whoever got this far may read. One this build cannot read could
    /// be counting anything, so only somebody nothing is kept from sees it.
    pub fn source(&self, source: &TrackerSource) -> bool {
        match source {
            TrackerSource::Manual => true,
            _ => match source.measure() {
                Some(info) => self.measure(&info),
                None => self.withheld.is_empty() && !self.unprompted,
            },
        }
    }

    pub fn tracker(&self, tracker: &Tracker) -> bool {
        self.source(&tracker.source)
    }

    /// The first withheld domain standing between them and `source`, for a
    /// refusal that names it. `None` when it is open to them, or is kept back
    /// for a reason that is no domain's.
    pub fn refused_by(&self, source: &TrackerSource) -> Option<Domain> {
        let domain = source.measure()?.domain;
        (!self.reads(domain)).then_some(domain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::{Metric, Stat};

    fn steps() -> TrackerSource {
        TrackerSource::Health { metric: Metric::Steps, stat: Stat::Auto }
    }

    fn of(key: &str) -> TrackerSource {
        TrackerSource::Measure { measure: key.into(), only: Vec::new() }
    }

    #[test]
    fn a_source_is_as_private_as_the_domain_it_reads() {
        let all = Access::everything();
        let no_health = Access::withholding([Domain::Health]);
        assert!(all.source(&steps()) && !no_health.source(&steps()));
        assert!(no_health.source(&TrackerSource::Manual));
        assert_eq!(no_health.refused_by(&steps()), Some(Domain::Health));
        let no_meetings = Access::withholding([Domain::Meetings]);
        assert!(!no_meetings.source(&of(super::super::meetings::PACE)));
        assert!(no_meetings.source(&steps()));
    }

    #[test]
    fn a_score_is_never_brought_up_by_the_assistant_itself() {
        let unprompted = Access::everything().unprompted();
        assert!(!unprompted.source(&of(super::super::eloquence::OVERALL)));
        assert!(unprompted.source(&of(super::super::meetings::PACE)));
        assert!(Access::everything().source(&of(super::super::eloquence::OVERALL)));
    }

    #[test]
    fn a_source_this_build_cannot_read_is_only_for_somebody_nothing_is_kept_from() {
        let unknown = TrackerSource::Unknown(serde_json::json!({ "type": "tides" }));
        assert!(Access::everything().source(&unknown));
        assert!(!Access::withholding([Domain::Money]).source(&unknown));
        assert!(!Access::everything().unprompted().source(&unknown));
    }
}
