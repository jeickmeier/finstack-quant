//! Credit index market data aggregation for CDO/CDS pricing.
//!
//! Packages all market data components needed to price credit derivatives on
//! standardized credit indices like CDX (North America) and iTraxx (Europe).
//! Includes index hazard curve, base correlation curve, recovery rates, and
//! optional constituent issuer curves.
//!
//! # Components
//!
//! - Index-level hazard curve (average credit risk)
//! - Base correlation curve (tranche correlation skew)
//! - Recovery rate (typically 40%)
//! - Optional per-issuer hazard curves (for heterogeneous pools)
//!
//! # Use Cases
//!
//! - CDO tranche pricing (synthetic and cash)
//! - CDS index tranche valuation
//! - Bespoke portfolio pricing
//! - Credit correlation trading

use super::{BaseCorrelationCurve, hazard_curve::HazardCurve};
use crate::Result;
use std::collections::{BTreeMap, btree_map::Entry};
use std::sync::Arc;

/// Exact contractual scope of one fitted base-correlation curve within an index.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrancheCorrelationBinding {
    /// Published index series number.
    pub series: u16,
    /// Published series version, starting at one.
    pub index_version: u16,
    /// Literal contractual maturity before payment-date adjustment.
    #[cfg_attr(feature = "json-schema", schemars(with = "crate::wire::DateWire"))]
    pub maturity: crate::dates::Date,
    /// Canonical digest of the pricing copula, including its fitted-model parameters.
    pub copula_fingerprint: String,
    /// Exact market ID of the fitted detachment curve.
    pub curve_id: crate::types::CurveId,
}

/// Aggregated market data for a specific credit index.
///
/// Contains all the curves and parameters needed to price credit derivatives
/// on a standardized credit index using models like the Gaussian Copula.
///
/// Note: This struct contains Arc-wrapped curves that cannot be directly serialized.
/// For persistence, extract and serialize the underlying curve data separately.
#[derive(Clone, Debug)]
pub struct CreditIndexData {
    /// Number of constituents in the credit index (e.g., 125 for CDX IG)
    pub(crate) num_constituents: u16,
    /// Default recovery rate for the index (typically 40% for senior unsecured)
    pub(crate) recovery_rate: f64,
    /// Hazard curve for the index as a whole
    pub(crate) index_credit_curve: Arc<HazardCurve>,
    /// Base correlation curve mapping detachment points to correlations
    pub(crate) base_correlation_curve: Arc<BaseCorrelationCurve>,
    pub(crate) correlation_bindings: Vec<TrancheCorrelationBinding>,
    /// Optional complete set of individual hazard curves for every constituent.
    /// Keys are issuer identifiers (e.g., ticker or CUSIP); when provided the
    /// map must contain exactly `num_constituents` distinct issuers.
    pub(crate) issuer_credit_curves: Option<BTreeMap<String, Arc<HazardCurve>>>,
    /// Optional individual recovery rates for each constituent issuer
    /// Key is the issuer identifier (e.g., ticker or CUSIP)
    pub(crate) issuer_recovery_rates: Option<BTreeMap<String, f64>>,
    /// Optional individual weights for each constituent issuer (must sum to 1.0)
    /// Key is the issuer identifier (e.g., ticker or CUSIP)
    pub(crate) issuer_weights: Option<BTreeMap<String, f64>>,
}

impl CreditIndexData {
    /// Create a new credit index data builder.
    #[must_use]
    pub fn builder() -> CreditIndexDataBuilder {
        CreditIndexDataBuilder::default()
    }

    /// Create a [`CreditIndexDataBuilder`] pre-populated with this index's fields.
    #[must_use]
    pub fn to_builder(&self) -> CreditIndexDataBuilder {
        CreditIndexDataBuilder {
            num_constituents: Some(self.num_constituents),
            recovery_rate: Some(self.recovery_rate),
            index_credit_curve: Some(Arc::clone(&self.index_credit_curve)),
            correlation_bindings: self.correlation_bindings.clone(),
            base_correlation_curve: Some(Arc::clone(&self.base_correlation_curve)),
            issuer_credit_curves: self.issuer_credit_curves.clone().map(Ok),
            issuer_recovery_rates: self.issuer_recovery_rates.clone().map(Ok),
            issuer_weights: self.issuer_weights.clone().map(Ok),
        }
    }

