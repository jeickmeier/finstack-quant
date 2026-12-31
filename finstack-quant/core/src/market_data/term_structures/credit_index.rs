//! Explicit anonymous and named credit pools for tranche pricing.

use super::{BaseCorrelationCurve, hazard_curve::HazardCurve};
use crate::Result;
use std::collections::{BTreeMap, btree_map::Entry};
use std::sync::Arc;

/// Explicit scope of a numeric or fitted correlation curve within one pool.
/// The enclosing index supplies its original exposures, recoveries and hazard roles.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct TrancheCorrelationBinding {
    /// Published index series number.
    pub series: u16,
    /// Published series version, starting at one.
    pub index_version: u16,
    /// Literal contractual maturity before payment-date adjustment.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub maturity: crate::dates::Date,
    /// Market close at which this numeric source was selected or calibrated.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub market_origin: crate::dates::Date,
    /// Ordered quote identities for a fitted curve. Empty only for authored numeric inputs.
    pub quote_ids: Vec<String>,
    /// Canonical digest of the pricing copula, including its fitted-model parameters.
    pub copula_fingerprint: String,
    /// Exact market ID of the selected detachment curve.
    pub curve_id: crate::types::CurveId,
}

/// One issuer's contractual future loss inputs. The key in the roster is its exact ID.
#[derive(Clone, Debug)]
pub struct CreditMember {
    /// Marginal probability source, which can be shared across distinct issuers.
    pub curve: Arc<HazardCurve>,
    /// Fraction of defaulted principal recovered in future defaults.
    pub recovery_rate: f64,
    /// Fraction of original pool notional.
    pub weight: f64,
}

#[derive(Clone, Debug)]
pub(crate) enum Composition {
    Homogeneous {
        num_constituents: u16,
        recovery_rate: f64,
    },
    Named(BTreeMap<String, CreditMember>),
}

/// Validated composite of a credit pool, its index hazard and correlation sources.
#[derive(Clone, Debug)]
pub struct CreditIndexData {
    pub(crate) composition: Composition,
    /// Hazard curve for the index as a whole
    pub(crate) index_credit_curve: Arc<HazardCurve>,
    /// Base correlation curve mapping detachment points to correlations
    pub(crate) base_correlation_curve: Arc<BaseCorrelationCurve>,
    pub(crate) correlation_bindings: Vec<TrancheCorrelationBinding>,
}

impl CreditIndexData {
    /// Create a new credit index data builder.
    #[must_use]
    pub fn builder() -> CreditIndexDataBuilder {
        CreditIndexDataBuilder::default()
    }

    /// Create a [`CreditIndexDataBuilder`] pre-populated with this index's fields.
    /// Changing the original exposures or hazard IDs requires explicit new
    /// correlation selections even for uncalibrated numeric sources.
    #[must_use]
    pub fn to_builder(&self) -> CreditIndexDataBuilder {
        CreditIndexDataBuilder {
            composition: Some(Ok(self.composition.clone())),
            numeric: Vec::new(),
            inherited_exposures: (!self.correlation_bindings.is_empty())
                .then(|| self.exposure_fingerprint()),
            index_credit_curve: Some(Arc::clone(&self.index_credit_curve)),
            correlation_bindings: self.correlation_bindings.clone(),
            base_correlation_curve: Some(Arc::clone(&self.base_correlation_curve)),
        }
    }

    // Risk shocks can change hazard levels and recovery assumptions in
    // place. They must retain the original obligors, weights and hazard roles.
    fn exposure_fingerprint(&self) -> Result<String> {
        let members = self.members().map(|roster| {
            roster
                .iter()
                .map(|(issuer, member)| (issuer, member.curve.id(), member.weight))
                .collect::<Vec<_>>()
        });
        crate::canonical::content_hash(&(
            self.index_credit_curve.id(),
            self.num_constituents(),
            members,
        ))
    }

    /// Identify a fitted dependence model's original pool. Hazard levels and
    /// recoveries may be shocked without changing the portfolio identity.
    ///
    /// # Arguments
    ///
    /// * `index_id` - Exact credit index key in the owning market.
    pub fn get_exposure_fingerprint(&self, index_id: &str) -> Result<String> {
        crate::validation::validate_non_blank(index_id, "credit index ID")?;
        crate::canonical::content_hash(&(index_id, self.exposure_fingerprint()?))
    }

