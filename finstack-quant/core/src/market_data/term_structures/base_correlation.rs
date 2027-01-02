//! Base correlation curves for CDO and CDS tranche pricing.
//!
//! Base correlation is a market-standard model for pricing credit index tranches
//! (CDX, iTraxx). It represents the implied correlation of each tranche with a
//! notional equity tranche (0% attachment), providing a one-factor framework for
//! quoting tranches across different attachment/detachment points.
//!
//! # Financial Concept
//!
//! Base correlation maps detachment points to implied correlations:
//! ```text
//! For a tranche [K₁, K₂]:
//! - Price [0, K₂] tranche using base correlation β(K₂)
//! - Price [0, K₁] tranche using base correlation β(K₁)
//! - Tranche price = Price[0,K₂] - Price[0,K₁]
//!   ```
//!
//! # Why Base Correlation?
//!
//! Base correlation provides an interpolatable market quotation for equity
//! tranches. Correlation often increases with detachment, but that shape alone
//! does not imply arbitrage-free prices. Pricing must also check expected-loss
//! consistency under the portfolio default and recovery assumptions.
//!
//! # Market Construction
//!
//! Base correlation curves are calibrated from:
//! - **Tranche spreads**: Market quotes for standardized tranches (0-3%, 3-7%, etc.)
//! - **Index CDS**: Par spread for the underlying credit index
//! - **Recovery assumptions**: Typically 40% for senior unsecured
//! - **Copula model**: Usually one-factor Gaussian copula
//!
//! # Use Cases
//!
//! - **CDO tranche pricing**: Synthetic CDOs on credit indices
//! - **Bespoke tranche pricing**: Custom attachment/detachment points
//! - **Index tranche trading**: CDX/iTraxx tranche strategies
//! - **Correlation trading**: Long/short different tranches
//!
//! # Examples
//!
//! ```rust
//! use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
//!
//! let curve = BaseCorrelationCurve::builder("CDX.NA.IG.42_5Y")
//!     .knots(vec![(3.0, 0.25), (7.0, 0.45), (10.0, 0.60)])
//!     .build()
//!     .expect("BaseCorrelationCurve builder should succeed");
//! assert!(curve.get_correlation(5.0).expect("valid detachment") > 0.25);
//! ```
//!
//! # References
//!
//! - **Base Correlation Framework**:
//!   - McGinty, L., Beinstein, E., Ahluwalia, R., & Watts, M. (2004). "Introducing
//!   Base Correlations." JPMorgan Credit Derivatives Strategy.
//! - O'Kane, D., & Livesey, M. (2004). "Base Correlation Explained." Lehman Brothers
//!   Quantitative Credit Research Quarterly, Q1 2004. `docs/REFERENCES.md#o-kane-2008`
//!
//! - **Copula Models**:
//! - Li, D. X. (2000). "On Default Correlation: A Copula Function Approach."
//!   *Journal of Fixed Income*, 9(4), 43-54. `docs/REFERENCES.md#li-2000-gaussian-copula`
//!   - Hull, J., & White, A. (2004). "Valuation of a CDO and an nth to Default CDS
//!   Without Monte Carlo Simulation." *Journal of Derivatives*, 12(2), 8-23.
//!
//! - **Textbooks**:
//! - O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit Derivatives*.
//!   Wiley Finance. Chapters 6-8 (Tranche pricing and base correlation). `docs/REFERENCES.md#o-kane-2008`

use super::{CreditIndexData, TrancheCorrelationBinding};
use crate::InputError;
use crate::Result;
use crate::market_data::bumps::{BumpMode, BumpSpec, BumpUnits, Bumpable};
use crate::math::interp::{ExtrapolationPolicy, InterpStyle, Interpolator};
use crate::types::{CurveId, TrancheStrike};

/// Shape diagnostics for a base correlation curve.
///
/// Reports each literal decrease in quoted correlation and endpoint presence.
/// A monotonic correlation curve can still imply negative tranche expected
/// losses. This report does not establish absence of financial arbitrage.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CorrelationShapeReport {
    /// Whether each correlation is at least as high as its predecessor.
    pub is_monotonic: bool,
    /// Every adjacent pair whose correlation decreases.
    pub violations: Vec<CorrelationShapeViolation>,
    /// Whether the source includes an exact zero correlation.
    pub has_zero: bool,
    /// Whether the source includes an exact unit correlation.
    pub has_one: bool,
    /// Largest decrease in decimal correlation units, or zero when none exists.
    pub max_violation_magnitude: f64,
}