    /// Number of constituents in the credit index (e.g., 125 for CDX IG).
    #[inline]
    pub const fn num_constituents(&self) -> u16 {
        self.num_constituents
    }

    /// Default recovery rate for the index (typically 40% for senior unsecured).
    #[inline]
    pub const fn recovery_rate(&self) -> f64 {
        self.recovery_rate
    }

    /// Hazard curve for the index as a whole.
    #[inline]
    pub fn index_credit_curve(&self) -> &Arc<HazardCurve> {
        &self.index_credit_curve
    }

    /// Base correlation curve mapping detachment points to correlations.
    #[inline]
    pub fn base_correlation_curve(&self) -> &Arc<BaseCorrelationCurve> {
        &self.base_correlation_curve
    }

    /// Maturity-qualified fitted curve references in this credit index. An independently supplied flat-tenor source has an empty list.
    pub fn correlation_bindings(&self) -> &[TrancheCorrelationBinding] {
        &self.correlation_bindings
    }

    /// Optional complete set of individual hazard curves for every constituent.
    #[inline]
    pub fn issuer_credit_curves(&self) -> Option<&BTreeMap<String, Arc<HazardCurve>>> {
        self.issuer_credit_curves.as_ref()
    }

    /// Optional individual recovery rates for each constituent issuer.
    #[inline]
    pub fn issuer_recovery_rates(&self) -> Option<&BTreeMap<String, f64>> {
        self.issuer_recovery_rates.as_ref()
    }

    /// Optional individual weights for each constituent issuer.
    #[inline]
    pub fn issuer_weights(&self) -> Option<&BTreeMap<String, f64>> {
        self.issuer_weights.as_ref()
    }

    /// Check aggregate fields against the builder's invariants.
    fn validate(&self) -> Result<()> {
        crate::validation::validate_f64_unit_interval(self.recovery_rate, "recovery_rate")?;
        if self.num_constituents == 0 {
            return Err(crate::Error::Validation(
                "credit index num_constituents must be greater than zero".to_string(),
            ));
        }
        validate_issuer_curves(&self.issuer_credit_curves, self.num_constituents)?;
        validate_issuer_recovery_rates(&self.issuer_credit_curves, &self.issuer_recovery_rates)?;
        validate_issuer_weights(&self.issuer_credit_curves, &self.issuer_weights)
    }

    /// Resolve the hazard curve of an identified pool member.
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Exact, case-sensitive issuer key in the named pool roster.
    ///
    /// # Errors
    ///
    /// Returns a lookup error for an unknown issuer or a pool without a named roster.
    pub fn get_issuer_curve(&self, issuer_id: &str) -> crate::Result<&HazardCurve> {
        self.issuer_credit_curves
            .as_ref()
            .and_then(|curves| curves.get(issuer_id))
            .map(AsRef::as_ref)
            .ok_or_else(|| {
                crate::Error::Input(crate::InputError::NotFound {
                    id: format!("credit index member '{issuer_id}'"),
                })
            })
    }

    /// Check if heterogeneous pricing mode is available.
    ///
    /// Returns true if individual issuer curves are provided, enabling
    /// more granular portfolio loss modeling.
    #[must_use]
    pub fn has_issuer_curves(&self) -> bool {
        self.issuer_credit_curves
            .as_ref()
            .is_some_and(|curves| !curves.is_empty())
    }

