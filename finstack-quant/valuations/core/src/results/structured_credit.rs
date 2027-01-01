//! Structured-credit stochastic pricing results.
//!
//! The deal-level [`StochasticPricingResult`] and per-tranche
//! [`TranchePricingResult`] are the payload of
//! [`ValuationDetails::StructuredCreditStochastic`](crate::results::ValuationDetails);
//! [`StructuredCreditPricingMode`] records how the pass was run and
//! [`TrancheSeniority`] ranks the tranches. They are plain data: the engine
//! that fills them lives with the structured-credit instrument.

use finstack_quant_core::money::Money;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::capture::PricingCapture;
use serde::{Deserialize, Serialize};

/// Discounting basis used to present-value simulated trajectories.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StochasticDiscountingBasis {
    /// Deterministic relative discount factors from the deal's discount curve.
    #[default]
    DeterministicRelativeCurve,
}

/// Probability measure under which collateral trajectories were projected.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StochasticProjectionMeasure {
    /// Physical or scenario collateral assumptions discounted on the deterministic curve.
    #[default]
    PhysicalScenario,
}

finstack_quant_core::wire_fields! {
    /// Stochastic pricing result for a structured credit deal.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct StochasticPricingResult {
        /// Net present value of the deal
        pub npv: Money,

        /// Clean price (percent of the sum of current tranche balances),
        /// absent when matched accrued cashflows are unavailable.
        ///
        /// The deal-level stochastic result carries no per-tranche interest
        /// flows, so accrued cannot be computed here and `clean_price` is
        /// reported as `None` rather than copying `dirty_price`. Use
        /// `tranche_metrics` when an accrued-adjusted clean price is required.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub clean_price: Option<f64>,

        /// Dirty price (percent of the sum of current tranche balances),
        /// including accrued interest; absent when the current note balance is
        /// not positive or the price has not been computed.
        ///
        /// This is the authoritative price: it is the present value of all future
        /// cashflows from the valuation date, which by definition contains the
        /// accrued portion of the next coupon. The face is the notes' current
        /// balance, the same basis as the deterministic `dirty_price` metric,
        /// so a deal whose notes total less than the pool prices near par rather
        /// than at the note-to-pool ratio.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub dirty_price: Option<f64>,

        /// Expected loss (probability-weighted average loss)
        pub expected_loss: Money,

        /// Unexpected loss (loss standard deviation)
        pub unexpected_loss: Money,

        /// Expected shortfall (tail risk metric)
        pub expected_shortfall: Money,

        /// ES confidence level used
        pub es_confidence: f64,

        /// Sample standard error of the mean PV estimate, in the NPV currency.
        ///
        /// Uses Bessel-corrected variance over independent estimators; each
        /// antithetic pair contributes one mean observation.
        pub pv_std_error: f64,

        /// Two-sided 95% Student-t confidence interval for the mean PV, in the
        /// NPV currency, using one fewer degree of freedom than the independent
        /// estimator count. Coverage is approximate for non-Gaussian payoffs.
        pub pv_confidence_interval: (f64, f64),

        /// Number of simulated scenario paths (`2 × pricing_mode.num_paths` with
        /// antithetic pairing, `pricing_mode.num_paths` without).
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub num_paths: usize,

        /// Pricing mode used.
        pub pricing_mode: StructuredCreditPricingMode,

        /// Discounting basis used to present-value simulated trajectories.
        #[serde(default)]
        pub discounting_basis: StochasticDiscountingBasis,

        /// Projection measure under which collateral trajectories were simulated.
        #[serde(default)]
        pub projection_measure: StochasticProjectionMeasure,

        /// Tranche-level results
        pub tranche_results: Vec<TranchePricingResult>,

        /// Fraction of paths on which a collateral draw could not be funded from
        /// the reserve account and that period's principal collections (`0.0`
        /// for pools without draws).
        #[serde(default)]
        pub unfunded_draw_path_fraction: f64,

        /// Mean over paths of the collateral draws funded through the reserve
        /// account and principal collections (revolver utilization increases,
        /// delayed draws and loan-equivalent draws at default).
        pub expected_collateral_draws: Money,

        /// Mean over paths of the draw spread attribution when explicitly
        /// requested (`compute_draw_spread_attribution = true`): the value to
        /// the deal of its revolvers' simulated draws having been made at the
        /// contractual margin instead of each reference path's fair spread.
        /// Absent (`None`) when unrequested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub draw_spread_attribution: Option<Money>,

        /// Standard error of `draw_spread_attribution` in the NPV currency,
        /// from the same independent estimators as `pv_std_error` (antithetic
        /// pairs averaged); absent (`None`) when unrequested.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub draw_spread_attribution_std_error: Option<f64>,

        /// Requested physical paths for direct stochastic prices. Registry
        /// prices attach the same capture once to the outer valuation result.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub capture: Option<Box<PricingCapture>>,
    }

    #[serde(remote = "StochasticPricingResult", deny_unknown_fields)]
    struct StochasticPricingResultWire;
}