/// An adjacent-knot decrease in a base correlation curve.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrelationShapeViolation {
    /// Lower detachment point in percent of portfolio notional.
    pub k1: f64,
    /// Decimal correlation at the lower detachment point.
    pub corr1: f64,
    /// Higher detachment point in percent of portfolio notional.
    pub k2: f64,
    /// Decimal correlation at the higher detachment point.
    pub corr2: f64,
}

impl CorrelationShapeViolation {
    /// Return the decrease in decimal correlation units.
    pub fn magnitude(&self) -> f64 {
        self.corr1 - self.corr2
    }
}

impl core::fmt::Display for CorrelationShapeViolation {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "Non-monotonic: β({:.1}%) = {:.4} > β({:.1}%) = {:.4}",
            self.k1, self.corr1, self.k2, self.corr2
        )
    }
}

/// Base correlation curve for CDO/CDS index tranche pricing.
///
/// Maps tranche detachment points (in percent) to implied base correlations
/// used in one-factor Gaussian copula models. Base correlation is the market
/// standard for quoting credit index tranches (CDX, iTraxx).
///
/// # Model
///
/// Base correlation β(K) is defined such that:
/// ```text
/// Price of [0, K] tranche = f(β(K), other parameters)
///
/// For tranche [K₁, K₂]:
/// Tranche value = Price[0,K₂](β(K₂)) - Price[0,K₁](β(K₁))
/// ```
///
/// # Interpolation
///
/// - Linear interpolation between quoted detachment points
/// - Flat extrapolation beyond curve boundaries
/// - Correlation shape is diagnostic only; decreasing curves remain representable
///
/// # Invariants
///
/// - Detachment points are finite, strictly increasing, and within `[0, 100]`
/// - Correlations are finite and within `[0, 1]`
/// - Immutable nodes and cached interpolation always describe the same curve
///
/// Quote changes require rebuilding the curve; callers cannot mutate its cache inputs.
///
/// ```compile_fail
/// use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
/// let mut curve = BaseCorrelationCurve::builder("CDX")
///     .knots([(3.0, 0.25), (7.0, 0.45)]).build().unwrap();
/// curve.correlations[0] = 0.40;
/// ```
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawBaseCorrelationCurve", into = "RawBaseCorrelationCurve")]
pub struct BaseCorrelationCurve {
    /// Curve identifier (typically index name + maturity)
    id: CurveId,
    /// Detachment points in percent (e.g., 3.0 for a 0-3% tranche)
    detachment_points: Vec<f64>,
    /// Base correlation values corresponding to each detachment point
    correlations: Vec<f64>,
    /// Original calibration scope, retained when its market index is unbound.
    fit_fingerprint: Option<String>,
    /// Interpolator for base correlations
    interp: Option<Interpolator>,
}

#[derive(serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawBaseCorrelationCurve {
    id: CurveId,
    detachment_points: Vec<f64>,
    correlations: Vec<f64>,
    /// Canonical digest of the index, original exposures and fitted quote binding.
    #[serde(skip_serializing_if = "Option::is_none")]
    fit_fingerprint: Option<String>,
}

impl From<BaseCorrelationCurve> for RawBaseCorrelationCurve {
    fn from(curve: BaseCorrelationCurve) -> Self {
        RawBaseCorrelationCurve {
            id: curve.id,
            detachment_points: curve.detachment_points,
            correlations: curve.correlations,
            fit_fingerprint: curve.fit_fingerprint,
        }
    }
}

impl TryFrom<RawBaseCorrelationCurve> for BaseCorrelationCurve {
    type Error = crate::Error;

    fn try_from(raw: RawBaseCorrelationCurve) -> crate::Result<Self> {
        if raw.detachment_points.len() != raw.correlations.len() {
            return Err(crate::Error::Validation(format!(
                "Base correlation curve '{}': detachment_points length {} does not match correlations length {}",
                raw.id,
                raw.detachment_points.len(),
                raw.correlations.len()
            )));
        }
        let points: Vec<(f64, f64)> = raw
            .detachment_points
            .iter()
            .copied()
            .zip(raw.correlations.iter().copied())
            .collect();

        let mut curve = BaseCorrelationCurve::builder(raw.id)
            .knots(points)
            .build()?;
        if let Some(digest) = raw.fit_fingerprint {
            if !digest
                .strip_prefix("sha256:")
                .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(crate::Error::Validation(
                    "Invalid tranche fit fingerprint".into(),
                ));
            }
            curve.fit_fingerprint = Some(digest);
        }
        Ok(curve)
    }
}