    /// Get all available issuer identifiers, sorted for deterministic output.
    pub fn issuer_ids(&self) -> Vec<String> {
        match &self.issuer_credit_curves {
            Some(curves) => curves.keys().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// Get the recovery rate for a specific issuer.
    ///
    /// Returns the issuer-specific recovery rate if available, otherwise falls back
    /// to the index recovery rate (homogeneous portfolio assumption).
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Exact, case-sensitive issuer key in the named pool roster.
    ///
    /// # Errors
    ///
    /// Returns a lookup error for an unknown issuer or a pool without a named roster.
    pub fn get_issuer_recovery(&self, issuer_id: &str) -> crate::Result<f64> {
        self.get_issuer_curve(issuer_id)?;
        Ok(self
            .issuer_recovery_rates
            .as_ref()
            .and_then(|m| m.get(issuer_id).copied())
            .unwrap_or(self.recovery_rate))
    }

    /// Get the weight for a specific issuer.
    ///
    /// Returns the issuer-specific weight if available, otherwise falls back
    /// to equal weighting (1/N).
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Exact, case-sensitive issuer key in the named pool roster.
    ///
    /// # Errors
    ///
    /// Returns a lookup error for an unknown issuer or a pool without a named roster.
    pub fn get_issuer_weight(&self, issuer_id: &str) -> crate::Result<f64> {
        self.get_issuer_curve(issuer_id)?;
        Ok(self
            .issuer_weights
            .as_ref()
            .and_then(|m| m.get(issuer_id).copied())
            .unwrap_or(1.0 / self.num_constituents as f64))
    }
}

/// Builder for creating credit index data.
///
/// The builder collects index-wide metadata (constituent count, recovery) and
/// attaches the market curves required for tranche pricing.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::market_data::term_structures::{
///     BaseCorrelationCurve, CreditIndexData, HazardCurve,
/// };
/// use finstack_quant_core::dates::Date;
/// use std::sync::Arc;
/// use time::Month;
///
/// let base = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
/// let hazard = Arc::new(
///     HazardCurve::builder("CDX")
///         .base_date(base)
///         .recovery_rate(0.40)
///         .knots([(1.0, 0.01), (5.0, 0.015)])
///         .day_count(finstack_quant_core::dates::DayCount::Act365F)
///         .build()
///         .expect("HazardCurve builder should succeed"),
/// );
/// let base_corr = Arc::new(
///     BaseCorrelationCurve::builder("CDX")
///         .knots([(3.0, 0.25), (10.0, 0.55)])
///         .build()
///         .expect("BaseCorrelationCurve builder should succeed"),
/// );
/// let index = CreditIndexData::builder()
///     .num_constituents(125)
///     .recovery_rate(0.4)
///     .index_credit_curve(hazard)
///     .base_correlation_curve(base_corr)
///     .build()
///     .expect("CreditIndexData builder should succeed");
/// assert_eq!(index.num_constituents(), 125);
/// ```
#[derive(Default)]
pub struct CreditIndexDataBuilder {
    num_constituents: Option<u16>,
    recovery_rate: Option<f64>,
    index_credit_curve: Option<Arc<HazardCurve>>,
    base_correlation_curve: Option<Arc<BaseCorrelationCurve>>,
    correlation_bindings: Vec<TrancheCorrelationBinding>,
    issuer_credit_curves: Option<Result<BTreeMap<String, Arc<HazardCurve>>>>,
    issuer_recovery_rates: Option<Result<BTreeMap<String, f64>>>,
    issuer_weights: Option<Result<BTreeMap<String, f64>>>,
}

impl CreditIndexDataBuilder {
    /// Set the number of constituents in the index.
    pub fn num_constituents(mut self, count: u16) -> Self {
        self.num_constituents = Some(count);
        self
    }

    /// Set the recovery rate (fraction between 0.0 and 1.0).
    pub fn recovery_rate(mut self, rate: f64) -> Self {
        self.recovery_rate = Some(rate);
        self
    }

    /// Set the index-level credit curve.
    pub fn index_credit_curve(mut self, curve: Arc<HazardCurve>) -> Self {
        self.index_credit_curve = Some(curve);
        self
    }

    /// Set the base correlation curve.
    pub fn base_correlation_curve(mut self, curve: Arc<BaseCorrelationCurve>) -> Self {
        self.base_correlation_curve = Some(curve);
        self
    }

    /// Select the fitted sources for exact tranche contracts.
    ///
    /// # Arguments
    ///
    /// * `bindings` - One market curve per series, version and contractual maturity.
    pub fn correlation_bindings(mut self, bindings: Vec<TrancheCorrelationBinding>) -> Self {
        self.correlation_bindings = bindings;
        self
    }

    /// Set issuer-specific credit curves for heterogeneous portfolio modeling.
    ///
    /// Entries are stored by issuer identifier in lexicographic order so
    /// snapshots are deterministic. Blank or repeated identifiers fail
    /// validation in [`build`](Self::build), which requires exactly
    /// `num_constituents` distinct issuer curves so no pool weight is omitted.
    ///
    /// # Arguments
    ///
    /// * `curves` - Issuer identifier and hazard-curve pairs. Identifiers are
    ///   caller-defined stable keys and must be reused by
    ///   [`issuer_recovery_rates`](Self::issuer_recovery_rates) and
    ///   [`issuer_weights`](Self::issuer_weights); each curve supplies that
    ///   issuer's default-probability term structure. Supply the complete
    ///   constituent set; partial coverage is rejected at build time.
    pub fn issuer_curves<I>(mut self, curves: I) -> Self
    where
        I: IntoIterator<Item = (String, Arc<HazardCurve>)>,
    {
        self.issuer_credit_curves = Some(collect_issuers(curves));
        self
    }
    /// Set issuer-specific recovery rates for heterogeneous portfolio modeling.
    ///
    /// Entries are stored in lexicographic issuer order. Duplicate or blank
    /// identifiers fail validation in
    /// [`build`](Self::build), which requires issuer curves, rejects unknown
    /// identifiers, and checks each recovery lies in the inclusive `[0, 1]`
    /// range.
    ///
    /// # Arguments
    ///
    /// * `rates` - Issuer identifier and recovery-rate pairs. Identifiers must
    ///   match keys supplied to [`issuer_curves`](Self::issuer_curves).
    ///   Recoveries use decimal fractions, so `0.40` means 40%, not 40
    ///   percentage points or 4,000 basis points.
    pub fn issuer_recovery_rates<I>(mut self, rates: I) -> Self
    where
        I: IntoIterator<Item = (String, f64)>,
    {
        self.issuer_recovery_rates = Some(collect_issuers(rates));
        self
    }

    /// Set issuer-specific weights for heterogeneous portfolio modeling.
    ///
    /// Entries are stored in lexicographic issuer order. Duplicate or blank
    /// identifiers fail validation in
    /// [`build`](Self::build), which requires exact coverage of the issuer
    /// curves, rejects weights outside `[0, 1]`, and requires the compensated
    /// sum to differ from `1.0` by at most `f64::EPSILON`.
    ///
    /// # Arguments
    ///
    /// * `weights` - Issuer identifier and portfolio-weight pairs.
    ///   Identifiers must match keys supplied to
    ///   [`issuer_curves`](Self::issuer_curves). Weights are non-negative
    ///   decimal fractions, so `0.20` represents 20% of index notional.
    pub fn issuer_weights<I>(mut self, weights: I) -> Self
    where
        I: IntoIterator<Item = (String, f64)>,
    {
        self.issuer_weights = Some(collect_issuers(weights));
        self
    }

    /// Build the credit index data.
    pub fn build(self) -> Result<CreditIndexData> {
        let num_constituents = self.num_constituents.ok_or_else(|| {
            crate::Error::Validation("CreditIndexData requires num_constituents".to_string())
        })?;

        let recovery_rate = self.recovery_rate.ok_or_else(|| {
            crate::Error::Validation(
                "CreditIndexData requires an explicit recovery_rate in [0, 1]".to_string(),
            )
        })?;

        let index_credit_curve = self.index_credit_curve.ok_or_else(|| {
            crate::Error::Validation("CreditIndexData requires index_credit_curve".to_string())
        })?;

        let base_correlation_curve = self.base_correlation_curve.ok_or_else(|| {
            crate::Error::Validation("CreditIndexData requires base_correlation_curve".to_string())
        })?;

        let mut bindings = self.correlation_bindings;
        bindings.sort_by_key(|b| (b.series, b.index_version, b.maturity));
        let mut ids = std::collections::BTreeSet::new();
        for binding in &bindings {
            if !binding
                .copula_fingerprint
                .strip_prefix("sha256:")
                .is_some_and(|digest| {
                    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                })
                || binding.index_version == 0
                || binding.curve_id.as_str().trim().is_empty()
                || !ids.insert(&binding.curve_id)
            {
                return Err(crate::Error::Validation(
                    "Invalid or repeated tranche correlation source".into(),
                ));
            }
        }
        if bindings.windows(2).any(|w| {
            (w[0].series, w[0].index_version, w[0].maturity)
                == (w[1].series, w[1].index_version, w[1].maturity)
        }) {
            return Err(crate::Error::Validation(
                "Duplicate tranche correlation maturity for the same series and version".into(),
            ));
        }
        let data = CreditIndexData {
            correlation_bindings: bindings,
            num_constituents,
            recovery_rate,
            index_credit_curve,
            base_correlation_curve,
            issuer_credit_curves: self.issuer_credit_curves.transpose()?,
            issuer_recovery_rates: self.issuer_recovery_rates.transpose()?,
            issuer_weights: self.issuer_weights.transpose()?,
        };
        data.validate()?;
        Ok(data)
    }
}

fn insert_issuer<T>(map: &mut BTreeMap<String, T>, issuer: String, value: T) -> Result<()> {
    crate::validation::validate_non_blank(&issuer, "issuer ID")?;
    match map.entry(issuer) {
        Entry::Vacant(entry) => {
            entry.insert(value);
            Ok(())
        }
        Entry::Occupied(entry) => Err(crate::Error::Validation(format!(
            "duplicate issuer ID '{}'",
            entry.key()
        ))),
    }
}

fn collect_issuers<T>(
    entries: impl IntoIterator<Item = (String, T)>,
) -> Result<BTreeMap<String, T>> {
    let mut map = BTreeMap::new();
    for (issuer, value) in entries {
        insert_issuer(&mut map, issuer, value)?;
    }
    Ok(map)
}

/// Read issuer maps directly from the input stream to reject repeated keys.
pub(in crate::market_data) fn deserialize_issuer_map<'de, D, T>(
    deserializer: D,
) -> std::result::Result<Option<BTreeMap<String, T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    struct IssuerMapVisitor<T>(std::marker::PhantomData<T>);
    impl<'de, T: serde::Deserialize<'de>> serde::de::Visitor<'de> for IssuerMapVisitor<T> {
        type Value = Option<BTreeMap<String, T>>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("null or a map keyed by unique nonblank issuer IDs")
        }

        fn visit_none<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }

        // Internally tagged containers replay a buffered JSON null as unit.
        fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: serde::Deserializer<'de>>(
            self,
            de: D,
        ) -> std::result::Result<Self::Value, D::Error> {
            de.deserialize_map(self)
        }

        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut access: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut map = BTreeMap::new();
            while let Some((issuer, value)) = access.next_entry()? {
                insert_issuer(&mut map, issuer, value).map_err(serde::de::Error::custom)?;
            }
            Ok(Some(map))
        }
    }
    deserializer.deserialize_option(IssuerMapVisitor(std::marker::PhantomData))
}