    pub(super) fn fit_fingerprint(
        &self,
        index_id: &str,
        binding: &TrancheCorrelationBinding,
        detachment_points: &[f64],
    ) -> Result<String> {
        crate::canonical::content_hash(&(
            index_id,
            self.exposure_fingerprint()?,
            binding,
            detachment_points,
        ))
    }

    /// Original number of constituents, including named zero-weight members.
    pub fn num_constituents(&self) -> u16 {
        match &self.composition {
            Composition::Homogeneous {
                num_constituents, ..
            } => *num_constituents,
            // Validated at construction. Rebinding cannot change roster size.
            Composition::Named(members) => members.len() as u16,
        }
    }

    /// Common future cash recovery, absent for named pools.
    pub fn recovery_rate(&self) -> Option<f64> {
        match &self.composition {
            Composition::Homogeneous { recovery_rate, .. } => Some(*recovery_rate),
            Composition::Named(_) => None,
        }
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

    /// Authorized numeric and fitted sources. An index without bindings cannot supply a tranche correlation.
    pub fn correlation_bindings(&self) -> &[TrancheCorrelationBinding] {
        &self.correlation_bindings
    }

    /// Complete roster in exact issuer order, absent for anonymous pools.
    pub fn members(&self) -> Option<&BTreeMap<String, CreditMember>> {
        match &self.composition {
            Composition::Homogeneous { .. } => None,
            Composition::Named(members) => Some(members),
        }
    }

    /// Whether the composition is named.
    pub fn has_issuer_curves(&self) -> bool {
        self.members().is_some()
    }

    /// Named issuer identifiers in canonical order, empty for anonymous pools.
    pub fn issuer_ids(&self) -> Vec<String> {
        self.members()
            .into_iter()
            .flat_map(|m| m.keys())
            .cloned()
            .collect()
    }

    fn member(&self, issuer_id: &str) -> Result<&CreditMember> {
        self.members()
            .ok_or_else(|| {
                crate::Error::Validation("homogeneous credit index has no named members".into())
            })?
            .get(issuer_id)
            .ok_or_else(|| {
                crate::Error::Input(crate::InputError::NotFound {
                    id: format!("credit index member '{issuer_id}'"),
                })
            })
    }

    /// Borrow the marginal hazard of a named member.
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Exact case-sensitive key in the named roster.
    pub fn get_issuer_curve(&self, issuer_id: &str) -> Result<&Arc<HazardCurve>> {
        Ok(&self.member(issuer_id)?.curve)
    }

    /// Future cash recovery of a named member as a decimal fraction.
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Exact case-sensitive key in the named roster.
    pub fn get_issuer_recovery(&self, issuer_id: &str) -> Result<f64> {
        Ok(self.member(issuer_id)?.recovery_rate)
    }

    /// Share of original pool notional assigned to a named member.
    ///
    /// # Arguments
    ///
    /// * `issuer_id` - Exact case-sensitive key in the named roster.
    pub fn get_issuer_weight(&self, issuer_id: &str) -> Result<f64> {
        Ok(self.member(issuer_id)?.weight)
    }
}

/// Builder for creating credit index data.
///
/// Choose one homogeneous or named composition and attach the market curves
/// required for tranche pricing.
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
///     .homogeneous(125, 0.4)
///     .index_credit_curve(hazard)
///     .base_correlation_curve(base_corr)
///     .build()
///     .expect("CreditIndexData builder should succeed");
/// assert_eq!(index.num_constituents(), 125);
/// ```
#[derive(Default)]
pub struct CreditIndexDataBuilder {
    composition: Option<Result<Composition>>,
    numeric: Vec<NumericScope>,
    inherited_exposures: Option<Result<String>>,
    index_credit_curve: Option<Arc<HazardCurve>>,
    base_correlation_curve: Option<Arc<BaseCorrelationCurve>>,
    correlation_bindings: Vec<TrancheCorrelationBinding>,
}

struct NumericScope {
    series: u16,
    index_version: u16,
    maturity: crate::dates::Date,
    market_origin: crate::dates::Date,
    copula_fingerprint: String,
}

impl CreditIndexDataBuilder {
    /// Select an anonymous equal-weight pool sharing the index hazard.
    ///
    /// # Arguments
    ///
    /// * `num_constituents` - Positive original number of anonymous names.
    /// * `recovery_rate` - Future cash recovery fraction in [0, 1].
    pub fn homogeneous(mut self, num_constituents: u16, recovery_rate: f64) -> Self {
        self.composition = Some(Ok(Composition::Homogeneous {
            num_constituents,
            recovery_rate,
        }));
        self
    }