impl serde::Serialize for StochasticPricingResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate_owner().map_err(serde::ser::Error::custom)?;
        StochasticPricingResultWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for StochasticPricingResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let result = StochasticPricingResultWire::deserialize(deserializer)?;
        result.validate_owner().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

impl StochasticPricingResult {
    fn validate_owner(&self) -> Result<()> {
        let StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic,
        } = self.pricing_mode;
        if num_paths < 2
            || num_paths.checked_mul(if antithetic { 2 } else { 1 }) != Some(self.num_paths)
        {
            return Err(Error::Validation(
                "structured credit physical count conflicts with the estimator design".into(),
            ));
        }
        let currency = self.npv.currency();
        for amount in [
            self.expected_loss,
            self.unexpected_loss,
            self.expected_shortfall,
            self.expected_collateral_draws,
        ] {
            if amount.currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: amount.currency(),
                });
            }
        }
        if let Some(amount) = self.draw_spread_attribution
            && amount.currency() != currency
        {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: amount.currency(),
            });
        }
        if self.draw_spread_attribution.is_none()
            && self.draw_spread_attribution_std_error.is_some()
        {
            return Err(Error::Validation(
                "draw_spread_attribution_std_error cannot be present without draw_spread_attribution"
                    .into(),
            ));
        }
        if !self.es_confidence.is_finite() || self.es_confidence <= 0.0 || self.es_confidence >= 1.0
        {
            return Err(Error::Validation(format!(
                "structured credit es_confidence must be finite and in (0, 1), got {}",
                self.es_confidence
            )));
        }
        if !self.unfunded_draw_path_fraction.is_finite()
            || !(0.0..=1.0).contains(&self.unfunded_draw_path_fraction)
        {
            return Err(Error::Validation(format!(
                "structured credit unfunded_draw_path_fraction must be finite and in [0, 1], got {}",
                self.unfunded_draw_path_fraction
            )));
        }
        if !self.pv_std_error.is_finite() || self.pv_std_error < 0.0 {
            return Err(Error::Validation(format!(
                "structured credit pv_std_error must be finite and non-negative, got {}",
                self.pv_std_error
            )));
        }
        if let Some(se) = self.draw_spread_attribution_std_error
            && (!se.is_finite() || se < 0.0)
        {
            return Err(Error::Validation(format!(
                "structured credit draw_spread_attribution_std_error must be finite and non-negative, got {se}"
            )));
        }
        let (ci_lo, ci_hi) = self.pv_confidence_interval;
        if !ci_lo.is_finite() || !ci_hi.is_finite() {
            return Err(Error::Validation(
                "structured credit pv_confidence_interval bounds must be finite".into(),
            ));
        }
        if ci_lo > ci_hi {
            return Err(Error::Validation(format!(
                "structured credit pv_confidence_interval lower bound ({ci_lo}) exceeds upper bound ({ci_hi})"
            )));
        }
        for (name, price) in [
            ("clean_price", self.clean_price),
            ("dirty_price", self.dirty_price),
        ] {
            if price.is_some_and(|v| !v.is_finite()) {
                return Err(Error::Validation(format!(
                    "structured credit {name} must be finite when present"
                )));
            }
        }
        let mut seen_tranches =
            std::collections::HashSet::with_capacity(self.tranche_results.len());
        for tranche in &self.tranche_results {
            if tranche.tranche_id.trim().is_empty() {
                return Err(Error::Validation(
                    "structured credit tranche_id must not be empty".into(),
                ));
            }
            if !seen_tranches.insert(tranche.tranche_id.as_str()) {
                return Err(Error::Validation(format!(
                    "duplicate structured credit tranche_id '{}'",
                    tranche.tranche_id
                )));
            }
            for amount in [
                tranche.npv,
                tranche.expected_loss,
                tranche.unexpected_loss,
                tranche.expected_shortfall,
            ] {
                if amount.currency() != currency {
                    return Err(Error::CurrencyMismatch {
                        expected: currency,
                        actual: amount.currency(),
                    });
                }
            }
            if let Some(amount) = tranche.draw_spread_attribution
                && amount.currency() != currency
            {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: amount.currency(),
                });
            }
            if !tranche.attach_pct.is_finite()
                || !tranche.detach_pct.is_finite()
                || tranche.attach_pct < 0.0
                || tranche.detach_pct > 100.0
                || tranche.attach_pct > tranche.detach_pct
            {
                return Err(Error::Validation(format!(
                    "structured credit tranche '{}' subordination [{}, {}] must be finite within [0, 100] with attach <= detach",
                    tranche.tranche_id, tranche.attach_pct, tranche.detach_pct
                )));
            }
            if tranche.price_pct.is_some_and(|v| !v.is_finite()) {
                return Err(Error::Validation(format!(
                    "structured credit tranche '{}' price_pct must be finite when present",
                    tranche.tranche_id
                )));
            }
            tranche.validate_wal(self.num_paths)?;
        }
        if let Some(capture) = &self.capture {
            self.validate_capture(capture)?;
        }
        Ok(())
    }

    // The direct API owns its capture. The registry puts it on ValuationResult.
    pub(super) fn validate_capture(&self, capture: &PricingCapture) -> Result<()> {
        let StructuredCreditPricingMode::MonteCarlo { antithetic, .. } = self.pricing_mode;
        if capture.error.is_none()
            && (capture.path_count() != Some(self.num_paths)
                || capture.paths.as_ref().is_some_and(|data| {
                    data.currency != self.npv.currency()
                        || data.points_per_replicate.is_some()
                        || data
                            .paths
                            .iter()
                            .any(|p| p.antithetic.is_some() != antithetic)
                }))
        {
            return Err(Error::Validation(
                "captured scenarios conflict with structured credit pricing".into(),
            ));
        }
        Ok(())
    }

    /// Create a new pricing result.
    ///
    /// # Arguments
    ///
    /// * `npv` - Deal net present value and result currency.
    /// * `expected_loss` - Probability-weighted expected loss in the result currency.
    /// * `num_paths` - Number of simulated scenario paths.
    /// * `pricing_mode` - Estimator count and antithetic pairing used for pricing.
    pub fn new(
        npv: Money,
        expected_loss: Money,
        num_paths: usize,
        pricing_mode: StructuredCreditPricingMode,
    ) -> Self {
        let currency = npv.currency();
        Self {
            npv,
            clean_price: None,
            dirty_price: None,
            expected_loss,
            unexpected_loss: Money::from((0_i64, currency)),
            expected_shortfall: Money::from((0_i64, currency)),
            es_confidence: 0.95,
            pv_std_error: 0.0,
            pv_confidence_interval: (0.0, 0.0),
            num_paths,
            pricing_mode,
            discounting_basis: StochasticDiscountingBasis::DeterministicRelativeCurve,
            projection_measure: StochasticProjectionMeasure::PhysicalScenario,
            tranche_results: Vec::new(),
            unfunded_draw_path_fraction: 0.0,
            expected_collateral_draws: Money::from((0_i64, currency)),
            draw_spread_attribution: None,
            draw_spread_attribution_std_error: None,
            capture: None,
        }
    }

    /// Set unexpected loss.
    pub fn with_unexpected_loss(mut self, ul: Money) -> Self {
        self.unexpected_loss = ul;
        self
    }

    /// Set expected shortfall.
    pub fn with_expected_shortfall(mut self, es: Money, confidence: f64) -> Self {
        self.expected_shortfall = es;
        self.es_confidence = confidence;
        self
    }

    /// Project per-tranche pricing measures in stored tranche order.
    ///
    /// Columns preserve the tranche identifiers and canonical seniority
    /// labels, followed by the stored value, price, loss, subordination,
    /// life, principal path count and draw spread attribution.
    /// Monetary columns use the stored currency-unit magnitudes. Prices
    /// and subordination use percentages, and weighted-average life uses
    /// years. Columns are nullable, with non-finite numeric values as nulls.
    ///
    /// # Errors
    ///
    /// Returns an error if a principal path count exceeds `i64` or the
    /// projected columns fail table-envelope validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let tranches = &self.tranche_results;
        for row in tranches {
            row.validate_wal(self.num_paths)?;
        }
        let strings = |name, read: fn(&TranchePricingResult) -> String| {
            TableColumn::new(
                name,
                TableColumnData::NullableString(
                    tranches.iter().map(|row| Some(read(row))).collect(),
                ),
            )
        };
        let numeric = |name, read: fn(&TranchePricingResult) -> f64| {
            TableColumn::new(
                name,
                TableColumnData::NullableFloat64(
                    tranches
                        .iter()
                        .map(|row| {
                            let value = read(row);
                            value.is_finite().then_some(value)
                        })
                        .collect(),
                ),
            )
        };
        let paths_with_principal = tranches
            .iter()
            .map(|tranche| {
                let count = tranche.paths_with_principal;
                i64::try_from(count).map(Some).map_err(|_| {
                    Error::Validation(format!(
                        "column 'paths_with_principal' expected int64 or null, got {count}"
                    ))
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let columns = vec![
            strings("tranche_id", |row| row.tranche_id.clone()),
            strings("seniority", |row| row.seniority.to_string()),
            numeric("npv", |row| row.npv.amount()),
            TableColumn::new(
                "price_pct",
                TableColumnData::NullableFloat64(
                    tranches
                        .iter()
                        .map(|row| row.price_pct.filter(|v| v.is_finite()))
                        .collect(),
                ),
            ),
            numeric("expected_loss", |row| row.expected_loss.amount()),
            numeric("unexpected_loss", |row| row.unexpected_loss.amount()),
            numeric("expected_shortfall", |row| row.expected_shortfall.amount()),
            numeric("attach_pct", |row| row.attach_pct),
            numeric("detach_pct", |row| row.detach_pct),
            TableColumn::new(
                "wal",
                TableColumnData::NullableFloat64(tranches.iter().map(|row| row.wal).collect()),
            ),
            TableColumn::new(
                "paths_with_principal",
                TableColumnData::NullableInt64(paths_with_principal),
            ),
            numeric("principal_path_fraction", |row| row.principal_path_fraction),
            TableColumn::new(
                "draw_spread_attribution",
                TableColumnData::NullableFloat64(
                    tranches
                        .iter()
                        .map(|row| {
                            row.draw_spread_attribution
                                .map(|m| m.amount())
                                .filter(|v| v.is_finite())
                        })
                        .collect(),
                ),
            ),
        ];
        TableEnvelope::new(columns, Default::default())
    }
}

/// Tranche-level pricing result.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TranchePricingResult {
    /// Tranche identifier
    pub tranche_id: String,

    /// Tranche seniority level.
    pub seniority: TrancheSeniority,

    /// Net present value
    pub npv: Money,

    /// Mean present value as a percent of the tranche's current balance at
    /// the valuation date (100 = par); absent when the balance is zero or the
    /// price has not been computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_pct: Option<f64>,

    /// Expected loss
    pub expected_loss: Money,

    /// Unexpected loss
    pub unexpected_loss: Money,

    /// Expected shortfall
    pub expected_shortfall: Money,

    /// Attachment point in percent of the capital structure (0 = first loss).
    pub attach_pct: f64,

    /// Detachment point in percent of the capital structure (100 = most senior).
    pub detach_pct: f64,

    /// Mean ACT/365F life of repaid par on contributing paths, absent
    /// when no path contains an eligible principal repayment.
    pub wal: Option<f64>,

    /// Number of simulated paths on which the tranche received any
    /// principal (the paths `wal` averages over).
    #[serde(with = "finstack_quant_core::wire::count")]
    #[schemars(with = "u32")]
    pub paths_with_principal: usize,

    /// Fraction of physical paths contributing to WAL, in [0, 1].
    pub principal_path_fraction: f64,

    /// This tranche's share of the deal's draw spread attribution when
    /// requested: the mean over paths of its present value on the actual run
    /// less that on the counterfactual run where revolver draws accrue at
    /// their fair spread. Absent (`None`) when unrequested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_spread_attribution: Option<Money>,
}

impl TranchePricingResult {
    /// Create a new tranche pricing result.
    ///
    /// # Arguments
    ///
    /// * `tranche_id` - Stable identifier of the priced tranche.
    /// * `seniority` - Canonical typed seniority serialized in snake_case.
    /// * `npv` - Tranche net present value and result currency.
    pub fn new(tranche_id: String, seniority: TrancheSeniority, npv: Money) -> Self {
        let currency = npv.currency();
        Self {
            tranche_id,
            seniority,
            npv,
            price_pct: None,
            expected_loss: Money::from((0_i64, currency)),
            unexpected_loss: Money::from((0_i64, currency)),
            expected_shortfall: Money::from((0_i64, currency)),
            attach_pct: 0.0,
            detach_pct: 100.0,
            wal: None,
            principal_path_fraction: 0.0,
            paths_with_principal: 0,
            draw_spread_attribution: None,
        }
    }

    /// Set the price as a percent of the tranche's current balance.
    ///
    /// # Arguments
    ///
    /// * `price_pct` - Mean present value over the current balance, times 100.
    pub fn with_price_pct(mut self, price_pct: Option<f64>) -> Self {
        self.price_pct = price_pct;
        self
    }

    /// Set the tranche's share of the deal draw spread attribution.
    ///
    /// # Arguments
    ///
    /// * `attribution` - Tranche draw spread attribution in deal currency, or
    ///   `None` when unrequested.
    pub fn with_draw_spread_attribution(mut self, attribution: Option<Money>) -> Self {
        self.draw_spread_attribution = attribution;
        self
    }

    /// Set attachment and detachment points.
    ///
    /// # Arguments
    ///
    /// * `attach_pct` - Attachment point in percent of the capital structure.
    /// * `detach_pct` - Detachment point in percent of the capital structure.
    pub fn with_subordination(mut self, attach_pct: f64, detach_pct: f64) -> Self {
        self.attach_pct = attach_pct;
        self.detach_pct = detach_pct;
        self
    }

    /// Set risk metrics.
    pub fn with_risk_metrics(
        mut self,
        expected_loss: Money,
        unexpected_loss: Money,
        expected_shortfall: Money,
    ) -> Self {
        self.expected_loss = expected_loss;
        self.unexpected_loss = unexpected_loss;
        self.expected_shortfall = expected_shortfall;
        self
    }

    /// Set conditional life together with its physical-path coverage.
    ///
    /// # Arguments
    ///
    /// * `wal` - Mean ACT/365F years weighted by retired par within each contributing path,
    ///   absent only when there are no such paths.
    /// * `paths` - Physical paths with an eligible positive repayment.
    /// * `total_paths` - Positive count of all physical paths, including antithetic partners.
    pub fn with_wal(mut self, wal: Option<f64>, paths: usize, total_paths: usize) -> Result<Self> {
        if total_paths == 0 {
            return Err(Error::Validation(
                "WAL needs a positive physical path count".into(),
            ));
        }
        self.wal = wal;
        self.paths_with_principal = paths;
        self.principal_path_fraction = paths as f64 / total_paths as f64;
        self.validate_wal(total_paths)?;
        Ok(self)
    }

    fn validate_wal(&self, total_paths: usize) -> Result<()> {
        if self.paths_with_principal > total_paths
            || self.wal.is_some() != (self.paths_with_principal > 0)
            || self
                .wal
                .is_some_and(|years| !years.is_finite() || years < 0.)
            || self.principal_path_fraction.to_bits()
                != (self.paths_with_principal as f64 / total_paths as f64).to_bits()
        {
            return Err(Error::Validation(
                "tranche WAL and contributing path coverage disagree".into(),
            ));
        }
        Ok(())
    }
}

/// Stochastic pricing mode.
///
/// Monte Carlo is the only engine: each scenario path draws its monthly
/// systematic factors from a seeded Philox substream and runs the full deal
/// waterfall. The mode is echoed on
/// [`StochasticPricingResult::pricing_mode`]
/// so a result records the estimator count it was produced with.
///
/// Test coverage:
/// `tests/instruments/structured_credit/unit/{stochastic_pricing_tests,stochastic_tranche_pv_tests}`
/// plus the convergence tests.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StructuredCreditPricingMode {
    /// Monte Carlo pricing with a specified number of independent estimators.
    MonteCarlo {
        /// Number of independent estimators; must be at least two to estimate
        /// sampling uncertainty. With `antithetic` each estimator averages a
        /// `(Z, -Z)` pair, so the engine prices `2 × num_paths` scenario paths.
        /// Sample standard error and the Student-t interval use this estimator
        /// count, with `num_paths - 1` degrees of freedom.
        #[serde(with = "finstack_quant_core::wire::count")]
        #[schemars(with = "u32", range(min = 2))]
        num_paths: usize,
        /// Pair each estimator's path with its sign-flipped mirror.
        antithetic: bool,
    },
}

