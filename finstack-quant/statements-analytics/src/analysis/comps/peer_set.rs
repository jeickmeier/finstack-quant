//! Peer set construction and filtering.
//!
//! `PeerFilter` provides declarative criteria for selecting peer companies
//! from a larger universe. `PeerSet` holds the subject company alongside
//! its peers and provides metric extraction helpers.

use super::types::{CompanyMetrics, PeriodBasis};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Criteria for filtering companies into a peer set.
///
/// All criteria are AND-ed: a company must satisfy every non-empty
/// constraint to be included. For OR semantics across sectors or
/// ratings, supply multiple values in the respective `Vec`.
///
/// Every field may be omitted from the serde document: an omitted list or
/// bound is no constraint, so `{}` (the [`Default`]) accepts every company.
/// Unknown keys are rejected, so a misspelt criterion is an error rather than
/// a silently dropped screen.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PeerFilter {
    /// GICS sector codes to include (meta key: "gics_sector").
    pub gics_sectors: Vec<String>,
    /// GICS industry codes to include (meta key: "gics_industry").
    pub gics_industries: Vec<String>,
    /// ISO country codes to include (meta key: "country").
    pub countries: Vec<String>,
    /// Market cap floor (inclusive).
    pub market_cap_min: Option<f64>,
    /// Market cap ceiling (inclusive).
    pub market_cap_max: Option<f64>,
    /// Credit rating bands to include (meta key: "rating").
    pub ratings: Vec<String>,
    /// Required attribute tags (all must be present).
    pub required_tags: Vec<String>,
    /// Excluded attribute tags (none may be present).
    pub excluded_tags: Vec<String>,
    /// Arbitrary attribute selector strings (uses `Attributes::matches_selector`).
    pub selectors: Vec<String>,
}

impl PeerFilter {
    /// Returns true if the company satisfies all filter criteria.
    pub fn accepts(&self, metrics: &CompanyMetrics) -> bool {
        // GICS sector
        if !self.gics_sectors.is_empty() {
            let sector = metrics.attributes.get_meta("gics_sector").unwrap_or("");
            if !self.gics_sectors.iter().any(|s| s == sector) {
                return false;
            }
        }

        // GICS industry
        if !self.gics_industries.is_empty() {
            let industry = metrics.attributes.get_meta("gics_industry").unwrap_or("");
            if !self.gics_industries.iter().any(|s| s == industry) {
                return false;
            }
        }

        if !self.countries.is_empty() {
            let country = metrics.attributes.get_meta("country").unwrap_or("");
            if !self.countries.iter().any(|c| c == country) {
                return false;
            }
        }

        // Market cap range
        if let Some(min) = self.market_cap_min
            && metrics.market_cap.is_none_or(|mc| mc < min)
        {
            return false;
        }
        if let Some(max) = self.market_cap_max
            && metrics.market_cap.is_none_or(|mc| mc > max)
        {
            return false;
        }

        if !self.ratings.is_empty() {
            let rating = metrics.attributes.get_meta("rating").unwrap_or("");
            if !self.ratings.iter().any(|r| r == rating) {
                return false;
            }
        }

        // Required tags
        for tag in &self.required_tags {
            if !metrics.attributes.has_tag(tag) {
                return false;
            }
        }

        // Excluded tags
        for tag in &self.excluded_tags {
            if metrics.attributes.has_tag(tag) {
                return false;
            }
        }

        // Arbitrary selectors
        for selector in &self.selectors {
            if !metrics.attributes.matches_selector(selector) {
                return false;
            }
        }

        true
    }
}

/// A set of comparable companies with their metrics.
///
/// Constructed from a universe of `CompanyMetrics` with optional filtering.
/// The subject company (the one being analyzed) is stored separately from
/// the peers for clarity in downstream calculations.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PeerSet {
    /// The subject company being evaluated.
    pub subject: CompanyMetrics,
    /// Peer companies in the comparison set.
    pub peers: Vec<CompanyMetrics>,
    /// Period basis for all metrics in this set.
    pub period_basis: PeriodBasis,
}