    /// Select a named pool with explicit marginal sources, recoveries and exposures.
    ///
    /// # Arguments
    ///
    /// * `members` - One entry per exact nonblank issuer ID. All fractions must
    ///   be in [0, 1] and compensated weights must sum to one within one epsilon.
    pub fn named(mut self, members: impl IntoIterator<Item = (String, CreditMember)>) -> Self {
        self.composition = Some(collect_issuers(members).map(Composition::Named));
        self
    }

    /// Select a named pool with an explicit common recovery and equal weights.
    ///
    /// # Arguments
    ///
    /// * `curves` - Distinct issuer IDs and their marginal hazard sources.
    /// * `recovery_rate` - Future cash recovery fraction in [0, 1] for each issuer.
    pub fn equal_weighted(
        mut self,
        curves: impl IntoIterator<Item = (String, Arc<HazardCurve>)>,
        recovery_rate: f64,
    ) -> Self {
        self.composition = Some(collect_issuers(curves).map(|curves| {
            let count = curves.len();
            Composition::Named(
                curves
                    .into_iter()
                    .map(|(id, curve)| {
                        (
                            id,
                            CreditMember {
                                curve,
                                recovery_rate,
                                weight: 1.0 / count as f64,
                            },
                        )
                    })
                    .collect(),
            )
        }));
        self
    }

    /// Set the index-level credit curve.
    ///
    /// # Arguments
    ///
    /// * `curve` - Shared hazard source for anonymous names and index timing.
    pub fn index_credit_curve(mut self, curve: Arc<HazardCurve>) -> Self {
        self.index_credit_curve = Some(curve);
        self
    }

    /// Set the base correlation curve.
    ///
    /// # Arguments
    ///
    /// * `curve` - Correlation source indexed by percent detachment.
    pub fn base_correlation_curve(mut self, curve: Arc<BaseCorrelationCurve>) -> Self {
        self.base_correlation_curve = Some(curve);
        self
    }

    /// Associate the builder's base curve with an explicitly chosen numeric model.
    /// Repeat for each authorized contract or dependence law.
    ///
    /// # Arguments
    ///
    /// * `series` - Published series of the enclosing index.
    /// * `index_version` - Positive published version within that series.
    /// * `maturity` - Unadjusted contractual maturity date.
    /// * `market_origin` - Selection close before maturity, no later than valuation.
    /// * `copula_fingerprint` - Canonical SHA-256 digest of the complete copula specification.
    pub fn numeric_tranche(
        mut self,
        series: u16,
        index_version: u16,
        maturity: crate::dates::Date,
        market_origin: crate::dates::Date,
        copula_fingerprint: String,
    ) -> Self {
        self.numeric.push(NumericScope {
            series,
            index_version,
            maturity,
            market_origin,
            copula_fingerprint,
        });
        self
    }

    /// Replace all fitted and numeric source elections for this pool.
    ///
    /// # Arguments
    ///
    /// * `bindings` - One market curve per series, version and contractual maturity.
    pub fn correlation_bindings(mut self, bindings: Vec<TrancheCorrelationBinding>) -> Self {
        self.numeric.clear();
        self.inherited_exposures = None;
        self.correlation_bindings = bindings;
        self
    }

