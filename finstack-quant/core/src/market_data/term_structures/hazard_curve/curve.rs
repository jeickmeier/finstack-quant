//! Hazard-curve factories, checked local integration, survival/PD queries, and accessors.

use super::super::common::factor::dated_points_to_knots;
use super::super::common::{CurveCalendar, PiecewiseLinearAdjustment, validate_curve_clock};
use super::super::common::{signed_curve_year_fraction, stable_positive_log_ratio};
use super::builder::HazardCurveBuilder;
use super::wire::RawHazardCurve;
use crate::{
    currency::Currency,
    dates::{Date, DayCount},
    error::InputError,
    math::{interp::exact_f64_eq, probability::hazard_to_pd},
    types::CurveId,
};

/// Result of direct local intensity integration over `[a, b]`.
///
/// Separates representable non-negative finite integrals from genuine overflow
/// of positive products/sums so probability callers return saturating `S = 0` /
/// conditional `PD = 1`, whereas explicit finite-integral callers fail closed.
enum HazardIntegral {
    Finite(f64),
    Overflow,
}

/// Combine preceding integrated hazard and local conditional mass once,
/// before the preceding survival could round to a subnormal or zero.
fn unconditional_mass(history: HazardIntegral, conditional: f64) -> crate::Result<f64> {
    let HazardIntegral::Finite(j0) = history else {
        return Ok(0.0);
    };
    let pd = if conditional == 0.0 {
        0.0
    } else if j0 > 700.0 {
        (conditional.ln() - j0).exp()
    } else {
        (-j0).exp() * conditional
    };
    if !(0.0..=1.0).contains(&pd) {
        return Err(crate::Error::Computation(
            "unconditional interval default probability outside [0, 1]".into(),
        ));
    }
    Ok(pd)
}

#[cold]
#[inline(never)]
fn hazard_underflow_error() -> crate::Error {
    crate::Error::Validation(
        "integrated hazard contribution underflowed positive product to zero".to_string(),
    )
}

#[cold]
#[inline(never)]
fn hazard_tail_underflow_error() -> crate::Error {
    crate::Error::Validation(
        "integrated tail hazard contribution underflowed positive product to zero".to_string(),
    )
}

/// Source coordinate anchor and original piecewise-constant hazard schedule
/// retained across [`HazardCurve::condition`] transformations so dated survival
/// integrates directly on the retained source timeline.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct HazardConditionSource {
    /// Original untransformed curve base date.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    pub(in super::super) base_date: Date,
    /// Original `(time_years, hazard_rate)` pillars from `base_date`.
    pub(in super::super) knot_points: Vec<(f64, f64)>,
    /// Offset in curve day-count years from `base_date` to the conditioned `base`.
    #[serde(skip)]
    pub(in super::super) offset: f64,
}

/// Piecewise-constant credit hazard curve for default probability modeling.
///
/// Stores non-negative intensities `λᵢ ≥ 0` on strictly positive ending knots
/// `0 < t₁ < ... < tₙ` with left-continuous intervals `(tᵢ₋₁, tᵢ]` (`λ(0) = λ₁`)
/// and constant tail `λₙ` beyond `tₙ`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawHazardCurve", into = "RawHazardCurve")]
pub struct HazardCurve {
    pub(super) id: CurveId,
    pub(super) base: Date,
    /// Strictly positive strictly increasing ending knot times in source-clock years.
    pub(super) knots: Box<[f64]>,
    /// Piecewise-constant non-negative hazard intensities `λ ≥ 0`; same length as `knots`.
    pub(super) lambdas: Box<[f64]>,
    /// Recovery rate used during calibration/reporting metadata (`[0, 1]`).
    pub(super) recovery_rate: f64,
    /// Optional issuer metadata.
    pub(super) issuer: Option<String>,
    /// Debt seniority metadata.
    pub(super) seniority: Option<Seniority>,
    /// Currency of protection leg (metadata).
    pub(super) currency: Option<Currency>,
    /// Day count convention for converting dates to source-clock years.
    pub(super) day_count: DayCount,
    /// Business-day calendar of the time axis; required by `Bus252`.
    pub(super) calendar: Option<CurveCalendar>,
    /// Exact typed recipe used to replay calibration after quote shocks.
    pub(super) hazard_calibration:
        Option<crate::market_data::term_structures::HazardCalibrationRecipe>,
    /// Opaque FX policy stamp; see [`crate::market_data::term_structures::DiscountCurve::fx_policy`].
    pub(super) fx_policy: Option<String>,
    /// Source coordinate anchor when conditioned in time.
    pub(super) source: Option<HazardConditionSource>,
    /// Merged continuous piecewise-linear intensity overlay `Δλ(u)` in source-clock
    /// coordinates, used for triangular key-rate shocks and stacked bumps.
    pub(super) adjustment: PiecewiseLinearAdjustment,
    /// Precomputed cumulative integrated hazard `∫_0^{knots[i]} λ(u) du` at each knot
    /// when every prefix step is finite and non-underflowing (`None` falls back to
    /// exact full-segment integration).
    #[serde(skip)]
    pub(super) cum_hazard: Option<Box<[crate::math::summation::NeumaierAccumulator]>>,
}

/// Seniority level for credit exposures.
///
/// Order is **not** total — `SeniorSecured` is strictly senior to `Senior`,
/// `Subordinated`, and `Junior`, but the relative ordering of `Subordinated`
/// vs. `Junior` is jurisdiction-dependent. Do not rely on `Ord` semantics.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Seniority {
    /// Senior secured debt.
    SeniorSecured,
    /// Senior unsecured debt.
    Senior,
    /// Subordinated debt.
    Subordinated,
    /// Junior/mezzanine debt.
    Junior,
}

impl core::fmt::Display for Seniority {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Seniority::SeniorSecured => write!(f, "senior_secured"),
            Seniority::Senior => write!(f, "senior"),
            Seniority::Subordinated => write!(f, "subordinated"),
            Seniority::Junior => write!(f, "junior"),
        }
    }
}

impl core::str::FromStr for Seniority {
    type Err = crate::Error;