impl BaseCorrelationCurve {
    /// Create a new base correlation curve builder.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique market-data identifier used to register and look up the curve.
    #[must_use]
    pub fn builder(id: impl Into<CurveId>) -> BaseCorrelationCurveBuilder {
        BaseCorrelationCurveBuilder {
            id: id.into(),
            points: Vec::new(),
        }
    }

    /// Record the original pool and quote identity on a newly calibrated curve.
    /// The identity survives scenario shocks and removal of the index binding.
    /// Callers attest that the fit passed repricing before attaching this scope.
    ///
    /// # Arguments
    ///
    /// * `index_id` - Exact market identifier of the calibrated credit index.
    /// * `index` - Original obligors, notional weights and hazard roles used by the fit.
    /// * `binding` - Fitted contract, dependence law, origin and exactly one quote ID
    ///   per strictly interior detachment point in ascending order.
    pub fn with_tranche_fit(
        mut self,
        index_id: &str,
        index: &CreditIndexData,
        binding: &TrancheCorrelationBinding,
    ) -> Result<Self> {
        if self.fit_fingerprint.is_some()
            || index_id.trim().is_empty()
            || self.id != binding.curve_id
            || binding.quote_ids.len() != self.len()
            || self
                .detachment_points
                .iter()
                .any(|&point| point <= 0.0 || point >= 100.0)
        {
            return Err(crate::Error::Validation(
                "A tranche fit requires a new matching curve, credit index and one quote ID per detachment".into(),
            ));
        }
        self.fit_fingerprint =
            Some(index.fit_fingerprint(index_id, binding, &self.detachment_points)?);
        Ok(self)
    }

    /// Original calibration identity for matching a trial against its prepared
    /// source. Numeric inputs and unpublished solver trials have no fit identity.
    #[must_use]
    pub fn get_fit_fingerprint(&self) -> Option<&str> {
        self.fit_fingerprint.as_deref()
    }

    pub(crate) fn validate_binding(
        &self,
        index_id: &str,
        index: &CreditIndexData,
        binding: &TrancheCorrelationBinding,
    ) -> Result<()> {
        let expected = (!binding.quote_ids.is_empty())
            .then(|| index.fit_fingerprint(index_id, binding, &self.detachment_points))
            .transpose()?;
        if self.fit_fingerprint != expected
            || (expected.is_some() && binding.quote_ids.len() != self.len())
        {
            return Err(crate::Error::Validation(format!(
                "Correlation {} does not match the original tranche fit for index {index_id}, its pool and quote binding",
                self.id
            )));
        }
        Ok(())
    }

    /// Get the interpolated correlation for a given detachment point.
    ///
    /// Uses linear interpolation between points and flat extrapolation
    /// beyond the curve boundaries.
    ///
    /// # Arguments
    ///
    /// * `detachment_pct` - Tranche detachment in percent of portfolio notional;
    ///   must lie in `[0, 100]`. Inside that domain, coordinates outside the
    ///   quoted grid receive the nearest boundary correlation.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid detachment.
    pub fn get_correlation(&self, detachment_pct: f64) -> Result<f64> {
        let detachment_pct = TrancheStrike::from_percent(detachment_pct)
            .map_err(|err| {
                crate::Error::Validation(format!("invalid detachment on {}: {err}", self.id))
            })?
            .as_percent();
        match &self.interp {
            Some(interp) => interp.interp(detachment_pct),
            None => Ok(self.correlations[0]),
        }
    }

    /// Raw detachment points (percent) used to build the curve.
    ///
    /// Returns the detachment points in ascending order, corresponding 1:1
    /// with the values returned by [`correlations()`](Self::correlations).
    pub fn detachment_points(&self) -> &[f64] {
        &self.detachment_points
    }

    /// Raw correlation values at each detachment point.
    ///
    /// Returns base correlation values in `[0, 1]`, corresponding 1:1 with
    /// the detachment points from [`detachment_points()`](Self::detachment_points).
    pub fn correlations(&self) -> &[f64] {
        &self.correlations
    }