    /// Validate composition and binding uniqueness before exposing the index.
    pub fn build(self) -> Result<CreditIndexData> {
        let composition = self.composition.ok_or_else(|| {
            crate::Error::Validation("CreditIndexData requires explicit composition".into())
        })??;
        match &composition {
            Composition::Homogeneous {
                num_constituents,
                recovery_rate,
            } => {
                if *num_constituents == 0 {
                    return Err(crate::Error::Validation(
                        "credit index num_constituents must be greater than zero".into(),
                    ));
                }
                crate::validation::validate_f64_unit_interval(*recovery_rate, "recovery_rate")?;
            }
            Composition::Named(members) => {
                if members.is_empty() {
                    return Err(crate::Error::Validation(
                        "named pool requires 1..=65535 members".into(),
                    ));
                }
                for member in members.values() {
                    crate::validation::validate_f64_unit_interval(
                        member.recovery_rate,
                        "issuer recovery_rate",
                    )?;
                    crate::validation::validate_f64_unit_interval(member.weight, "issuer weight")?;
                }
                let sum = crate::math::summation::neumaier_sum(members.values().map(|m| m.weight))?;
                if (sum - 1.0).abs() > f64::EPSILON {
                    return Err(crate::Error::Validation(format!(
                        "issuer weights must sum to 1.0, got {sum}"
                    )));
                }
            }
        }
        let index_credit_curve = self.index_credit_curve.ok_or_else(|| {
            crate::Error::Validation("CreditIndexData requires index_credit_curve".to_string())
        })?;

        let base_correlation_curve = self.base_correlation_curve.ok_or_else(|| {
            crate::Error::Validation("CreditIndexData requires base_correlation_curve".to_string())
        })?;

        let mut bindings = self.correlation_bindings;
        bindings.extend(
            self.numeric
                .into_iter()
                .map(|scope| TrancheCorrelationBinding {
                    series: scope.series,
                    index_version: scope.index_version,
                    maturity: scope.maturity,
                    market_origin: scope.market_origin,
                    quote_ids: Vec::new(),
                    copula_fingerprint: scope.copula_fingerprint,
                    curve_id: base_correlation_curve.id().clone(),
                }),
        );
        bindings.sort_by(|a, b| {
            (a.series, a.index_version, a.maturity, &a.copula_fingerprint).cmp(&(
                b.series,
                b.index_version,
                b.maturity,
                &b.copula_fingerprint,
            ))
        });
        let mut sources = BTreeMap::new();
        for binding in &bindings {
            let numeric = binding.quote_ids.is_empty();
            let mut quotes = std::collections::BTreeSet::new();
            let previous = sources.insert(&binding.curve_id, (numeric, binding.market_origin));
            if !binding
                .copula_fingerprint
                .strip_prefix("sha256:")
                .is_some_and(|digest| {
                    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
                })
                || binding.index_version == 0
                || binding.curve_id.as_str().trim().is_empty()
                || binding.market_origin >= binding.maturity
                || binding
                    .quote_ids
                    .iter()
                    .any(|q| q.trim().is_empty() || !quotes.insert(q))
                || previous.is_some_and(|(prior_numeric, origin)| {
                    !numeric || !prior_numeric || origin != binding.market_origin
                })
            {
                return Err(crate::Error::Validation(
                    "Invalid or repeated tranche correlation source".into(),
                ));
            }
        }
        if bindings.windows(2).any(|w| {
            (w[0].series, w[0].index_version, w[0].maturity)
                == (w[1].series, w[1].index_version, w[1].maturity)
                && (w[0].curve_id != w[1].curve_id
                    || w[0].copula_fingerprint == w[1].copula_fingerprint)
        }) {
            return Err(crate::Error::Validation(
                "Ambiguous or repeated tranche correlation binding for one series, version and maturity".into(),
            ));
        }
        let data = CreditIndexData {
            correlation_bindings: bindings,
            composition,
            index_credit_curve,
            base_correlation_curve,
        };
        if let Some(original) = self.inherited_exposures
            && original? != data.exposure_fingerprint()?
        {
            return Err(crate::Error::Validation(
                "Changed credit pool cannot inherit tranche correlation bindings".into(),
            ));
        }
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
        if map.len() == usize::from(u16::MAX) {
            return Err(crate::Error::Validation(
                "named credit pool exceeds 65535 members".into(),
            ));
        }
        insert_issuer(&mut map, issuer, value)?;
    }
    Ok(map)
}