impl StructuredCreditPricingMode {
    /// Create an antithetic Monte Carlo pricing mode.
    ///
    /// # Arguments
    ///
    /// * `num_paths` - Number of independent antithetic estimators (must be at
    ///   least 2 to estimate sampling uncertainty); the engine simulates
    ///   `2 × num_paths` scenario paths.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `num_paths < 2`.
    pub fn monte_carlo(num_paths: usize) -> finstack_quant_core::Result<Self> {
        finstack_quant_core::validation::require_with(num_paths >= 2, || {
            format!(
                "StructuredCreditPricingMode::monte_carlo requires at least 2 estimators, got {num_paths}"
            )
        })?;
        Ok(StructuredCreditPricingMode::MonteCarlo {
            num_paths,
            antithetic: true,
        })
    }
}

/// Tranche seniority levels
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
pub enum TrancheSeniority {
    /// Most senior debt tranche
    Senior = 0,
    /// Mezzanine debt tranches
    Mezzanine = 1,
    /// Subordinated debt tranches
    Subordinated = 2,
    /// Equity/first loss piece
    Equity = 3,
}

impl core::fmt::Display for TrancheSeniority {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            TrancheSeniority::Senior => write!(f, "senior"),
            TrancheSeniority::Mezzanine => write!(f, "mezzanine"),
            TrancheSeniority::Subordinated => write!(f, "subordinated"),
            TrancheSeniority::Equity => write!(f, "equity"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;

    #[test]
    fn test_stochastic_result_creation() {
        let currency = Currency::USD;
        let npv = Money::from((1_000_000_i64, currency));
        let el = Money::from((50_000_i64, currency));

        let result = StochasticPricingResult::new(
            npv,
            el,
            1000,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 1000,
                antithetic: false,
            },
        );

        assert_eq!(result.num_paths, 1000);
        assert_eq!(result.clean_price, None);
        assert_eq!(result.dirty_price, None);
        assert!(result.expected_loss.amount() > 0.0);
    }