    /// Number of knot points (detachment/correlation pairs) in the curve.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.detachment_points.len()
    }

    /// Returns `true` if the curve has no knot points.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.detachment_points.is_empty()
    }

    /// Interpolation style used by this curve (always Linear for base correlation).
    #[inline]
    pub fn interp_style(&self) -> InterpStyle {
        InterpStyle::Linear
    }

    /// Extrapolation policy used by this curve.
    #[inline]
    pub fn extrapolation(&self) -> ExtrapolationPolicy {
        ExtrapolationPolicy::Flat
    }
}

impl BaseCorrelationCurve {
    /// Curve identifier (typically index name + maturity, e.g. "CDX.NA.IG.42_5Y").
    #[inline]
    pub fn id(&self) -> &CurveId {
        &self.id
    }

    /// Resolve the exact source positions selected by a native shock.
    ///
    /// # Arguments
    ///
    /// * `detachment_filter` - Unique detachments in percent of original pool
    ///   notional, in request order. Omission selects every stored knot in
    ///   curve order and an empty slice selects none.
    ///
    /// # Errors
    ///
    /// Rejects any invalid, off-grid or repeated coordinate.
    pub fn get_detachment_indices(&self, detachment_filter: Option<&[f64]>) -> Result<Vec<usize>> {
        let Some(filter) = detachment_filter else {
            return Ok((0..self.len()).collect());
        };
        let mut selected = vec![false; self.len()];
        let mut indices = Vec::with_capacity(filter.len());
        for &target in filter {
            let target = TrancheStrike::from_percent(target)?.as_percent();
            let index = self
                .detachment_points
                .binary_search_by(|point| point.total_cmp(&target))
                .map_err(|_| {
                    crate::Error::Validation(format!("unknown detachment {target}% on {}", self.id))
                })?;
            if selected[index] {
                return Err(crate::Error::Validation(format!(
                    "duplicate detachment {target}% on {}",
                    self.id
                )));
            }
            selected[index] = true;
            indices.push(index);
        }
        Ok(indices)
    }

    /// Apply a filtered additive bump to matching detachment points.
    ///
    /// # Arguments
    ///
    /// * `detachment_filter` - Optional detachment points in percent of portfolio
    ///   notional; `None` selects every knot. Each supplied coordinate must identify a unique, exact knot.
    /// * `points` - Finite additive decimal correlation change, such as `0.01`
    ///   for one correlation point. The complete bump must stay in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`](crate::Error::Validation) for non-finite inputs or an invalid reconstructed curve.
    /// The resulting correlation shape may be nonmonotonic.
    pub fn apply_bucket_bump(
        &self,
        detachment_filter: Option<&[f64]>,
        points: f64,
    ) -> crate::Result<Self> {
        if !points.is_finite() {
            return Err(crate::Error::Validation(
                "base correlation bump must be finite".to_string(),
            ));
        }
        let mut levels = self.correlations.clone();
        for index in self.get_detachment_indices(detachment_filter)? {
            // A tiny outward move at the upper endpoint can round back to 1.
            if levels[index] >= 1.0 && points > 0.0 {
                return Err(crate::Error::Validation(format!(
                    "base correlation exceeds one at detachment {}%",
                    self.detachment_points[index]
                )));
            }
            levels[index] += points;
        }
        self.with_shocked_knots(self.detachment_points.iter().copied().zip(levels))
    }

    fn with_shocked_knots(&self, knots: impl IntoIterator<Item = (f64, f64)>) -> Result<Self> {
        let mut curve = Self::builder(self.id.clone()).knots(knots).build()?;
        curve.fit_fingerprint.clone_from(&self.fit_fingerprint);
        Ok(curve)
    }

    /// Report literal monotonicity and endpoint presence among quoted correlations.
    ///
    /// This checks only curve shape. Even a non-decreasing curve can imply
    /// negative tranche expected losses under its portfolio model; pricing and
    /// calibration must validate expected-loss consistency separately.
    ///
    /// # Example
    ///
    /// ```rust
    /// use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
    ///
    /// let curve = BaseCorrelationCurve::builder("CDX")
    ///     .knots([(3.0, 0.25), (7.0, 0.45), (10.0, 0.60)])
    ///     .build()
    ///     .expect("Valid curve");
    /// assert!(curve.get_shape_report().is_monotonic);
    /// ```
    #[must_use = "correlation shape diagnostics should be inspected"]
    pub fn get_shape_report(&self) -> CorrelationShapeReport {
        let mut violations = Vec::new();
        for (i, (&det, &corr)) in self
            .detachment_points
            .iter()
            .zip(&self.correlations)
            .enumerate()
        {
            if i > 0 && corr < self.correlations[i - 1] {
                violations.push(CorrelationShapeViolation {
                    k1: self.detachment_points[i - 1],
                    corr1: self.correlations[i - 1],
                    k2: det,
                    corr2: corr,
                });
            }
        }
        CorrelationShapeReport {
            is_monotonic: violations.is_empty(),
            max_violation_magnitude: violations.iter().map(|v| v.magnitude()).fold(0.0, f64::max),
            violations,
            has_zero: self.correlations.contains(&0.0),
            has_one: self.correlations.contains(&1.0),
        }
    }
}