    fn from_str(s: &str) -> core::result::Result<Self, Self::Err> {
        match s {
            "senior_secured" => Ok(Self::SeniorSecured),
            "senior" => Ok(Self::Senior),
            "subordinated" => Ok(Self::Subordinated),
            "junior" => Ok(Self::Junior),
            other => Err(crate::Error::Validation(format!(
                "unknown seniority {other:?}; expected one of senior_secured, senior, \
                 subordinated, junior"
            ))),
        }
    }
}

impl HazardCurve {
    /// Precompute prefix compensated-summation states at each knot.
    /// Returns `None` if any positive segment overflows or underflows so callers
    /// fall back to exact segment-by-segment error classification.
    pub(super) fn compute_cum_hazard(
        knots: &[f64],
        lambdas: &[f64],
    ) -> Option<Box<[crate::math::summation::NeumaierAccumulator]>> {
        let mut out = Vec::with_capacity(knots.len());
        let mut acc = crate::math::summation::NeumaierAccumulator::new();
        let mut prev_time = 0.0_f64;
        for (&time, &lambda) in knots.iter().zip(lambdas.iter()) {
            let overlap = time - prev_time;
            if !exact_f64_eq(lambda, 0.0) {
                let inc = lambda * overlap;
                if !inc.is_finite() || exact_f64_eq(inc, 0.0) || acc.add(inc).is_err() {
                    return None;
                }
            }
            let total = acc.get_total().ok()?;
            if !total.is_finite() {
                return None;
            }
            out.push(acc);
            prev_time = time;
        }
        Some(out.into_boxed_slice())
    }

    /// Construct an annual default-intensity curve from dated segment ends.
    ///
    /// # Arguments
    /// * `id` - Identifier used to select the market source.
    /// * `base_date` - Anchor date defining zero time on the curve clock.
    /// * `points` - Strictly increasing segment end dates after the base date. Each intensity applies to the interval ending at its date.
    ///   Annual default intensities as finite nonnegative decimal rates.
    /// * `day_count` - Explicit convention for date-to-time conversion.
    /// * `recovery_rate` - Fraction of par recovered on default, between zero and one.
    /// * `calendar_id` - Explicit holiday calendar when required by the day count.
    ///
    /// # Errors
    /// Rejects unsupported clocks, invalid levels or rates, and malformed date grids.
    pub fn from_dates(
        id: impl Into<CurveId>,
        base_date: Date,
        points: &[(Date, f64)],
        day_count: DayCount,
        recovery_rate: f64,
        calendar_id: Option<&str>,
    ) -> crate::Result<Self> {
        let id = id.into();
        let calendar = validate_curve_clock("HazardCurve", id.as_str(), day_count, calendar_id)?;
        let knots = dated_points_to_knots(
            "HazardCurve",
            base_date,
            points,
            day_count,
            calendar.as_ref(),
        )?;
        Self::builder(id)
            .base_date(base_date)
            .day_count(day_count)
            .calendar_id_opt(calendar_id.map(str::to_owned))
            .knots(knots)
            .recovery_rate(recovery_rate)
            .build()
    }

    /// Start building a hazard curve with identifier `id`.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique curve identifier (for example `"ACME-HZD"`).
    #[must_use]
    pub fn builder(id: impl Into<CurveId>) -> HazardCurveBuilder {
        HazardCurveBuilder {
            id: id.into(),
            base: None,
            points: Vec::new(),
            recovery_rate: None,
            issuer: None,
            seniority: None,
            currency: None,
            day_count: None,
            calendar_id: None,
            hazard_calibration: None,
            fx_policy: None,
            source: None,
            adjustment: PiecewiseLinearAdjustment::default(),
        }
    }

    /// Construct a flat (constant-intensity) hazard curve.
    ///
    /// Stores a single ending pillar `(1.0, hazard_rate)` whose constant tail
    /// continuation yields `S(t) = exp(-hazard_rate * t)` for every `t >= 0`.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique curve identifier (for example `"ACME-HZD"`).
    /// * `base_date` - Valuation date anchoring `t = 0`.
    /// * `hazard_rate` - Constant annual default intensity as a decimal
    ///   fraction (`0.02` is 2% per year); must be finite and non-negative.
    /// * `recovery_rate` - Assumed recovery on default as a decimal fraction
    ///   in `[0, 1]`.
    /// * `day_count` - Explicit supported curve day-count convention (cannot be
    ///   calendar-dependent `Bus252`, `ActActIsma`, `Act365L`, or
    ///   `ThirtyE360Isda`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if `hazard_rate` is non-finite or negative,
    /// `recovery_rate` is outside `[0, 1]`, or `day_count` is unsupported.
    pub fn flat(
        id: impl Into<CurveId>,
        base_date: Date,
        hazard_rate: f64,
        recovery_rate: f64,
        day_count: DayCount,
    ) -> crate::Result<Self> {
        Self::builder(id)
            .base_date(base_date)
            .day_count(day_count)
            .knots([(1.0, hazard_rate)])
            .recovery_rate(recovery_rate)
            .build()
    }