    #[test]
    fn validate_owner_enforces_currency_ci_order_and_tranche_invariants() {
        let usd = Currency::USD;
        let eur = Currency::EUR;
        let base = || {
            StochasticPricingResult::new(
                Money::from((100_i64, usd)),
                Money::from((10_i64, usd)),
                4,
                StructuredCreditPricingMode::monte_carlo(2).unwrap(),
            )
        };

        // Cross-currency deal fields
        let mut r = base();
        r.expected_loss = Money::from((10_i64, eur));
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.draw_spread_attribution = Some(Money::from((0_i64, eur)));
        assert!(serde_json::to_value(&r).is_err());

        // Cross-currency tranche field
        let mut r = base();
        r.tranche_results.push(TranchePricingResult::new(
            "A".to_string(),
            TrancheSeniority::Senior,
            Money::from((100_i64, eur)),
        ));
        assert!(serde_json::to_value(&r).is_err());

        // Inverted CI bounds, half-NaN CI, and all-NaN CI
        let mut r = base();
        r.pv_confidence_interval = (120.0, 80.0);
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.pv_confidence_interval = (f64::NAN, 80.0);
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.pv_confidence_interval = (f64::NAN, f64::NAN);
        assert!(serde_json::to_value(&r).is_err());

        // Negative and NaN standard errors
        let mut r = base();
        r.pv_std_error = -1.0;
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.pv_std_error = f64::NAN;
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.draw_spread_attribution = Some(Money::from((0_i64, usd)));
        r.draw_spread_attribution_std_error = Some(-0.1);
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.draw_spread_attribution = Some(Money::from((0_i64, usd)));
        r.draw_spread_attribution_std_error = Some(f64::NAN);
        assert!(serde_json::to_value(&r).is_err());

        // Deserialization restore-path rejects corrupted wire payloads
        let mut with_attr = base();
        with_attr.draw_spread_attribution = Some(Money::from((0_i64, usd)));
        with_attr.draw_spread_attribution_std_error = Some(0.0);
        let valid_wire = serde_json::to_value(with_attr).expect("serialize valid base");
        for (pointer, bad) in [
            ("/pv_std_error", serde_json::json!(-0.5)),
            ("/pv_std_error", serde_json::json!(null)),
            (
                "/draw_spread_attribution_std_error",
                serde_json::json!(-0.1),
            ),
            ("/pv_confidence_interval", serde_json::json!([120.0, 80.0])),
            ("/pv_confidence_interval", serde_json::json!([null, null])),
            ("/expected_loss/currency", serde_json::json!("EUR")),
            ("/es_confidence", serde_json::json!(1.0)),
        ] {
            let mut raw = valid_wire.clone();
            *raw.pointer_mut(pointer).unwrap() = bad;
            assert!(
                serde_json::from_value::<StochasticPricingResult>(raw).is_err(),
                "restore path must reject {pointer}"
            );
        }

        // Invalid probability domains
        let mut r = base();
        r.es_confidence = 1.0;
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.unfunded_draw_path_fraction = 1.1;
        assert!(serde_json::to_value(&r).is_err());

        // Duplicate tranche IDs and invalid subordination
        let mut r = base();
        let t = || {
            TranchePricingResult::new(
                "A".to_string(),
                TrancheSeniority::Senior,
                Money::from((50_i64, usd)),
            )
        };
        r.tranche_results.push(t());
        r.tranche_results.push(t());
        assert!(serde_json::to_value(&r).is_err());

        let mut r = base();
        r.tranche_results.push(t().with_subordination(80.0, 20.0));
        assert!(serde_json::to_value(&r).is_err());
    }