fn validate_issuer_curves(
    issuer_curves: &Option<BTreeMap<String, Arc<HazardCurve>>>,
    num_constituents: u16,
) -> Result<()> {
    if let Some(curves) = issuer_curves {
        if curves.is_empty() {
            return Err(crate::Error::Validation(
                "issuer_credit_curves must not be empty when provided".to_string(),
            ));
        }
        if curves.len() != usize::from(num_constituents) {
            return Err(crate::Error::Validation(format!(
                "issuer_credit_curves has {} entries; complete coverage requires exactly num_constituents={num_constituents}",
                curves.len()
            )));
        }
    }
    Ok(())
}

fn validate_issuer_recovery_rates(
    issuer_curves: &Option<BTreeMap<String, Arc<HazardCurve>>>,
    issuer_recovery_rates: &Option<BTreeMap<String, f64>>,
) -> Result<()> {
    let Some(recovery_rates) = issuer_recovery_rates else {
        return Ok(());
    };
    let Some(curves) = issuer_curves else {
        return Err(crate::Error::Validation(
            "issuer_recovery_rates requires issuer_credit_curves so issuer IDs are well-defined"
                .to_string(),
        ));
    };

    for (issuer, recovery) in recovery_rates {
        if !curves.contains_key(issuer) {
            return Err(crate::Error::Validation(format!(
                "issuer_recovery_rates contains unknown issuer '{issuer}'"
            )));
        }
        crate::validation::validate_f64_unit_interval(
            *recovery,
            &format!("issuer_recovery_rates[{issuer}]"),
        )?;
    }

    Ok(())
}