    /// Construct a hazard curve from strictly ordered survival-probability pillars.
    ///
    /// Each positive-time pillar `(tᵢ, Sᵢ)` defines the piecewise-constant
    /// intensity over `(tᵢ₋₁, tᵢ]` via `-ln(Sᵢ / Sᵢ₋₁) / (tᵢ - tᵢ₋₁)`. An
    /// optional leading `(0.0, 1.0)` point is admitted as normalization without
    /// emitting a `t = 0` knot; at least one `t > 0` pillar is required.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique curve identifier.
    /// * `base_date` - Valuation date anchoring `t = 0`.
    /// * `points` - Strictly ascending `(time_years, survival_probability)`
    ///   pillars with finite `t >= 0` (`t = 0` permitted only at index 0 with
    ///   exact `S = 1.0`), `0 < S <= 1`, and non-increasing survival.
    /// * `recovery_rate` - Assumed recovery on default as a decimal fraction
    ///   in `[0, 1]`.
    /// * `day_count` - Explicit supported curve day-count convention.
    ///
    /// # Errors
    ///
    /// Returns an error when `points` is empty or has no `t > 0` pillar, times
    /// are negative or not strictly increasing as supplied, an origin point has
    /// `S != 1.0`, any survival probability is outside `(0, 1]` or increases
    /// with time, derived intensity overflows or underflows non-equal pillars
    /// to zero, `recovery_rate` is outside `[0, 1]`, or `day_count` is invalid.
    pub fn from_survival_probs(
        id: impl Into<CurveId>,
        base_date: Date,
        points: &[(f64, f64)],
        recovery_rate: f64,
        day_count: DayCount,
    ) -> crate::Result<Self> {
        if points.is_empty() {
            return Err(InputError::TooFewPoints.into());
        }
        crate::validation::validate_f64_unit_interval(recovery_rate, "recovery_rate")?;

        let mut knots = Vec::with_capacity(points.len());
        let mut prev_t = 0.0_f64;
        let mut prev_sp = 1.0_f64;
        for (idx, &(t, sp)) in points.iter().enumerate() {
            if !t.is_finite() || t < 0.0 {
                return Err(crate::Error::Validation(format!(
                    "HazardCurve::from_survival_probs time must be finite and non-negative, got t={t}"
                )));
            }
            if !sp.is_finite() || sp <= 0.0 || sp > 1.0 {
                return Err(crate::Error::Validation(format!(
                    "HazardCurve::from_survival_probs survival probability must be in (0, 1], got {sp} at t={t}"
                )));
            }
            if idx == 0 && exact_f64_eq(t, 0.0) {
                if !exact_f64_eq(sp, 1.0) {
                    return Err(crate::Error::Validation(format!(
                        "HazardCurve::from_survival_probs survival probability at t=0 must equal 1.0 exactly, got {sp}"
                    )));
                }
                continue;
            }
            if !exact_f64_eq(prev_t, 0.0) && t <= prev_t {
                return Err(InputError::NonMonotonicKnots.into());
            }
            if t <= 0.0 {
                return Err(InputError::NonMonotonicKnots.into());
            }
            if sp > prev_sp {
                return Err(crate::Error::Validation(format!(
                    "HazardCurve::from_survival_probs survival probability must be non-increasing, got {sp} at t={t} after {prev_sp}"
                )));
            }
            let lambda = if exact_f64_eq(sp, prev_sp) {
                0.0
            } else {
                let dt = t - prev_t;
                if !dt.is_finite() || dt <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "HazardCurve::from_survival_probs positive time step invalid over [{prev_t}, {t}]"
                    )));
                }
                let neg_log = stable_positive_log_ratio(prev_sp, sp)?;
                let rate = neg_log / dt;
                if !rate.is_finite() || rate <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "HazardCurve::from_survival_probs derived hazard rate overflowed or underflowed at t={t}"
                    )));
                }
                rate
            };
            knots.push((t, lambda));
            prev_t = t;
            prev_sp = sp;
        }
        if knots.is_empty() {
            return Err(InputError::TooFewPoints.into());
        }
        Self::builder(id)
            .base_date(base_date)
            .day_count(day_count)
            .knots(knots)
            .recovery_rate(recovery_rate)
            .build()
    }

    /// Directly integrate piecewise-constant intensities over `0 <= a <= b`.
    fn integrate_segments<I>(
        segments: I,
        tail_lambda: f64,
        a: f64,
        b: f64,
    ) -> crate::Result<HazardIntegral>
    where
        I: Iterator<Item = (f64, f64)>,
    {
        if exact_f64_eq(a, b) {
            return Ok(HazardIntegral::Finite(0.0));
        }
        let mut acc = crate::math::summation::NeumaierAccumulator::new();
        let mut prev_time = 0.0_f64;
        for (time, lambda) in segments {
            let lo = a.max(prev_time);
            let hi = b.min(time);
            if hi > lo {
                let overlap = hi - lo;
                if !exact_f64_eq(lambda, 0.0) {
                    let inc = lambda * overlap;
                    if !inc.is_finite() {
                        return Ok(HazardIntegral::Overflow);
                    }
                    if exact_f64_eq(inc, 0.0) {
                        return Err(crate::Error::Validation(
                            "integrated hazard contribution underflowed positive product to zero"
                                .to_string(),
                        ));
                    }
                    if acc.add(inc).is_err() {
                        return Ok(HazardIntegral::Overflow);
                    }
                }
            }
            if time >= b {
                let total = match acc.get_total() {
                    Ok(v) if v.is_finite() => v.max(0.0),
                    _ => return Ok(HazardIntegral::Overflow),
                };
                return Ok(HazardIntegral::Finite(if exact_f64_eq(total, 0.0) {
                    0.0
                } else {
                    total
                }));
            }
            prev_time = time;
        }
        let tail_start = a.max(prev_time);
        if b > tail_start && !exact_f64_eq(tail_lambda, 0.0) {
            let overlap = b - tail_start;
            let inc = tail_lambda * overlap;
            if !inc.is_finite() {
                return Ok(HazardIntegral::Overflow);
            }
            if exact_f64_eq(inc, 0.0) {
                return Err(crate::Error::Validation(
                    "integrated tail hazard contribution underflowed positive product to zero"
                        .to_string(),
                ));
            }
            if acc.add(inc).is_err() {
                return Ok(HazardIntegral::Overflow);
            }
        }
        let total = match acc.get_total() {
            Ok(v) if v.is_finite() => v.max(0.0),
            _ => return Ok(HazardIntegral::Overflow),
        };
        Ok(HazardIntegral::Finite(if exact_f64_eq(total, 0.0) {
            0.0
        } else {
            total
        }))
    }

    /// Evaluate piecewise-constant left-continuous hazard intensity `λ(t)` on `knots`/`lambdas`.
    #[inline]
    pub(super) fn hazard_rate_slices(knots: &[f64], lambdas: &[f64], t: f64) -> f64 {
        if exact_f64_eq(t, 0.0) {
            return lambdas[0];
        }
        let idx = knots.partition_point(|&k| k < t).min(lambdas.len() - 1);
        lambdas[idx]
    }

    /// Evaluate piecewise-constant hazard intensity `λ(t)` on `(time, lambda)` pairs for `t >= 0`.
    #[inline]
    pub(super) fn hazard_rate_in_pairs(pairs: &[(f64, f64)], t: f64) -> f64 {
        if exact_f64_eq(t, 0.0) {
            return pairs[0].1;
        }
        let idx = pairs.partition_point(|&(k, _)| k < t).min(pairs.len() - 1);
        pairs[idx].1
    }

    #[inline]
    fn finish_acc(acc: &crate::math::summation::NeumaierAccumulator) -> HazardIntegral {
        match acc.get_total() {
            Ok(v) if v.is_finite() => {
                let clamped = v.max(0.0);
                HazardIntegral::Finite(if exact_f64_eq(clamped, 0.0) {
                    0.0
                } else {
                    clamped
                })
            }
            _ => HazardIntegral::Overflow,
        }
    }

    #[inline]
    pub(super) fn offset(&self) -> f64 {
        self.source.as_ref().map_or(0.0, |src| src.offset)
    }

    /// Right-hand limit of piecewise-constant base intensities at `t >= 0`
    /// (for left-continuous intervals `(t_{i-1}, t_i]`).
    #[inline]
    fn base_right_limit_in_pairs(pairs: &[(f64, f64)], t: f64) -> f64 {
        let idx = pairs.partition_point(|&(k, _)| k <= t).min(pairs.len() - 1);
        pairs[idx].1
    }

    /// Verify `λ_base(u) + adjustment(u)` is finite and non-negative everywhere
    /// on `[offset, +∞)` by checking left/right limits at every live knot and
    /// adjustment breakpoint plus the tail slope.
    pub(super) fn validate_pairs_with_adjustment(
        pairs: &[(f64, f64)],
        offset: f64,
        adjustment: &PiecewiseLinearAdjustment,
    ) -> crate::Result<()> {
        adjustment.validate()?;
        if adjustment.is_zero() {
            return Ok(());
        }
        if adjustment.tail_slope() < 0.0 {
            return Err(crate::InputError::UnsupportedBump {
                reason: "non-finite or negative hazard rate after bump".to_string(),
            }
            .into());
        }
        let mut critical = Vec::with_capacity(pairs.len() + 8);
        critical.push(offset);
        for &(k, _) in pairs {
            if k > offset {
                critical.push(k);
            }
        }
        for s in adjustment.breakpoints() {
            if s >= offset {
                critical.push(s);
            }
        }
        critical.sort_by(f64::total_cmp);
        critical.dedup();

        for x in critical {
            let right = Self::base_right_limit_in_pairs(pairs, x) + adjustment.value_right(x);
            if !right.is_finite() || right < 0.0 {
                return Err(crate::InputError::UnsupportedBump {
                    reason: "non-finite or negative hazard rate after bump".to_string(),
                }
                .into());
            }
            if x > offset {
                let left = Self::hazard_rate_in_pairs(pairs, x) + adjustment.value_left(x);
                if !left.is_finite() || left < 0.0 {
                    return Err(crate::InputError::UnsupportedBump {
                        reason: "non-finite or negative hazard rate after bump".to_string(),
                    }
                    .into());
                }
            }
        }
        Ok(())
    }

    /// Verify `self`'s live base intensities combined with `adjustment` remain
    /// finite and non-negative on `[self.offset(), +∞)`.
    pub(super) fn validate_adjustment_non_negative(
        &self,
        adjustment: &PiecewiseLinearAdjustment,
    ) -> crate::Result<()> {
        if let Some(src) = &self.source {
            Self::validate_pairs_with_adjustment(&src.knot_points, src.offset, adjustment)
        } else {
            let pairs: Vec<(f64, f64)> = self.iter_knots().collect();
            Self::validate_pairs_with_adjustment(&pairs, 0.0, adjustment)
        }
    }

    fn combine_with_adjustment(
        &self,
        base: HazardIntegral,
        a_src: f64,
        b_src: f64,
    ) -> crate::Result<HazardIntegral> {
        if self.adjustment.is_zero() {
            return Ok(base);
        }
        let delta = self.adjustment.checked_integral(a_src, b_src)?;
        match base {
            HazardIntegral::Overflow => Ok(HazardIntegral::Overflow),
            HazardIntegral::Finite(val) => {
                let total = val + delta;
                if !total.is_finite() {
                    Ok(HazardIntegral::Overflow)
                } else {
                    let clamped = total.max(0.0);
                    Ok(HazardIntegral::Finite(if exact_f64_eq(clamped, 0.0) {
                        0.0
                    } else {
                        clamped
                    }))
                }
            }
        }
    }

    fn integrate_local(&self, a: f64, b: f64) -> crate::Result<HazardIntegral> {
        let base = self.integrate_local_base(a, b)?;
        let offset = self.offset();
        self.combine_with_adjustment(base, offset + a, offset + b)
    }

    fn integrate_local_base(&self, a: f64, b: f64) -> crate::Result<HazardIntegral> {
        if exact_f64_eq(a, b) {
            return Ok(HazardIntegral::Finite(0.0));
        }
        let n = self.knots.len();
        if exact_f64_eq(a, 0.0)
            && let Some(cum) = &self.cum_hazard
        {
            // O(log n) bit-exact prefix-table fast path for origin-anchored integrals `∫_0^b λ(u) du`.
            let idx = self.knots.partition_point(|&k| k < b);
            if idx < n && exact_f64_eq(b, self.knots[idx]) {
                return Ok(Self::finish_acc(&cum[idx]));
            }
            let (mut acc, prev_t, lam, is_tail) = if idx == 0 {
                (
                    crate::math::summation::NeumaierAccumulator::new(),
                    0.0,
                    self.lambdas[0],
                    false,
                )
            } else if idx < n {
                (cum[idx - 1], self.knots[idx - 1], self.lambdas[idx], false)
            } else {
                (cum[n - 1], self.knots[n - 1], self.lambdas[n - 1], true)
            };
            if exact_f64_eq(lam, 0.0) {
                return Ok(Self::finish_acc(&acc));
            }
            let inc = lam * (b - prev_t);
            if !inc.is_finite() {
                return Ok(HazardIntegral::Overflow);
            }
            if exact_f64_eq(inc, 0.0) {
                return Err(if is_tail {
                    hazard_tail_underflow_error()
                } else {
                    hazard_underflow_error()
                });
            }
            if acc.add(inc).is_err() {
                return Ok(HazardIntegral::Overflow);
            }
            return Ok(Self::finish_acc(&acc));
        }

        let start = self.knots.partition_point(|&k| k <= a);
        // O(log n) bit-exact fast path when `[a, b]` lies within a single segment or the tail.
        if start >= n || self.knots[start] >= b {
            let is_tail = start >= n;
            let lam = self.lambdas[if is_tail { n - 1 } else { start }];
            if exact_f64_eq(lam, 0.0) {
                return Ok(HazardIntegral::Finite(0.0));
            }
            let inc = lam * (b - a);
            if !inc.is_finite() {
                return Ok(HazardIntegral::Overflow);
            }
            if exact_f64_eq(inc, 0.0) {
                return Err(if is_tail {
                    hazard_tail_underflow_error()
                } else {
                    hazard_underflow_error()
                });
            }
            return Ok(HazardIntegral::Finite(inc));
        }

        self.integrate_local_segments_from(start, a, b)
    }

    #[inline]
    fn integrate_local_segments_from(
        &self,
        start: usize,
        a: f64,
        b: f64,
    ) -> crate::Result<HazardIntegral> {
        let mut acc = crate::math::summation::NeumaierAccumulator::new();
        let mut prev_time = a;
        let knots = &self.knots[start..];
        let lambdas = &self.lambdas[start..];
        for (&time, &lambda) in knots.iter().zip(lambdas.iter()) {
            let hi = b.min(time);
            if hi > prev_time && !exact_f64_eq(lambda, 0.0) {
                let inc = lambda * (hi - prev_time);
                if !inc.is_finite() {
                    return Ok(HazardIntegral::Overflow);
                }
                if exact_f64_eq(inc, 0.0) {
                    return Err(hazard_underflow_error());
                }
                if acc.add(inc).is_err() {
                    return Ok(HazardIntegral::Overflow);
                }
            }
            if time >= b {
                return Ok(Self::finish_acc(&acc));
            }
            prev_time = time;
        }
        let tail_lambda = self.lambdas[self.knots.len() - 1];
        if b > prev_time && !exact_f64_eq(tail_lambda, 0.0) {
            let inc = tail_lambda * (b - prev_time);
            if !inc.is_finite() {
                return Ok(HazardIntegral::Overflow);
            }
            if exact_f64_eq(inc, 0.0) {
                return Err(hazard_tail_underflow_error());
            }
            if acc.add(inc).is_err() {
                return Ok(HazardIntegral::Overflow);
            }
        }
        Ok(Self::finish_acc(&acc))
    }

    #[inline]
    fn integrate_source(
        &self,
        src: &HazardConditionSource,
        a: f64,
        b: f64,
    ) -> crate::Result<HazardIntegral> {
        let start = src.knot_points.partition_point(|&(k, _)| k <= a);
        let tail_lambda = src.knot_points[src.knot_points.len() - 1].1;
        let base =
            Self::integrate_segments(src.knot_points[start..].iter().copied(), tail_lambda, a, b)?;
        self.combine_with_adjustment(base, a, b)
    }

    /// Integrated hazard `J(t1, t2) = ∫_{t1}^{t2} λ(u) du` for finite `0 <= t1 <= t2`.
    ///
    /// # Arguments
    ///
    /// * `t1` - Finite non-negative start year fraction from [`base_date`](Self::base_date).
    /// * `t2` - Finite end year fraction from [`base_date`](Self::base_date) with `t2 >= t1`.
    ///
    /// # Errors
    ///
    /// Returns an error if `t1` or `t2` is non-finite, `t1 < 0.0`, `t2 < t1`,
    /// an active positive hazard contribution underflows to zero, or the
    /// integral overflows `f64`.
    #[must_use = "computed integrated hazard should not be discarded"]
    pub fn integrated_hazard(&self, t1: f64, t2: f64) -> crate::Result<f64> {
        if !t1.is_finite() || !t2.is_finite() || t1 < 0.0 || t2 < t1 {
            return Err(crate::Error::Validation(format!(
                "integrated_hazard requires finite 0 <= t1 <= t2 (got t1={t1}, t2={t2})"
            )));
        }
        match self.integrate_local(t1, t2)? {
            HazardIntegral::Finite(val) => Ok(val),
            HazardIntegral::Overflow => Err(crate::Error::Validation(format!(
                "integrated_hazard overflowed f64 over [{t1}, {t2}]"
            ))),
        }
    }

    /// Integrated hazard `∫_{start_t}^{end_t} λ(u) du` between two native
    /// source-clock coordinates (measured from [`source_base_date`](Self::source_base_date)).
    ///
    /// For unconditioned curves this coincides with [`integrated_hazard`](Self::integrated_hazard).
    /// For conditioned curves it integrates on the retained unshifted source
    /// curve so fractional-day native-clock mapping preserves exact piece
    /// boundaries and plateaus.
    ///
    /// # Arguments
    ///
    /// * `start_t` - Finite start coordinate on the curve's native source clock.
    /// * `end_t` - Finite end coordinate on the curve's native source clock with `end_t >= start_t`.
    ///
    /// # Errors
    ///
    /// Returns an error if either coordinate is non-finite, `end_t < start_t`,
    /// `start_t` precedes the curve's admitted domain (`offset` when conditioned,
    /// `0.0` otherwise), a positive contribution underflows to zero, or the
    /// integral overflows `f64`.
    #[must_use = "computed integrated hazard should not be discarded"]
    pub fn integrated_hazard_on_source(&self, start_t: f64, end_t: f64) -> crate::Result<f64> {
        let min_t = self.source.as_ref().map_or(0.0, |src| src.offset);
        if !start_t.is_finite() || !end_t.is_finite() || start_t < min_t || end_t < start_t {
            return Err(crate::Error::Validation(format!(
                "integrated_hazard_on_source requires finite {min_t} <= start_t <= end_t (got start_t={start_t}, end_t={end_t})"
            )));
        }
        if exact_f64_eq(start_t, end_t) {
            return Ok(0.0);
        }
        let integral = match &self.source {
            Some(src) => self.integrate_source(src, start_t, end_t)?,
            None => self.integrate_local(start_t, end_t)?,
        };
        match integral {
            HazardIntegral::Finite(val) => Ok(val),
            HazardIntegral::Overflow => Err(crate::Error::Validation(format!(
                "integrated_hazard_on_source overflowed f64 over [{start_t}, {end_t}]"
            ))),
        }
    }

    /// Integrated hazard `∫_{start}^{end} λ(u) du` between two chronological dates.
    ///
    /// Conditioned curves map both dates onto their retained source clock.
    ///
    /// # Arguments
    ///
    /// * `start` - Start date on or after [`base_date`](Self::base_date).
    /// * `end` - End date on or after `start`.
    ///
    /// # Errors
    ///
    /// Returns an error if `start < base_date()`, `end < start`, day-count
    /// mapping fails, a positive contribution underflows to zero, or the
    /// integral overflows `f64`.
    #[must_use = "computed integrated hazard should not be discarded"]
    pub fn integrated_hazard_between_dates(&self, start: Date, end: Date) -> crate::Result<f64> {
        let (a, b, integral) = self.integrated_between_dates_classified(start, end)?;
        match integral {
            HazardIntegral::Finite(val) => Ok(val),
            HazardIntegral::Overflow => Err(crate::Error::Validation(format!(
                "integrated_hazard_between_dates overflowed f64 over [{a}, {b}]"
            ))),
        }
    }

    fn integrated_between_dates_classified(
        &self,
        start: Date,
        end: Date,
    ) -> crate::Result<(f64, f64, HazardIntegral)> {
        if start < self.base {
            return Err(crate::Error::Validation(format!(
                "date query {start} precedes HazardCurve base_date ({})",
                self.base
            )));
        }
        if end < start {
            return Err(crate::Error::Validation(format!(
                "date interval requires end >= start (start={start}, end={end})"
            )));
        }
        if let Some(src) = &self.source {
            let start_t = self.source_year_fraction_to(src, start)?;
            let end_t = self.source_year_fraction_to(src, end)?;
            if !start_t.is_finite() || !end_t.is_finite() || start_t < src.offset || end_t < start_t
            {
                return Err(crate::Error::Validation(format!(
                    "mapped source dates must be finite and ordered from offset {} (got [{start_t}, {end_t}])",
                    src.offset
                )));
            }
            if start == end || exact_f64_eq(start_t, end_t) {
                return Ok((start_t, end_t, HazardIntegral::Finite(0.0)));
            }
            let integral = self.integrate_source(src, start_t, end_t)?;
            return Ok((start_t, end_t, integral));
        }

        let start_t = self.year_fraction_to(start)?;
        let end_t = self.year_fraction_to(end)?;
        if !start_t.is_finite() || !end_t.is_finite() || start_t < 0.0 || end_t < start_t {
            return Err(crate::Error::Validation(format!(
                "mapped dates must be finite and non-negative with start_t <= end_t (got [{start_t}, {end_t}])"
            )));
        }
        if start == end || exact_f64_eq(start_t, end_t) {
            return Ok((start_t, end_t, HazardIntegral::Finite(0.0)));
        }
        let integral = self.integrate_local(start_t, end_t)?;
        Ok((start_t, end_t, integral))
    }

    /// Survival probability `S(t) = exp(-∫₀ᵗ λ(u) du)` at time `t >= 0`.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite non-negative year fraction from [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `t` is non-finite or negative (`t < 0.0`), or if a
    /// positive hazard contribution underflows to zero during integration.
    #[must_use = "computed survival probability should not be discarded"]
    pub fn sp(&self, t: f64) -> crate::Result<f64> {
        if !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "HazardCurve::sp requires finite non-negative time t >= 0, got {t}"
            )));
        }
        if exact_f64_eq(t, 0.0) {
            return Ok(1.0);
        }
        match self.integrate_local(0.0, t)? {
            HazardIntegral::Finite(integral) => Ok((-integral).exp()),
            HazardIntegral::Overflow => Ok(0.0),
        }
    }

    /// Unconditional default probability on `[t1, t2]`, equal to `S(t1) - S(t2)`.
    ///
    /// Computes `exp(-J(0, t1)) * (-expm1(-J(t1, t2)))` locally in log/scaled
    /// form so small interval probabilities remain accurate even after large
    /// cumulative hazard histories.
    ///
    /// # Arguments
    ///
    /// * `t1` - Finite non-negative start year fraction (`t1 >= 0.0`).
    /// * `t2` - Finite end year fraction (`t2 >= t1`).
    ///
    /// # Errors
    ///
    /// Returns an error if `t1` or `t2` is non-finite, `t1 < 0.0`, `t2 < t1`,
    /// or local integration encounters positive-product zero underflow.
    #[must_use = "computed default probability should not be discarded"]
    pub fn default_prob(&self, t1: f64, t2: f64) -> crate::Result<f64> {
        if !t1.is_finite() || !t2.is_finite() || t1 < 0.0 || t2 < t1 {
            return Err(crate::Error::Validation(format!(
                "default_prob requires finite 0 <= t1 <= t2 (got t1={t1}, t2={t2})"
            )));
        }
        if exact_f64_eq(t1, t2) {
            return Ok(0.0);
        }
        unconditional_mass(
            self.integrate_local(0.0, t1)?,
            self.conditional_default_prob(t1, t2)?,
        )
    }

    /// Unconditional default probability between two dates, `S(start) - S(end)`.
    ///
    /// The date form of [`Self::default_prob`]: the probability, seen from the
    /// base date, that default happens after `start` and by `end`.
    ///
    /// # Arguments
    ///
    /// * `start` - Interval start on or after [`base_date`](Self::base_date).
    /// * `end` - Interval end on or after `start`. Equal dates return `0.0`.
    ///
    /// # Errors
    ///
    /// Returns an error if `start < base_date()`, `end < start`, day-count
    /// mapping fails, or local integration underflows a positive contribution.
    #[must_use = "computed default probability should not be discarded"]
    pub fn default_prob_on_dates(&self, start: Date, end: Date) -> crate::Result<f64> {
        let (_, _, history) = self.integrated_between_dates_classified(self.base, start)?;
        unconditional_mass(history, self.conditional_default_prob_on_dates(start, end)?)
    }

    /// Default probability on `[t1, t2]` conditional on survival to `t1`.
    ///
    /// Evaluates `1 - exp(-∫_{t1}^{t2} λ(u) du)` over the local intensity
    /// intervals, so a small probability stays accurate after a long history.
    ///
    /// # Arguments
    ///
    /// * `t1` - Finite non-negative conditioning year fraction (`t1 >= 0.0`).
    /// * `t2` - Finite end year fraction (`t2 >= t1`). Equal times return `0.0`.
    ///
    /// # Errors
    ///
    /// Returns an error if `t1` or `t2` is non-finite, `t1 < 0.0`, `t2 < t1`,
    /// or local integration underflows a positive contribution.
    #[must_use = "computed conditional default probability should not be discarded"]
    pub fn conditional_default_prob(&self, t1: f64, t2: f64) -> crate::Result<f64> {
        if !t1.is_finite() || !t2.is_finite() || t1 < 0.0 || t2 < t1 {
            return Err(crate::Error::Validation(format!(
                "conditional_default_prob requires finite 0 <= t1 <= t2 (got t1={t1}, t2={t2})"
            )));
        }
        if exact_f64_eq(t1, t2) {
            return Ok(0.0);
        }
        match self.integrate_local(t1, t2)? {
            HazardIntegral::Finite(v) => hazard_to_pd(v),
            HazardIntegral::Overflow => Ok(1.0),
        }
    }

    /// Default probability between two dates, conditional on survival to `start`.
    ///
    /// The date form of [`Self::conditional_default_prob`]. Evaluates
    /// `1 - exp(-∫_{start}^{end} λ(u) du)` directly over the local intensity
    /// intervals (using the retained source clock when conditioned).
    ///
    /// # Arguments
    ///
    /// * `start` - Conditioning date on or after [`base_date`](Self::base_date).
    /// * `end` - End date on or after `start`. Equal dates return `0.0`.
    ///
    /// # Errors
    ///
    /// Returns an error if `start < base_date()`, `end < start`, day-count
    /// mapping fails, or local integration underflows a positive contribution.
    #[must_use = "computed conditional default probability should not be discarded"]
    pub fn conditional_default_prob_on_dates(&self, start: Date, end: Date) -> crate::Result<f64> {
        let (_, _, integral) = self.integrated_between_dates_classified(start, end)?;
        match integral {
            HazardIntegral::Finite(v) => hazard_to_pd(v),
            HazardIntegral::Overflow => Ok(1.0),
        }
    }

    /// Left-continuous piecewise-constant hazard intensity `λ(t)` at time `t >= 0`.
    ///
    /// Intensity `λᵢ` applies on `(tᵢ₋₁, tᵢ]` (`t₀ = 0`), with `hazard_rate(0.0)
    /// == λ₁` as the right limit at origin and constant tail `λₙ` beyond `tₙ`.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite non-negative year fraction from [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `t` is non-finite or `t < 0.0`.
    #[must_use = "computed hazard rate should not be discarded"]
    pub fn hazard_rate(&self, t: f64) -> crate::Result<f64> {
        if !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "HazardCurve::hazard_rate requires finite non-negative time t >= 0, got {t}"
            )));
        }
        let base = Self::hazard_rate_slices(&self.knots, &self.lambdas, t);
        if self.adjustment.is_zero() {
            return Ok(base);
        }
        let x = self.offset() + t;
        let delta = if exact_f64_eq(t, 0.0) {
            self.adjustment.value_right(x)
        } else {
            self.adjustment.value_left(x)
        };
        Ok((base + delta).max(0.0))
    }

    /// Survival probability on a specific calendar date `date >= base_date()`.
    ///
    /// Conditioned views evaluate directly from [`base_date`](Self::base_date)
    /// using the retained source clock and intensity schedule.
    ///
    /// # Arguments
    ///
    /// * `date` - Target calendar date on or after [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `date < base_date()`, day-count mapping fails, or
    /// local integration fails.
    #[inline]
    #[must_use = "computed survival probability should not be discarded"]
    pub fn sp_on_date(&self, date: Date) -> crate::Result<f64> {
        if date < self.base {
            return Err(crate::Error::Validation(format!(
                "sp_on_date date {date} precedes HazardCurve base_date ({})",
                self.base
            )));
        }
        if let Some(src) = &self.source {
            let end_t = self.source_year_fraction_to(src, date)?;
            if !end_t.is_finite() || end_t < src.offset {
                return Err(crate::Error::Validation(format!(
                    "mapped date {date} must be finite and >= condition offset {}",
                    src.offset
                )));
            }
            if date == self.base || exact_f64_eq(end_t, src.offset) {
                return Ok(1.0);
            }
            return Ok(match self.integrate_source(src, src.offset, end_t)? {
                HazardIntegral::Finite(v) => (-v).exp(),
                HazardIntegral::Overflow => 0.0,
            });
        }
        let t = self.year_fraction_to(date)?;
        self.sp(t)
    }

    /// Hazard intensity on a specific calendar date `date >= base_date()`.
    ///
    /// # Arguments
    ///
    /// * `date` - Target calendar date on or after [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `date < base_date()` or day-count calculation fails.
    #[inline]
    #[must_use = "computed hazard rate should not be discarded"]
    pub fn hazard_rate_on_date(&self, date: Date) -> crate::Result<f64> {
        if date < self.base {
            return Err(crate::Error::Validation(format!(
                "hazard_rate_on_date date {date} precedes HazardCurve base_date ({})",
                self.base
            )));
        }
        if let Some(src) = &self.source {
            let t = self.source_year_fraction_to(src, date)?;
            if !t.is_finite() || t < src.offset {
                return Err(crate::Error::Validation(format!(
                    "mapped date {date} must be finite and >= condition offset {}",
                    src.offset
                )));
            }
            if date == self.base || exact_f64_eq(t, src.offset) {
                let base = self.lambdas[0];
                if self.adjustment.is_zero() {
                    return Ok(base);
                }
                return Ok((base + self.adjustment.value_right(src.offset)).max(0.0));
            }
            let base = Self::hazard_rate_in_pairs(&src.knot_points, t);
            if self.adjustment.is_zero() {
                return Ok(base);
            }
            return Ok((base + self.adjustment.value_left(t)).max(0.0));
        }
        let t = self.year_fraction_to(date)?;
        self.hazard_rate(t)
    }

    /// Evaluate survival probabilities at the provided calendar dates (`date >= base_date()`).
    ///
    /// # Arguments
    ///
    /// * `dates` - Calendar dates on or after [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if any date precedes `base_date()` or day-count
    /// calculation fails. No partial vector is returned on error.
    #[must_use = "computed survival probabilities should not be discarded"]
    pub fn survival_at_dates(&self, dates: &[Date]) -> crate::Result<Vec<f64>> {
        dates.iter().map(|&date| self.sp_on_date(date)).collect()
    }

    /// Unique identifier used to register and resolve this hazard curve.
    pub fn id(&self) -> &CurveId {
        &self.id
    }

    /// Curve valuation **base date**.
    pub fn base_date(&self) -> Date {
        self.base
    }

    /// Original unconditioned base date anchoring source hazard coordinates.
    #[inline]
    pub fn source_base_date(&self) -> Date {
        self.source.as_ref().map_or(self.base, |s| s.base_date)
    }

    /// Day-count context of the curve's time axis (including holiday calendar if set).
    #[must_use]
    pub fn day_count_context(&self) -> crate::dates::DayCountContext<'static> {
        crate::dates::DayCountContext {
            calendar: self.calendar.as_ref().map(|cal| cal.calendar),
            ..crate::dates::DayCountContext::default()
        }
    }

    /// Canonical registered identifier of the curve's holiday calendar, if any.
    #[must_use]
    pub fn calendar_id(&self) -> Option<&str> {
        self.calendar.as_ref().map(|cal| cal.id.as_str())
    }

    /// Evaluate piecewise-constant hazard intensity `λ(t)` on the curve's original source clock.
    ///
    /// # Arguments
    ///
    /// * `source_t` - Non-negative time in curve day-count years measured from
    ///   [`Self::source_base_date`].
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if `source_t` is non-finite or negative.
    pub fn source_hazard_rate(&self, source_t: f64) -> crate::Result<f64> {
        if !source_t.is_finite() || source_t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "source hazard time must be finite and non-negative, got {source_t}"
            )));
        }
        if let Some(src) = &self.source {
            let base = Self::hazard_rate_in_pairs(&src.knot_points, source_t);
            if self.adjustment.is_zero() {
                return Ok(base);
            }
            let delta = if exact_f64_eq(source_t, 0.0) {
                self.adjustment.value_right(0.0)
            } else {
                self.adjustment.value_left(source_t)
            };
            return Ok((base + delta).max(0.0));
        }
        self.hazard_rate(source_t)
    }

    /// Original ending times in source-clock years and their annual decimal intensities.
    ///
    /// Conditioning retains this grid. The last [`Self::len`] entries correspond
    /// in order to the current view's pillars, including its single flat-tail
    /// pillar when all original maturities have passed.
    pub fn iter_source_knots(&self) -> impl ExactSizeIterator<Item = (f64, f64)> + '_ {
        let count = self
            .source
            .as_ref()
            .map_or(self.len(), |source| source.knot_points.len());
        (0..count).map(|index| match &self.source {
            Some(source) => source.knot_points[index],
            None => (self.knots[index], self.lambdas[index]),
        })
    }

    /// Recovery rate metadata used when mapping spreads and hazards during bootstrap.
    pub fn recovery_rate(&self) -> f64 {
        self.recovery_rate
    }

    /// Day count convention associated with this curve's time axis.
    pub fn day_count(&self) -> DayCount {
        self.day_count
    }

    /// Currency of the protection leg.
    pub fn currency(&self) -> Option<Currency> {
        self.currency
    }

    /// Issuer name metadata.
    pub fn issuer(&self) -> Option<&str> {
        self.issuer.as_deref()
    }

    /// Debt seniority metadata associated with this curve.
    #[inline]
    #[must_use]
    pub const fn seniority(&self) -> Option<Seniority> {
        self.seniority
    }

    /// Opaque FX policy stamp set by the curve constructor.
    #[inline]
    pub fn fx_policy(&self) -> Option<&str> {
        self.fx_policy.as_deref()
    }

    /// Knot coordinates in years from the base date, in increasing order.
    pub fn knots(&self) -> &[f64] {
        &self.knots
    }

    /// Continuous decimal hazard intensities per year, aligned with the knots.
    pub fn hazard_rates(&self) -> &[f64] {
        &self.lambdas
    }

    /// Iterate over aligned knot years and continuous decimal hazard rates.
    pub fn iter_knots(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.knots.iter().copied().zip(self.lambdas.iter().copied())
    }

    /// Historical CDS observations and construction evidence. Presence alone
    /// cannot establish that these observations still fit the evaluator.
    #[inline]
    #[must_use]
    pub fn hazard_calibration(
        &self,
    ) -> Option<&crate::market_data::term_structures::HazardCalibrationRecipe> {
        self.hazard_calibration.as_ref()
    }

    /// Number of knot points in the curve.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.knots.len()
    }

    /// Returns `true` if the curve has no knot points.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.knots.is_empty()
    }

    /// Compute signed year fraction from `self.base` using the curve's calendar context.
    #[inline]
    fn year_fraction_to(&self, date: Date) -> crate::Result<f64> {
        signed_curve_year_fraction(self.base, date, self.day_count, self.calendar.as_ref())
    }

    /// Compute signed year fraction from `src.base_date` using the curve's calendar context.
    #[inline]
    fn source_year_fraction_to(
        &self,
        src: &HazardConditionSource,
        date: Date,
    ) -> crate::Result<f64> {
        signed_curve_year_fraction(src.base_date, date, self.day_count, self.calendar.as_ref())
    }
}