    #[test]
    fn structured_credit_capture_checks_the_physical_population_at_both_boundaries() {
        use crate::results::{ValuationDetails, ValuationResult};
        use finstack_quant_models::capture::{CapturedPath, PathRecorder, PathRequest};
        use time::macros::date;

        let value = Money::from((100_i64, Currency::USD));
        let mut result = StochasticPricingResult::new(
            value,
            Money::from((1_i64, Currency::USD)),
            8,
            StructuredCreditPricingMode::monte_carlo(4).unwrap(),
        );
        let mut recorder = PathRecorder::new(
            PathRequest::sample(1, 31),
            8,
            Currency::USD,
            "structured_credit",
            &["pool_balance"],
        )
        .unwrap();
        for id in 0..8 {
            let mut path = CapturedPath::new(id);
            path.pair(id / 2, id % 2 == 1);
            path.point(0., &[100.], None);
            path.point(1., &[0.], None);
            recorder.push(path);
        }
        let capture = recorder.finish();
        assert!(capture.paths.is_some());
        result.capture = Some(Box::new(capture));
        let valid = serde_json::to_value(&result).unwrap();
        assert!(serde_json::from_value::<StochasticPricingResult>(valid.clone()).is_ok());
        for (pointer, value) in [
            ("/num_paths", serde_json::json!(4)),
            ("/npv/currency", serde_json::json!("CAD")),
            (
                "/pricing_mode/monte_carlo/antithetic",
                serde_json::json!(false),
            ),
        ] {
            let mut raw = valid.clone();
            *raw.pointer_mut(pointer).unwrap() = value;
            assert!(
                serde_json::from_value::<StochasticPricingResult>(raw).is_err(),
                "{pointer}"
            );
        }
        result.capture = Some(Box::new(PricingCapture {
            streamed_paths: 8,
            ..Default::default()
        }));
        let mut bad = serde_json::to_value(&result).unwrap();
        bad["capture"]["streamed_paths"] = 4.into();
        assert!(serde_json::from_value::<StochasticPricingResult>(bad).is_err());
        let mut outer = ValuationResult::stamped("deal", date!(2026 - 01 - 15), value);
        outer.capture = result.capture.take().map(|capture| *capture);
        outer.details = Some(ValuationDetails::StructuredCreditStochastic(result));
        let mut bad = serde_json::to_value(&outer).unwrap();
        bad["capture"]["streamed_paths"] = 4.into();
        assert!(serde_json::from_value::<ValuationResult>(bad).is_err());
        outer.capture.as_mut().unwrap().streamed_paths = 4;
        assert!(serde_json::to_value(outer).is_err());
    }