/// Builder for creating base correlation curves.
///
/// # Examples
/// ```rust
/// use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
///
/// let curve = BaseCorrelationCurve::builder("CDX")
///     .knots([(3.0, 0.25), (7.0, 0.45)])
///     .build()
///     .expect("BaseCorrelationCurve builder should succeed");
/// assert!(curve.get_correlation(5.0).expect("valid detachment") > 0.25);
/// ```
pub struct BaseCorrelationCurveBuilder {
    id: CurveId,
    points: Vec<(f64, f64)>, // (detachment_pct, correlation)
}

impl BaseCorrelationCurveBuilder {
    /// Append detachment-correlation observations.
    ///
    /// # Arguments
    ///
    /// * `points` - Pairs of detachment in percent of portfolio notional and decimal
    ///   correlation. Build sorts by detachment and rejects duplicate coordinates.
    pub fn knots<I>(mut self, points: I) -> Self
    where
        I: IntoIterator<Item = (f64, f64)>,
    {
        self.points.extend(points);
        self
    }

    /// Build the base correlation curve.
    ///
    /// Enforces finite detachments in `[0, 100]`, unique knots, and finite
    /// correlations in `[0, 1]`. Decreasing correlations are supported for market
    /// quotes and stress scenarios; use [`BaseCorrelationCurve::get_shape_report`]
    /// for a separate shape diagnostic.
    ///
    /// # Errors
    ///
    /// Returns an input error for an empty curve, invalid coordinates or
    /// correlations, or duplicate detachment points.
    pub fn build(self) -> Result<BaseCorrelationCurve> {
        if self.points.is_empty() {
            return Err(InputError::TooFewPoints.into());
        }

        let mut sorted_points = self.points;
        for (detachment, corr) in &mut sorted_points {
            *detachment = TrancheStrike::from_percent(*detachment)?.as_percent();
            if !corr.is_finite() || *corr < 0.0 || *corr > 1.0 {
                return Err(crate::Error::Validation(
                    "base correlation must be finite and in [0, 1]".to_string(),
                ));
            }
        }

        sorted_points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (kvec, cvec): (Vec<f64>, Vec<f64>) = sorted_points.into_iter().unzip();

        let interp = if kvec.len() == 1 {
            None
        } else {
            Some(Interpolator::new(
                InterpStyle::Linear,
                kvec.clone().into_boxed_slice(),
                cvec.clone().into_boxed_slice(),
                ExtrapolationPolicy::Flat,
            )?)
        };

        let curve = BaseCorrelationCurve {
            id: self.id,
            detachment_points: kvec,
            correlations: cvec,
            fit_fingerprint: None,
            interp,
        };

        Ok(curve)
    }
}

impl Bumpable for BaseCorrelationCurve {
    fn apply_bump(&self, spec: BumpSpec) -> crate::Result<Self> {
        spec.validate_parallel("BaseCorrelationCurve")?;

        match (spec.mode, spec.units) {
            (BumpMode::Additive, BumpUnits::Fraction) => self.apply_bucket_bump(None, spec.value),
            (BumpMode::Multiplicative, BumpUnits::Factor) if spec.value >= 0.0 => {
                let mut knots = Vec::with_capacity(self.len());
                for (&detachment, &rho) in self.detachment_points.iter().zip(&self.correlations) {
                    let bumped = rho * spec.value;
                    if rho > 0.0 && spec.value > 0.0 && bumped == 0.0 {
                        return Err(crate::Error::Validation(format!(
                            "base correlation underflow at detachment {detachment}%"
                        )));
                    }
                    knots.push((detachment, bumped));
                }
                self.with_shocked_knots(knots)
            }
            _ => Err(InputError::UnsupportedBump {
                reason: "base correlation requires an additive fraction or a nonnegative multiplicative factor".into(),
            }.into()),
        }
    }
}