fn validate_issuer_weights(
    issuer_curves: &Option<BTreeMap<String, Arc<HazardCurve>>>,
    issuer_weights: &Option<BTreeMap<String, f64>>,
) -> Result<()> {
    let Some(weights) = issuer_weights else {
        return Ok(());
    };
    let Some(curves) = issuer_curves else {
        return Err(crate::Error::Validation(
            "issuer_weights requires issuer_credit_curves so issuer IDs are well-defined"
                .to_string(),
        ));
    };

    if weights.is_empty() {
        return Err(crate::Error::Validation(
            "issuer_weights must not be empty when provided".to_string(),
        ));
    }
    if weights.len() != curves.len() {
        return Err(crate::Error::Validation(format!(
            "issuer_weights has {} entries but issuer_credit_curves has {}; weights must cover every issuer curve exactly once",
            weights.len(),
            curves.len()
        )));
    }
    for (issuer, &weight) in weights {
        if !curves.contains_key(issuer) {
            return Err(crate::Error::Validation(format!(
                "issuer_weights contains unknown issuer '{issuer}'"
            )));
        }
        if !(0.0..=1.0).contains(&weight) {
            return Err(crate::Error::Validation(format!(
                "issuer_weights[{issuer}] must be finite and in [0, 1], got {weight}"
            )));
        }
    }
    let weight_sum = crate::math::summation::neumaier_sum(weights.values().copied())?;
    if (weight_sum - 1.0).abs() > f64::EPSILON {
        return Err(crate::Error::Validation(format!(
            "issuer_weights must sum to 1.0, got {weight_sum}"
        )));
    }

    Ok(())
}

#[cfg(test)]
mod production_credit_audit {
    use super::*;
    use crate::dates::Date;
    use time::Month;

    #[test]
    fn issuer_curves_cover_every_constituent() {
        let base = Date::from_calendar_date(2025, Month::January, 1).expect("date");
        let hazard = Arc::new(
            HazardCurve::builder("A")
                .base_date(base)
                .recovery_rate(0.4)
                .knots([(1.0, 0.02)])
                .day_count(crate::dates::DayCount::Act365F)
                .build()
                .expect("hazard"),
        );
        let correlation = Arc::new(
            BaseCorrelationCurve::builder("BC")
                .knots([(3.0, 0.3), (100.0, 0.3)])
                .build()
                .expect("correlation"),
        );
        let result = CreditIndexData::builder()
            .num_constituents(2)
            .recovery_rate(0.4)
            .index_credit_curve(Arc::clone(&hazard))
            .base_correlation_curve(correlation)
            .issuer_curves(BTreeMap::from([("A".to_owned(), hazard)]))
            .build();
        assert!(result.is_err(), "one issuer must not price a two-name pool");
    }
}