    #[test]
    fn test_tranche_result_creation() {
        let currency = Currency::USD;
        let npv = Money::from((100_000_i64, currency));

        let tranche = TranchePricingResult::new("A".to_string(), TrancheSeniority::Senior, npv)
            .with_subordination(20.0, 100.0);

        assert_eq!(
            serde_json::to_value(&tranche).expect("serialize")["seniority"],
            "senior"
        );
    }

    #[test]
    fn wal_coverage_uses_physical_paths_and_rejects_inconsistent_reports() {
        let usd = Money::from((100_i64, Currency::USD));
        let tranche = || TranchePricingResult::new("A".to_string(), TrancheSeniority::Senior, usd);
        let mut result = StochasticPricingResult::new(
            usd,
            Money::zero(Currency::USD),
            4,
            StructuredCreditPricingMode::monte_carlo(2).unwrap(),
        );
        let no_life = tranche().with_wal(None, 0, 4).unwrap();
        assert_eq!(no_life.wal, None);
        assert_eq!(no_life.principal_path_fraction, 0.0);
        assert!(tranche().with_wal(None, 1, 4).is_err());
        assert!(tranche().with_wal(Some(1.0), 0, 4).is_err());
        assert!(tranche().with_wal(Some(1.0), 5, 4).is_err());
        assert!(tranche().with_wal(Some(-1.0), 1, 4).is_err());
        let row = tranche().with_wal(Some(1.0), 1, 4).unwrap();
        assert_eq!(row.principal_path_fraction, 0.25);
        result.tranche_results.push(row);
        let mut wire = serde_json::to_value(&result).unwrap();
        wire["tranche_results"][0]["principal_path_fraction"] = serde_json::json!(0.5);
        assert!(serde_json::from_value::<StochasticPricingResult>(wire).is_err());
        result.tranche_results[0].wal = None;
        assert!(result.to_table().is_err());
        assert!(serde_json::to_value(&result).is_err());
    }