impl PeerSet {
    /// Construct a peer set from a subject and a universe of candidates.
    ///
    /// Applies `filter` to the universe. The subject is never included
    /// in the peer list even if it passes the filter.
    ///
    /// # Arguments
    ///
    /// * `subject` - Company being evaluated, stored apart from the peers.
    /// * `universe` - Candidate companies; accepted ones are cloned into the
    ///   peer list in this order, and a member with the subject's id is skipped.
    /// * `filter` - Criteria a candidate must satisfy to become a peer.
    /// * `period_basis` - Period basis recorded on the set; it labels the
    ///   metrics and changes no value.
    ///
    /// # Returns
    ///
    /// The peer set and the number of universe members the filter dropped; a
    /// member with the subject's id is not counted.
    ///
    /// # Errors
    ///
    /// Returns a validation error when two non-subject candidates share an ID.
    pub fn from_universe(
        subject: CompanyMetrics,
        universe: &[CompanyMetrics],
        filter: &PeerFilter,
        period_basis: PeriodBasis,
    ) -> Result<(Self, usize)> {
        let candidates = universe.iter().filter(|c| c.id != subject.id);
        Self::validate_ids(&subject, candidates.clone())?;
        let (accepted, dropped): (Vec<&CompanyMetrics>, Vec<&CompanyMetrics>) =
            candidates.partition(|c| filter.accepts(c));
        let peers = accepted.into_iter().cloned().collect();
        let excluded_count = dropped.len();
        let peer_set = Self {
            subject,
            peers,
            period_basis,
        };
        Ok((peer_set, excluded_count))
    }

    /// Construct directly from a subject and an explicit peer list.
    ///
    /// # Arguments
    ///
    /// * `subject` - Company being evaluated, stored apart from the peers.
    /// * `peers` - Comparison companies with unique IDs distinct from the
    ///   subject's ID. No filter is applied.
    /// * `period_basis` - Period basis recorded on the set; it labels the
    ///   metrics and changes no value.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a repeated peer ID or subject in `peers`.
    pub fn new(
        subject: CompanyMetrics,
        peers: Vec<CompanyMetrics>,
        period_basis: PeriodBasis,
    ) -> Result<Self> {
        Self::validate_ids(&subject, &peers)?;
        Ok(Self {
            subject,
            peers,
            period_basis,
        })
    }

    pub(super) fn validate_population(&self) -> Result<()> {
        Self::validate_ids(&self.subject, &self.peers)
    }

    fn validate_ids<'a>(
        subject: &'a CompanyMetrics,
        peers: impl IntoIterator<Item = &'a CompanyMetrics>,
    ) -> Result<()> {
        let mut ids = HashSet::new();
        ids.insert(&subject.id);
        for peer in peers {
            if !ids.insert(&peer.id) {
                return Err(Error::Validation(format!(
                    "duplicate company ID '{}' in peer population",
                    peer.id
                )));
            }
        }
        Ok(())
    }

    /// Number of peers (excluding subject).
    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::types::Attributes;

    fn sector(id: &str, sector: &str) -> CompanyMetrics {
        let mut metrics = CompanyMetrics::new(id);
        metrics.attributes = Attributes::default().with_meta("gics_sector", sector);
        metrics
    }

    #[test]
    fn partial_filter_defaults_the_omitted_criteria() {
        let filter: PeerFilter =
            serde_json::from_value(serde_json::json!({"gics_sectors": ["Energy"]}))
                .expect("a partial filter deserializes");
        assert_eq!(filter.gics_sectors, vec!["Energy".to_string()]);
        assert!(filter.ratings.is_empty() && filter.market_cap_min.is_none());
        assert!(filter.accepts(&sector("A", "Energy")));
        assert!(!filter.accepts(&sector("B", "Tech")));

        let empty: PeerFilter =
            serde_json::from_value(serde_json::json!({})).expect("an empty filter deserializes");
        assert!(empty.accepts(&sector("B", "Tech")));
    }

    #[test]
    fn misspelt_filter_field_is_rejected() {
        let error = serde_json::from_value::<PeerFilter>(serde_json::json!({
            "gics_sector": ["Energy"],
        }))
        .expect_err("unknown field");
        assert!(error.to_string().contains("gics_sector"), "{error}");
    }

    #[test]
    fn direct_peers_reject_the_subject() {
        let subject = sector("A", "Energy");
        let error = PeerSet::new(subject.clone(), vec![subject], PeriodBasis::Ltm)
            .expect_err("the subject cannot be one of its own peers");
        assert!(error.to_string().contains("duplicate company ID 'A'"));
    }

    #[test]
    fn filtered_universe_rejects_repeated_candidate_ids_before_filtering() {
        let filter = PeerFilter {
            gics_sectors: vec!["Energy".into()],
            ..PeerFilter::default()
        };
        let error = PeerSet::from_universe(
            sector("A", "Energy"),
            &[sector("B", "Energy"), sector("B", "Tech")],
            &filter,
            PeriodBasis::Ltm,
        )
        .expect_err("filtering cannot resolve conflicting records for one company");
        assert!(error.to_string().contains("duplicate company ID 'B'"));
    }
}