    #[test]
    fn test_builder_pattern() {
        let currency = Currency::USD;
        let npv = Money::from((1_000_000_i64, currency));
        let el = Money::from((50_000_i64, currency));
        let ul = Money::from((75_000_i64, currency));
        let es = Money::from((100_000_i64, currency));

        let result = StochasticPricingResult::new(
            npv,
            el,
            1000,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 500,
                antithetic: true,
            },
        )
        .with_unexpected_loss(ul)
        .with_expected_shortfall(es, 0.99);

        assert!(result.unexpected_loss.amount() > 0.0);
        assert!((result.es_confidence - 0.99).abs() < 1e-10);
    }

    #[test]
    fn monte_carlo_mode_validates_minimum_estimators() {
        assert!(StructuredCreditPricingMode::monte_carlo(0).is_err());
        assert!(StructuredCreditPricingMode::monte_carlo(1).is_err());
        let mode = StructuredCreditPricingMode::monte_carlo(2).expect("2 estimators allowed");
        assert_eq!(
            mode,
            StructuredCreditPricingMode::MonteCarlo {
                num_paths: 2,
                antithetic: true,
            }
        );
    }

    #[test]
    // schema-rejection-test
    fn structured_credit_result_types_reject_unknown_fields() {
        let currency = Currency::USD;
        let mut deal_json = serde_json::to_value(StochasticPricingResult::new(
            Money::from((1_000_i64, currency)),
            Money::from((10_i64, currency)),
            100,
            StructuredCreditPricingMode::monte_carlo(50).expect("valid"),
        ))
        .expect("serialize");
        deal_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<StochasticPricingResult>(deal_json).is_err());

        let mut tranche_json = serde_json::to_value(TranchePricingResult::new(
            "A".to_string(),
            TrancheSeniority::Senior,
            Money::from((500_i64, currency)),
        ))
        .expect("serialize");
        tranche_json["unexpected"] = serde_json::json!(1);
        assert!(serde_json::from_value::<TranchePricingResult>(tranche_json).is_err());
    }

    #[test]
    // schema-rejection-test
    fn draw_spread_attribution_table_and_wire_reject_legacy_option_cost_name() {
        let currency = Currency::USD;
        let mut result = StochasticPricingResult::new(
            Money::from((1_000_i64, currency)),
            Money::from((10_i64, currency)),
            100,
            StructuredCreditPricingMode::monte_carlo(50).expect("valid"),
        );
        result.draw_spread_attribution = Some(Money::from((12_i64, currency)));
        result.tranche_results.push(
            TranchePricingResult::new(
                "A".to_string(),
                TrancheSeniority::Senior,
                Money::from((500_i64, currency)),
            )
            .with_draw_spread_attribution(Some(Money::from((5_i64, currency)))),
        );
        let table = result.to_table().expect("table");
        assert!(table.column("draw_spread_attribution").is_some());
        assert!(table.column("draw_option_cost").is_none());

        let mut legacy_deal = serde_json::to_value(&result).expect("serialize");
        let map = legacy_deal.as_object_mut().expect("object");
        let val = map.remove("draw_spread_attribution").expect("present");
        map.insert("draw_option_cost".to_string(), val);
        assert!(serde_json::from_value::<StochasticPricingResult>(legacy_deal).is_err());
    }
}
