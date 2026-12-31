//! Nelson-Siegel and Nelson-Siegel-Svensson parametric yield curves.
//!
//! Provides an analytic parametric factor curve defined by validated
//! Nelson-Siegel (NS) or Nelson-Siegel-Svensson (NSS) parameters on an explicit
//! source clock and optional continuous-zero shocks / dated conditioning views.

use super::common::{
    CurveCalendar, PiecewiseLinearAdjustment, signed_curve_year_fraction,
    stable_positive_log_ratio, validate_curve_clock,
};
use crate::{
    dates::{Date, DayCount, DayCountContext},
    market_data::{
        bumps::{BumpSpec, Bumpable},
        traits::Discounting,
    },
    math::{
        Compounding,
        interp::exact_f64_eq,
        stats::{frexp_exp, ldexp},
        summation::NeumaierAccumulator,
    },
    types::CurveId,
};
use serde::{Deserialize, Serialize};

/// Nelson-Siegel model variant selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NsVariant {
    /// Four-parameter Nelson-Siegel model.
    Ns,
    /// Six-parameter Nelson-Siegel-Svensson model.
    Nss,
}

/// Wire representation of [`NelsonSiegelModel`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(rename = "NelsonSiegelModel")]
#[serde(tag = "variant", rename_all = "snake_case", deny_unknown_fields)]
enum RawNelsonSiegelModel {
    /// Four-parameter Nelson-Siegel.
    Ns {
        beta0: f64,
        beta1: f64,
        beta2: f64,
        tau: f64,
    },
    /// Six-parameter Nelson-Siegel-Svensson.
    Nss {
        beta0: f64,
        beta1: f64,
        beta2: f64,
        beta3: f64,
        tau1: f64,
        tau2: f64,
    },
}

/// Validated Nelson-Siegel or Nelson-Siegel-Svensson model parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(with = "RawNelsonSiegelModel")]
#[serde(try_from = "RawNelsonSiegelModel", into = "RawNelsonSiegelModel")]
pub struct NelsonSiegelModel(RawNelsonSiegelModel);

impl From<NelsonSiegelModel> for RawNelsonSiegelModel {
    fn from(model: NelsonSiegelModel) -> Self {
        model.0
    }
}

impl TryFrom<RawNelsonSiegelModel> for NelsonSiegelModel {
    type Error = crate::Error;

    fn try_from(raw: RawNelsonSiegelModel) -> crate::Result<Self> {
        let model = Self(raw);
        model.validate()?;
        Ok(model)
    }
}

impl NelsonSiegelModel {
    /// Construct and validate a 4-parameter Nelson-Siegel model.
    ///
    /// # Arguments
    ///
    /// * `beta0` - Long-term rate level (decimal continuous rate).
    /// * `beta1` - Short-term slope component (`beta0 + beta1` is the origin short rate).
    /// * `beta2` - Medium-term hump component.
    /// * `tau` - Positive decay horizon in source-clock years (`tau > 0`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if any parameter is non-finite or `tau <= 0.0`.
    pub fn ns(beta0: f64, beta1: f64, beta2: f64, tau: f64) -> crate::Result<Self> {
        let model = Self(RawNelsonSiegelModel::Ns {
            beta0,
            beta1,
            beta2,
            tau,
        });
        model.validate()?;
        Ok(model)
    }

    /// Construct and validate a 6-parameter Nelson-Siegel-Svensson model.
    ///
    /// Equal or nearly equal `(tau1, tau2)` horizons are permitted.
    ///
    /// # Arguments
    ///
    /// * `beta0` - Long-term rate level (decimal continuous rate).
    /// * `beta1` - Short-term slope component.
    /// * `beta2` - First medium-term hump component associated with `tau1`.
    /// * `beta3` - Second medium-term hump component associated with `tau2`.
    /// * `tau1` - First positive decay horizon in source-clock years (`tau1 > 0`).
    /// * `tau2` - Second positive decay horizon in source-clock years (`tau2 > 0`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::Validation`] if any parameter is non-finite or
    /// `tau1 <= 0.0` or `tau2 <= 0.0`.
    pub fn nss(
        beta0: f64,
        beta1: f64,
        beta2: f64,
        beta3: f64,
        tau1: f64,
        tau2: f64,
    ) -> crate::Result<Self> {
        let model = Self(RawNelsonSiegelModel::Nss {
            beta0,
            beta1,
            beta2,
            beta3,
            tau1,
            tau2,
        });
        model.validate()?;
        Ok(model)
    }

    /// Model variant selector (`Ns` or `Nss`).
    #[must_use]
    pub const fn variant(&self) -> NsVariant {
        match self.0 {
            RawNelsonSiegelModel::Ns { .. } => NsVariant::Ns,
            RawNelsonSiegelModel::Nss { .. } => NsVariant::Nss,
        }
    }

    /// Asymptotic continuous rate `beta0`.
    #[must_use]
    pub const fn beta0(&self) -> f64 {
        match self.0 {
            RawNelsonSiegelModel::Ns { beta0, .. } | RawNelsonSiegelModel::Nss { beta0, .. } => {
                beta0
            }
        }
    }

    /// Short-end slope loading `beta1`.
    #[must_use]
    pub const fn beta1(&self) -> f64 {
        match self.0 {
            RawNelsonSiegelModel::Ns { beta1, .. } | RawNelsonSiegelModel::Nss { beta1, .. } => {
                beta1
            }
        }
    }

    /// Convert parameters to a flat vector for optimizer consumption.
    #[must_use]
    pub fn to_params_vec(&self) -> Vec<f64> {
        match self.0 {
            RawNelsonSiegelModel::Ns {
                beta0,
                beta1,
                beta2,
                tau,
            } => vec![beta0, beta1, beta2, tau],
            RawNelsonSiegelModel::Nss {
                beta0,
                beta1,
                beta2,
                beta3,
                tau1,
                tau2,
            } => vec![beta0, beta1, beta2, beta3, tau1, tau2],
        }
    }

    /// Construct from a flat parameter vector.
    ///
    /// # Arguments
    ///
    /// * `variant` - `Ns` (expects length 4) or `Nss` (expects length 6).
    /// * `params` - Parameter slice matching `(beta0, beta1, beta2, tau)` or
    ///   `(beta0, beta1, beta2, beta3, tau1, tau2)`.
    ///
    /// # Errors
    ///
    /// Returns an error if the vector length doesn't match the variant, any
    /// parameter is non-finite, or any decay horizon is non-positive.
    pub fn from_params_vec(variant: NsVariant, params: &[f64]) -> crate::Result<Self> {
        match variant {
            NsVariant::Ns => {
                if params.len() != 4 {
                    return Err(crate::Error::Validation(format!(
                        "NS requires 4 parameters, got {}",
                        params.len()
                    )));
                }
                Self::ns(params[0], params[1], params[2], params[3])
            }
            NsVariant::Nss => {
                if params.len() != 6 {
                    return Err(crate::Error::Validation(format!(
                        "NSS requires 6 parameters, got {}",
                        params.len()
                    )));
                }
                Self::nss(
                    params[0], params[1], params[2], params[3], params[4], params[5],
                )
            }
        }
    }

    /// Validate finite rate loadings and strictly positive decay horizons.
    pub fn validate(&self) -> crate::Result<()> {
        let finite = match self.0 {
            RawNelsonSiegelModel::Ns {
                beta0,
                beta1,
                beta2,
                tau,
            } => [beta0, beta1, beta2, tau].iter().all(|v| v.is_finite()),
            RawNelsonSiegelModel::Nss {
                beta0,
                beta1,
                beta2,
                beta3,
                tau1,
                tau2,
            } => [beta0, beta1, beta2, beta3, tau1, tau2]
                .iter()
                .all(|v| v.is_finite()),
        };
        if !finite {
            return Err(crate::Error::Validation(
                "Nelson-Siegel coefficients and decay horizons must be finite".to_string(),
            ));
        }
        match self.0 {
            RawNelsonSiegelModel::Ns { tau, .. } => {
                if tau <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "NS tau must be positive, got {tau}"
                    )));
                }
            }
            RawNelsonSiegelModel::Nss { tau1, tau2, .. } => {
                if tau1 <= 0.0 || tau2 <= 0.0 {
                    return Err(crate::Error::Validation(format!(
                        "NSS tau values must be positive, got tau1={tau1}, tau2={tau2}"
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Evaluate `t * scale` with exponent decomposition when direct product overflows/underflows.
fn checked_scaled_product(a: f64, b: f64) -> crate::Result<f64> {
    if exact_f64_eq(a, 0.0) || exact_f64_eq(b, 0.0) {
        return Ok(0.0);
    }
    if !a.is_finite() || !b.is_finite() {
        return Err(crate::Error::Computation(
            "parametric product has an unrepresentable coefficient".into(),
        ));
    }
    let direct = a * b;
    if direct.is_finite() && !exact_f64_eq(direct, 0.0) {
        return Ok(direct);
    }
    let ea = frexp_exp(a);
    let eb = frexp_exp(b);
    let ma = ldexp(a, -ea);
    let mb = ldexp(b, -eb);
    let prod_m = ma * mb;
    let total_e = ea.saturating_add(eb);
    let res = if total_e > i32::from(i16::MAX) {
        return Err(crate::Error::Validation(format!(
            "parametric product overflowed f64: {a} * {b}"
        )));
    } else if total_e < -1100 {
        0.0
    } else {
        ldexp(prod_m, total_e)
    };
    if !res.is_finite() {
        return Err(crate::Error::Validation(format!(
            "parametric product overflowed f64: {a} * {b}"
        )));
    }
    Ok(res)
}

/// Evaluate beta * scale * exp(-x) without first forming either a possibly
/// overflowing product or a subnormal exponential. At x < 2200 the fourth
/// root of the decay is normal, so use four copies with a shared exponent.
fn weighted_decay(beta: f64, scale: f64, x: f64) -> f64 {
    if beta == 0.0 || scale == 0.0 {
        return 0.0;
    }
    let e_beta = frexp_exp(beta);
    let e_scale = frexp_exp(scale);
    let root = (-0.25 * x).exp();
    let e_root = frexp_exp(root);
    let m = ldexp(root, -e_root);
    let weighted = ldexp(beta, -e_beta) * ldexp(scale, -e_scale) * m * m * m * m;
    ldexp(weighted, e_beta + e_scale + 4 * e_root)
}

/// Classify `t / tau` cleanly using log difference / `frexp` so neither overflow nor
/// premature underflow corrupts small-`x` or large-`x` regimes.
fn scaled_ratio(t: f64, tau: f64) -> (f64, i32) {
    let et = frexp_exp(t);
    let e_tau = frexp_exp(tau);
    let mt = ldexp(t, -et);
    let m_tau = ldexp(tau, -e_tau);
    (mt / m_tau, et - e_tau)
}

#[derive(Clone, Copy)]
enum ForwardMeasure {
    Integrated,
    Instantaneous,
}

/// Accumulate degree-16 Taylor series for a single decay scale `(m_x, e_x)` with `x <= 0.5`.
///
/// Combines primary `(b1, b2)` into `(b1 - n * b2)` (or secondary `(0, b3)` into `-n * b3`
/// by setting `b1 = 0, b2 = b3`).
fn accumulate_small_x_terms(
    t: f64,
    m_x: f64,
    e_x: i32,
    b1: f64,
    b2: f64,
    measure: ForwardMeasure,
    acc: &mut NeumaierAccumulator,
) -> crate::Result<()> {
    let mut fact_n = 1.0_f64;
    let mut pow_m = 1.0_f64;

    // e_x >= -62 guarantees x >= 2^-63, so its first 16 powers are normal.
    // For smaller exponents, keep the scale separate until after weighting.
    let (base, shift) = if e_x >= -62 {
        (ldexp(m_x, e_x), 0)
    } else {
        (m_x, e_x)
    };
    for n in 1..=16 {
        let nf = f64::from(n);
        fact_n *= nf;
        pow_m *= -base;

        let combo = (-nf).mul_add(b2, b1);
        if exact_f64_eq(combo, 0.0) {
            continue;
        }
        // f_n = (combo / n!) * (-x)^n
        let coeff_f = if combo.is_finite() {
            combo / fact_n
        } else {
            // n*b2 can overflow even when its factorial-weighted term fits.
            b1 / fact_n - b2 / (fact_n / nf)
        };
        let direct = coeff_f * pow_m;
        let term_f = if shift == 0 && direct.is_normal() {
            direct
        } else {
            let em = frexp_exp(pow_m);
            ldexp(coeff_f * ldexp(pow_m, -em), n * shift + em)
        };
        if !term_f.is_finite() {
            return Err(crate::Error::Validation(
                "parametric forward Taylor term overflowed f64".to_string(),
            ));
        }
        acc.add(match measure {
            ForwardMeasure::Integrated => checked_scaled_product(t / (nf + 1.0), term_f)?,
            ForwardMeasure::Instantaneous => term_f,
        })?;
    }
    Ok(())
}

/// Ordinary decay is safe to evaluate directly away from cancellation and underflow.
#[inline]
fn ordinary_decay(t: f64, tau: f64) -> Option<(f64, f64)> {
    if t >= 1e-290 && tau >= 1e-290 {
        let x = t / tau;
        if x > 0.5 && x < 700.0 {
            return Some((x, (-x).exp()));
        }
    }
    None
}

/// Add a single scale contribution to integrated forward `K(t)` for `t > 0`.
#[inline]
fn add_scale_k(
    t: f64,
    tau: f64,
    b1: f64,
    b2: f64,
    k_acc: &mut NeumaierAccumulator,
) -> crate::Result<()> {
    if let Some((x, decay)) = ordinary_decay(t, tau) {
        k_acc.add(checked_scaled_product((b1 + b2) * (1.0 - decay), tau)?)?;
        if !exact_f64_eq(b2, 0.0) {
            let weight = -b2 * t;
            k_acc.add(if weight.is_finite() {
                weight * decay
            } else {
                weighted_decay(-b2, t, x)
            })?;
        }
        return Ok(());
    }
    add_scaled_terms(t, tau, b1, b2, ForwardMeasure::Integrated, k_acc)
}

/// Add a single scale contribution to instantaneous forward `f(t)` for `t > 0`.
#[inline]
fn add_scale_f(
    t: f64,
    tau: f64,
    b1: f64,
    b2: f64,
    f_acc: &mut NeumaierAccumulator,
) -> crate::Result<()> {
    if let Some((x, decay)) = ordinary_decay(t, tau) {
        if !exact_f64_eq(b1, 0.0) {
            f_acc.add(b1 * decay)?;
        }
        if !exact_f64_eq(b2, 0.0) {
            let weight = b2 * x;
            f_acc.add(if weight.is_finite() {
                weight * decay
            } else {
                weighted_decay(b2, x, x)
            })?;
        }
        return Ok(());
    }
    add_scaled_terms(t, tau, b1, b2, ForwardMeasure::Instantaneous, f_acc)
}

/// Use the scaled expansion for small arguments or exceptional magnitudes.
fn add_scaled_terms(
    t: f64,
    tau: f64,
    b1: f64,
    b2: f64,
    measure: ForwardMeasure,
    acc: &mut NeumaierAccumulator,
) -> crate::Result<()> {
    let (m_x, e_x) = scaled_ratio(t, tau);
    // Check whether x = m_x * 2^e_x <= 0.5 without overflowing t/tau:
    // If e_x <= -2: x < 2 * 0.25 = 0.5. If e_x in -1..=0: check ldexp(m_x, e_x) <= 0.5.
    let in_small = e_x <= -2 || (e_x <= 0 && ldexp(m_x, e_x) <= 0.5);
    if in_small {
        acc.add(match measure {
            ForwardMeasure::Integrated => checked_scaled_product(t, b1)?,
            ForwardMeasure::Instantaneous => b1,
        })?;
        return accumulate_small_x_terms(t, m_x, e_x, b1, b2, measure, acc);
    }

    // Above 2200 even MAX^2 * exp(-x) rounds to zero. An exponent
    // of 13 guarantees x >= 4096, avoiding overflow when restoring x.
    if e_x >= 13 || ldexp(m_x, e_x) >= 2200.0 {
        if let ForwardMeasure::Integrated = measure {
            acc.add(checked_scaled_product(b1 + b2, tau)?)?;
        }
        return Ok(());
    }

    let x = ldexp(m_x, e_x);
    match measure {
        ForwardMeasure::Integrated => {
            let em1 = if x < 750.0 { -(-x).exp_m1() } else { 1.0 };
            acc.add(checked_scaled_product((b1 + b2) * em1, tau)?)?;
            acc.add(weighted_decay(-b2, t, x))
        }
        ForwardMeasure::Instantaneous => {
            acc.add(weighted_decay(b1, 1.0, x))?;
            acc.add(weighted_decay(b2, x, x))
        }
    }
}

/// Evaluate integrated forward `K(t)` only for `t >= 0`.
#[inline]
fn eval_source_k(model: &NelsonSiegelModel, t: f64) -> crate::Result<f64> {
    if exact_f64_eq(t, 0.0) {
        let short_rate = model.beta0() + model.beta1();
        if !short_rate.is_finite() {
            return Err(crate::Error::Validation(
                "parametric origin short rate overflowed f64".to_string(),
            ));
        }
        return Ok(0.0);
    }

    let mut k_acc = NeumaierAccumulator::new();
    match model.0 {
        RawNelsonSiegelModel::Ns {
            beta0,
            beta1,
            beta2,
            tau,
        } => {
            k_acc.add(checked_scaled_product(beta0, t)?)?;
            add_scale_k(t, tau, beta1, beta2, &mut k_acc)?;
        }
        RawNelsonSiegelModel::Nss {
            beta0,
            beta1,
            beta2,
            beta3,
            tau1,
            tau2,
        } => {
            k_acc.add(checked_scaled_product(beta0, t)?)?;
            if tau1.to_bits() == tau2.to_bits() && (beta2 + beta3).is_finite() {
                add_scale_k(t, tau1, beta1, beta2 + beta3, &mut k_acc)?;
            } else {
                add_scale_k(t, tau1, beta1, beta2, &mut k_acc)?;
                add_scale_k(t, tau2, 0.0, beta3, &mut k_acc)?;
            }
        }
    }

    let k = k_acc.get_total()?;
    if !k.is_finite() {
        return Err(crate::Error::Validation(format!(
            "parametric curve evaluation overflowed f64 at t={t}"
        )));
    }
    Ok(if exact_f64_eq(k, 0.0) { 0.0 } else { k })
}

/// Evaluate analytic instantaneous forward `f(t)` only for `t >= 0`.
#[inline]
fn eval_source_f(model: &NelsonSiegelModel, t: f64) -> crate::Result<f64> {
    if exact_f64_eq(t, 0.0) {
        let short_rate = model.beta0() + model.beta1();
        if !short_rate.is_finite() {
            return Err(crate::Error::Validation(
                "parametric origin short rate overflowed f64".to_string(),
            ));
        }
        return Ok(short_rate);
    }

    let mut f_acc = NeumaierAccumulator::new();
    match model.0 {
        RawNelsonSiegelModel::Ns {
            beta0,
            beta1,
            beta2,
            tau,
        } => {
            f_acc.add(beta0)?;
            add_scale_f(t, tau, beta1, beta2, &mut f_acc)?;
        }
        RawNelsonSiegelModel::Nss {
            beta0,
            beta1,
            beta2,
            beta3,
            tau1,
            tau2,
        } => {
            f_acc.add(beta0)?;
            if tau1.to_bits() == tau2.to_bits() && (beta2 + beta3).is_finite() {
                add_scale_f(t, tau1, beta1, beta2 + beta3, &mut f_acc)?;
            } else {
                add_scale_f(t, tau1, beta1, beta2, &mut f_acc)?;
                add_scale_f(t, tau2, 0.0, beta3, &mut f_acc)?;
            }
        }
    }

    let f = f_acc.get_total()?;
    if !f.is_finite() {
        return Err(crate::Error::Validation(format!(
            "parametric curve evaluation overflowed f64 at t={t}"
        )));
    }
    Ok(if exact_f64_eq(f, 0.0) { 0.0 } else { f })
}

/// Parametric yield curve based on Nelson-Siegel or Nelson-Siegel-Svensson models.
///
/// Retains original model parameters, source clock, and optional accumulated
/// continuous-zero adjustments cleanly through conditioning and shocks.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawParametricCurve", into = "RawParametricCurve")]
pub struct ParametricCurve {
    id: CurveId,
    base_date: Date,
    day_count: DayCount,
    calendar: Option<CurveCalendar>,
    model: NelsonSiegelModel,
    source_base_date: Date,
    adjustment: PiecewiseLinearAdjustment,
    offset: f64,
}

/// Raw serializable state of ParametricCurve.
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawParametricCurve {
    /// Curve identifier.
    id: String,
    /// Base date.
    #[schemars(with = "crate::wire::DateWire")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_date")]
    base_date: Date,
    /// Day count convention.
    day_count: DayCount,
    /// Registered holiday calendar id for Bus/252.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    calendar_id: Option<String>,
    /// Validated Nelson-Siegel model parameters.
    model: NelsonSiegelModel,
    /// Original anchor date when the curve has been conditioned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<crate::wire::DateWire>")]
    #[serde(deserialize_with = "crate::wire::DateWire::deserialize_optional")]
    source_base_date: Option<Date>,
    /// Accumulated continuous-zero shock adjustment on the source clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    adjustment: Option<PiecewiseLinearAdjustment>,
}

impl From<ParametricCurve> for RawParametricCurve {
    fn from(curve: ParametricCurve) -> Self {
        let has_adj = !curve.adjustment.is_zero();
        RawParametricCurve {
            id: curve.id.to_string(),
            base_date: curve.base_date,
            day_count: curve.day_count,
            calendar_id: curve.calendar.map(|c| c.id),
            model: curve.model,
            source_base_date: (curve.source_base_date != curve.base_date)
                .then_some(curve.source_base_date),
            adjustment: has_adj.then_some(curve.adjustment),
        }
    }
}

impl TryFrom<RawParametricCurve> for ParametricCurve {
    type Error = crate::Error;

    fn try_from(raw: RawParametricCurve) -> crate::Result<Self> {
        let mut builder = ParametricCurve::builder(raw.id)
            .base_date(raw.base_date)
            .day_count(raw.day_count)
            .calendar_id_opt(raw.calendar_id)
            .model(raw.model)
            .source_base_date_opt(raw.source_base_date);
        builder.adjustment = raw.adjustment;
        builder.build()
    }
}

impl ParametricCurve {
    /// Start building a parametric curve with explicit required clock and model.
    #[must_use]
    pub fn builder(id: impl Into<CurveId>) -> ParametricCurveBuilder {
        ParametricCurveBuilder {
            id: id.into(),
            base_date: None,
            day_count: None,
            calendar_id: None,
            model: None,
            source_base_date: None,
            adjustment: None,
        }
    }

    /// Original untransformed anchor date for conditioned curves, or `base_date()` otherwise.
    #[must_use]
    #[inline]
    pub fn source_base_date(&self) -> Date {
        self.source_base_date
    }

    /// Access the validated model parameters.
    #[must_use]
    pub fn params(&self) -> &NelsonSiegelModel {
        &self.model
    }

    /// Canonical id of the curve's time-axis holiday calendar, if any.
    #[must_use]
    pub fn calendar_id(&self) -> Option<&str> {
        self.calendar.as_ref().map(|cal| cal.id.as_str())
    }

    /// Day-count context carrying the resolved calendar, if any.
    #[must_use]
    pub fn day_count_context(&self) -> DayCountContext<'static> {
        DayCountContext {
            calendar: self.calendar.as_ref().map(|cal| cal.calendar),
            ..DayCountContext::default()
        }
    }

    fn eval_inst_forward_at_source_time(&self, source_time: f64) -> crate::Result<f64> {
        if !source_time.is_finite() || source_time < 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve query time must lie on original source domain t >= 0, got source_time={source_time}"
            )));
        }
        let f_src = eval_source_f(&self.model, source_time)?;
        let adj_deriv = self.adjustment.value_with_left_interior(source_time, 0.0);
        let inst_fwd = f_src - adj_deriv;
        if !inst_fwd.is_finite() {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve instantaneous forward overflowed at source_t={source_time}"
            )));
        }
        Ok(if exact_f64_eq(inst_fwd, 0.0) {
            0.0
        } else {
            inst_fwd
        })
    }

    #[inline]
    fn eval_net_k_at_source_time(&self, source_time: f64) -> crate::Result<f64> {
        if !source_time.is_finite() || source_time < 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve query time must lie on original source domain t >= 0, got source_time={source_time}"
            )));
        }
        let k_src = eval_source_k(&self.model, source_time)?;
        let k_orig = if exact_f64_eq(self.offset, 0.0) {
            0.0
        } else {
            eval_source_k(&self.model, self.offset)?
        };
        let adj_int = self.adjustment.checked_integral(self.offset, source_time)?;
        Ok((k_src - k_orig) - adj_int)
    }

    #[inline]
    fn eval_df_at_source_time(&self, source_time: f64) -> crate::Result<f64> {
        let net_k = self.eval_net_k_at_source_time(source_time)?;
        let df = (-net_k).exp();
        if !df.is_finite() || df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve discount factor overflowed or underflowed at source_t={source_time}"
            )));
        }
        Ok(if exact_f64_eq(source_time, self.offset) {
            1.0
        } else {
            df
        })
    }

    fn validate_at_source_time(&self, source_time: f64) -> crate::Result<()> {
        self.eval_df_at_source_time(source_time)?;
        self.eval_inst_forward_at_source_time(source_time)?;
        Ok(())
    }

    /// Discount factor at non-negative time `t` (years from `base_date`).
    ///
    /// # Arguments
    ///
    /// * `t` - Finite non-negative year fraction from [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `t` is non-finite or negative, or if the evaluated
    /// factor underflows to zero or overflows `f64`.
    #[inline]
    #[must_use = "computed discount factor should not be discarded"]
    pub fn df(&self, t: f64) -> crate::Result<f64> {
        if !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::df requires finite non-negative time t >= 0, got {t}"
            )));
        }
        self.eval_df_at_source_time(self.offset + t)
    }

    /// Discount factor on calendar date `date >= source_base_date()`.
    ///
    /// # Arguments
    ///
    /// * `date` - Target calendar date on or after [`source_base_date`](Self::source_base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `date` precedes [`source_base_date`](Self::source_base_date),
    /// day-count mapping fails, or factor evaluation fails.
    #[inline]
    #[must_use = "computed discount factor should not be discarded"]
    pub fn df_on_date(&self, date: Date) -> crate::Result<f64> {
        if date < self.source_base_date {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::df_on_date date ({date}) precedes source_base_date ({})",
                self.source_base_date
            )));
        }
        let source_t = signed_curve_year_fraction(
            self.source_base_date,
            date,
            self.day_count,
            self.calendar.as_ref(),
        )?;
        self.eval_df_at_source_time(source_t)
    }

    /// Zero rate at strictly positive horizon `t > 0` under `compounding`.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite strictly positive year fraction from [`base_date`](Self::base_date).
    /// * `compounding` - Explicit compounding convention (`Continuous`,
    ///   `Periodic(m)`, or `Simple`).
    ///
    /// # Errors
    ///
    /// Returns an error if `t <= 0` or non-finite, discount-factor evaluation
    /// fails, or scalar rate conversion fails.
    #[inline]
    #[must_use = "computed zero rate should not be discarded"]
    pub fn zero_rate(&self, t: f64, compounding: Compounding) -> crate::Result<f64> {
        if !t.is_finite() || t <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::zero_rate requires finite strictly positive time t > 0, got {t}"
            )));
        }
        let source_t = self.offset + t;
        let net_k = self.eval_net_k_at_source_time(source_t)?;
        if matches!(compounding, Compounding::Continuous)
            && net_k.is_finite()
            && net_k.abs() <= 700.0
        {
            if exact_f64_eq(net_k, 0.0) {
                return Ok(0.0);
            }
            let rate = net_k / t;
            if rate.is_finite() && rate != 0.0 {
                return Ok(rate);
            }
        }
        let df = (-net_k).exp();
        if !df.is_finite() || df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve discount factor overflowed or underflowed at source_t={source_t}"
            )));
        }
        compounding.rate_from_df(df, t)
    }

    /// Zero rate on calendar date `date > base_date()` under `compounding`.
    ///
    /// The horizon is the difference between the original source clock's
    /// coordinates for `date` and `base_date()`.
    ///
    /// # Arguments
    ///
    /// * `date` - Calendar date strictly after [`base_date`](Self::base_date).
    /// * `compounding` - Explicit compounding convention.
    ///
    /// # Errors
    ///
    /// Returns an error if mapped `t <= 0`, day-count mapping fails, or rate
    /// inversion fails.
    #[inline]
    #[must_use = "computed zero rate should not be discarded"]
    pub fn zero_rate_on_date(&self, date: Date, compounding: Compounding) -> crate::Result<f64> {
        let source_t = signed_curve_year_fraction(
            self.source_base_date,
            date,
            self.day_count,
            self.calendar.as_ref(),
        )?;
        let t = source_t - self.offset;
        if !t.is_finite() || t <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::zero_rate_on_date requires mapped horizon t > 0, got {t} at {date}"
            )));
        }
        let net_k = self.eval_net_k_at_source_time(source_t)?;
        if matches!(compounding, Compounding::Continuous)
            && net_k.is_finite()
            && net_k.abs() <= 700.0
        {
            if exact_f64_eq(net_k, 0.0) {
                return Ok(0.0);
            }
            let rate = net_k / t;
            if rate.is_finite() && rate != 0.0 {
                return Ok(rate);
            }
        }
        let df = (-net_k).exp();
        if !df.is_finite() || df <= 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve discount factor overflowed or underflowed at source_t={source_t}"
            )));
        }
        compounding.rate_from_df(df, t)
    }

    /// Continuously compounded interval forward rate `-ln(DF(t2)/DF(t1)) / (t2 - t1)`.
    ///
    /// # Arguments
    ///
    /// * `t1` - Finite non-negative interval start time in years.
    /// * `t2` - Finite interval end time strictly greater than `t1`.
    ///
    /// # Errors
    ///
    /// Returns an error if `t1` or `t2` is non-finite, `t1 < 0.0`, `t2 <= t1`,
    /// or endpoint factor evaluation or log extraction fails.
    #[inline]
    #[must_use = "computed forward rate should not be discarded"]
    pub fn forward(&self, t1: f64, t2: f64) -> crate::Result<f64> {
        if !t1.is_finite() || !t2.is_finite() || t1 < 0.0 || t2 <= t1 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::forward requires finite 0 <= t1 < t2, got [{t1}, {t2}]"
            )));
        }
        let dt = t2 - t1;
        let k1 = self.eval_net_k_at_source_time(self.offset + t1)?;
        let k2 = self.eval_net_k_at_source_time(self.offset + t2)?;
        let neg_log = if k1.is_finite() && k2.is_finite() && k1.abs() <= 700.0 && k2.abs() <= 700.0
        {
            k2 - k1
        } else {
            let df1 = self.df(t1)?;
            let df2 = self.df(t2)?;
            stable_positive_log_ratio(df1, df2)?
        };
        let rate = neg_log / dt;
        if !rate.is_finite() || (!exact_f64_eq(neg_log, 0.0) && exact_f64_eq(rate, 0.0)) {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::forward overflowed or underflowed over [{t1}, {t2}]"
            )));
        }
        Ok(if exact_f64_eq(rate, 0.0) { 0.0 } else { rate })
    }

    /// Analytic instantaneous forward rate `-D'(t) / D(t)` at `t >= 0`.
    ///
    /// On an unshocked unconditioned curve at `t = 0.0`, evaluates `beta0 + beta1`.
    ///
    /// # Arguments
    ///
    /// * `t` - Finite non-negative year fraction from [`base_date`](Self::base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `t` is non-finite or negative, or if factor or
    /// derivative evaluation fails.
    #[inline]
    #[must_use = "computed instantaneous forward rate should not be discarded"]
    pub fn instantaneous_forward(&self, t: f64) -> crate::Result<f64> {
        if !t.is_finite() || t < 0.0 {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::instantaneous_forward requires finite t >= 0, got {t}"
            )));
        }
        self.eval_inst_forward_at_source_time(self.offset + t)
    }

    /// Apply a continuous-zero shock overlay in-place on the retained analytic source.
    pub(crate) fn bump_in_place(&mut self, spec: &BumpSpec) -> crate::Result<()> {
        let rate = spec.resolve_additive_or_error("ParametricCurve")?;
        if exact_f64_eq(rate, 0.0) {
            return Ok(());
        }
        let mut next = self.clone();
        next.adjustment
            .add_bump(self.offset, rate, spec.bump_type)?;
        next.adjustment.validate()?;
        if let crate::market_data::bumps::BumpType::TriangularKeyRate {
            prev_bucket,
            target_bucket,
            next_bucket,
        } = spec.bump_type
        {
            for rel_t in prev_bucket
                .into_iter()
                .chain([target_bucket])
                .chain(next_bucket)
            {
                let src_t = self.offset + rel_t;
                if src_t >= 0.0 {
                    next.validate_at_source_time(src_t)?;
                }
            }
        } else {
            let _ = next.df(1.0)?;
        }
        *self = next;
        Ok(())
    }

    /// Curve identifier.
    #[must_use]
    #[inline]
    pub fn id(&self) -> &CurveId {
        &self.id
    }

    /// Base date of the curve.
    #[must_use]
    #[inline]
    pub fn base_date(&self) -> Date {
        self.base_date
    }

    /// Day count convention.
    #[must_use]
    #[inline]
    pub fn day_count(&self) -> DayCount {
        self.day_count
    }

    /// Condition the curve to `reference_date >= source_base_date()`, retaining its
    /// original model, source clock, and continuous-zero shocks.
    ///
    /// # Arguments
    ///
    /// * `reference_date` - Target valuation anchor date on or after [`source_base_date`](Self::source_base_date).
    ///
    /// # Errors
    ///
    /// Returns an error if `reference_date < source_base_date()`, day-count
    /// calculation fails, or the discount factor at `reference_date` cannot be admitted.
    pub fn condition(&self, reference_date: Date) -> crate::Result<Self> {
        if reference_date < self.source_base_date {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve::condition requires reference_date ({reference_date}) on or after source_base_date ({})",
                self.source_base_date
            )));
        }
        let new_offset = signed_curve_year_fraction(
            self.source_base_date,
            reference_date,
            self.day_count,
            self.calendar.as_ref(),
        )?;
        if !new_offset.is_finite() || new_offset < 0.0 {
            return Err(crate::Error::Validation(
                "conditioned offset must be finite and non-negative".to_string(),
            ));
        }
        self.validate_at_source_time(new_offset)?;
        if reference_date == self.base_date {
            return Ok(self.clone());
        }
        let mut conditioned = self.clone();
        conditioned.base_date = reference_date;
        conditioned.offset = new_offset;
        Ok(conditioned)
    }
}

impl Discounting for ParametricCurve {
    fn source_snapshot(&self) -> crate::Result<std::sync::Arc<[u8]>> {
        serde_json::to_vec(&("ParametricCurve", self))
            .map(Into::into)
            .map_err(|e| crate::Error::Validation(e.to_string()))
    }

    fn id(&self) -> &CurveId {
        &self.id
    }

    fn base_date(&self) -> Date {
        self.base_date
    }

    fn source_base_date(&self) -> Date {
        ParametricCurve::source_base_date(self)
    }

    fn day_count(&self) -> DayCount {
        self.day_count
    }

    fn day_count_context(&self) -> DayCountContext<'_> {
        ParametricCurve::day_count_context(self)
    }

    fn df(&self, t: f64) -> crate::Result<f64> {
        ParametricCurve::df(self, t)
    }

    fn df_on_date(&self, date: Date) -> crate::Result<f64> {
        ParametricCurve::df_on_date(self, date)
    }

    fn instantaneous_forward(&self, t: f64) -> crate::Result<f64> {
        ParametricCurve::instantaneous_forward(self, t)
    }
}

impl Bumpable for ParametricCurve {
    /// Apply an additive continuous-zero shock on the retained analytic source.
    fn apply_bump(&self, spec: BumpSpec) -> crate::Result<Self> {
        let mut bumped = self.clone();
        bumped.bump_in_place(&spec)?;
        Ok(bumped)
    }
}

/// Builder for [`ParametricCurve`].
pub struct ParametricCurveBuilder {
    id: CurveId,
    base_date: Option<Date>,
    day_count: Option<DayCount>,
    calendar_id: Option<String>,
    model: Option<NelsonSiegelModel>,
    source_base_date: Option<Date>,
    adjustment: Option<PiecewiseLinearAdjustment>,
}

impl ParametricCurveBuilder {
    /// Set the base date.
    pub fn base_date(mut self, date: Date) -> Self {
        self.base_date = Some(date);
        self
    }

    /// Set the explicit supported curve day-count convention.
    pub fn day_count(mut self, day_count: DayCount) -> Self {
        self.day_count = Some(day_count);
        self
    }

    /// Set the registered holiday calendar for `Bus/252`.
    pub fn calendar_id(mut self, calendar_id: impl Into<String>) -> Self {
        self.calendar_id = Some(calendar_id.into());
        self
    }

    /// Optionally set the holiday calendar id.
    pub fn calendar_id_opt(mut self, calendar_id: Option<String>) -> Self {
        self.calendar_id = calendar_id;
        self
    }

    /// Set the validated Nelson-Siegel model parameters.
    pub fn model(mut self, model: NelsonSiegelModel) -> Self {
        self.model = Some(model);
        self
    }

    fn source_base_date_opt(mut self, source_base_date: Option<Date>) -> Self {
        self.source_base_date = source_base_date;
        self
    }

    /// Build the parametric curve.
    ///
    /// # Errors
    ///
    /// Returns an error if `base_date`, `day_count`, or `model` was not
    /// supplied, if the day-count convention is unsupported or lacks a `Bus/252`
    /// calendar, if `base_date` precedes `source_base_date`, or if evaluating
    /// the normalization factor fails.
    pub fn build(self) -> crate::Result<ParametricCurve> {
        let base_date = self
            .base_date
            .ok_or(crate::Error::Validation("base_date is required".into()))?;
        let day_count = self
            .day_count
            .ok_or(crate::Error::Validation("day_count is required".into()))?;
        let model = self
            .model
            .ok_or(crate::Error::Validation("model is required".into()))?;
        model.validate()?;
        let calendar = validate_curve_clock(
            "ParametricCurve",
            self.id.as_str(),
            day_count,
            self.calendar_id.as_deref(),
        )?;

        let source_base_date = self.source_base_date.unwrap_or(base_date);
        if base_date < source_base_date {
            return Err(crate::Error::Validation(format!(
                "ParametricCurve base_date ({base_date}) cannot precede source_base_date ({source_base_date})"
            )));
        }
        let offset =
            signed_curve_year_fraction(source_base_date, base_date, day_count, calendar.as_ref())?;
        if !offset.is_finite() || offset < 0.0 {
            return Err(crate::Error::Validation(
                "ParametricCurve condition offset must be finite and non-negative".to_string(),
            ));
        }
        let adjustment = self.adjustment.unwrap_or_default();
        adjustment.validate()?;

        let curve = ParametricCurve {
            id: self.id,
            base_date,
            day_count,
            calendar,
            model,
            source_base_date,
            adjustment,
            offset,
        };
        curve.validate_at_source_time(offset)?;
        Ok(curve)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn base_date() -> Date {
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date")
    }

    #[test]
    fn parametric_curve_discount_and_origin_short_rate() {
        let curve = ParametricCurve::builder("USD-NS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.03, -0.01, 0.005, 2.0).expect("valid model"))
            .build()
            .expect("valid curve");

        assert_eq!(curve.df(0.0).expect("origin df"), 1.0);
        assert!(curve.df(1.0).expect("1y df") < 1.0);
        assert!(curve.df(5.0).expect("5y df") < curve.df(1.0).expect("1y df"));
        assert!((curve.instantaneous_forward(0.0).expect("f(0)") - 0.02).abs() < 1e-15);
        assert!(curve.zero_rate(0.0, Compounding::Continuous).is_err());
        assert!(curve.df(-0.1).is_err());
        assert!(
            curve
                .df_on_date(base_date() - time::Duration::days(1))
                .is_err()
        );
    }

    #[test]
    fn nss_equal_taus_are_allowed() {
        let model = NelsonSiegelModel::nss(0.04, -0.02, 0.01, 0.005, 2.0, 2.0).expect("equal tau");
        let curve = ParametricCurve::builder("NSS-EQ")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("equal taus valid");
        let combined = ParametricCurve::builder("NS-COMB")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.04, -0.02, 0.015, 2.0).expect("ns"))
            .build()
            .expect("combined ns");
        // Decimal integration of the Nelson–Siegel basis at each adjacent binary64
        // expiry. Relative discount and integrated-rate errors include exp rounding.
        for (t, discount, k, forward) in [
            (
                0.9999999999999999,
                0.973393025498489,
                0.02696734670143683,
                0.03241836675359208,
            ),
            (
                1.0,
                0.973393025498489,
                0.026967346701436832,
                0.03241836675359208,
            ),
            (
                1.0000000000000002,
                0.973393025498489,
                0.02696734670143684,
                0.03241836675359208,
            ),
            (
                2.9999999999999996,
                0.9028575911273986,
                0.10219044439480494,
                0.040557825400371075,
            ),
            (
                3.0,
                0.9028575911273986,
                0.10219044439480496,
                0.040557825400371075,
            ),
            (
                3.0000000000000004,
                0.9028575911273986,
                0.10219044439480497,
                0.040557825400371075,
            ),
            (
                1399.9999999999998,
                4.828941656180067e-25,
                55.989999999999995,
                0.04,
            ),
            (1400.0, 4.8289416561800225e-25, 55.99, 0.04),
            (
                1400.0000000000002,
                4.828941656179978e-25,
                55.99000000000001,
                0.04,
            ),
        ] {
            let df = curve.df(t).expect("discount");
            let fwd = curve.instantaneous_forward(t).expect("forward");
            assert_eq!(df.to_bits(), combined.df(t).unwrap().to_bits());
            assert_eq!(
                fwd.to_bits(),
                combined.instantaneous_forward(t).unwrap().to_bits()
            );
            assert!((df - discount).abs() < 1e-14 * discount);
            assert!((eval_source_k(curve.params(), t).unwrap() - k).abs() < 1e-14);
            assert!((fwd - forward).abs() < 1e-15);
        }
    }

    #[test]
    fn small_decay_preserves_weighted_terms_across_the_scaling_boundary() {
        // Decimal integration with 900 digits resolves even the final
        // subnormal decay ratio. Compare the correctly rounded limits exactly.
        for (tau, t, k, forward) in [
            (
                1.8446744073709552e+19,
                3.9999999999999996,
                7.999999999999998,
                3.9999999999999996,
            ),
            (1.8446744073709552e+19, 4.0, 8.0, 4.0),
            (
                1.8446744073709552e+19,
                4.000000000000001,
                8.000000000000004,
                4.000000000000001,
            ),
            (
                1.0715086071862673e+301,
                7.346839692639297e-40,
                2.698802673467014e-79,
                7.346839692639297e-40,
            ),
        ] {
            let model = NelsonSiegelModel::ns(0., 0., tau, tau).expect("valid decay");
            assert_eq!(eval_source_f(&model, t).unwrap(), forward);
            assert_eq!(eval_source_k(&model, t).unwrap(), k);
        }
    }

    #[test]
    fn weighted_exponentials_and_cancellations_preserve_requested_rates() {
        // CORE-MARKET-07, direct integrated and instantaneous formulas in
        // 900-digit Decimal on the binary64 inputs. Tolerances allow the
        // exponent split, Taylor weights and final binary64 conversions.
        let tail = ParametricCurve::builder("WEIGHTED-TAIL")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.0, -1e308, 1e308, 1.0).unwrap())
            .build()
            .unwrap();
        assert!(
            (tail.zero_rate(750.0, Compounding::Continuous).unwrap() + 1.9016849634750064e-18)
                .abs()
                < 5e-33
        );
        assert!(
            (tail.instantaneous_forward(750.0).unwrap() - 1.4243620376427798e-15).abs() < 5e-30
        );

        let small = ParametricCurve::builder("SECOND-ORDER")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(-1e308, 1e308, 1e308, 1.0).unwrap())
            .build()
            .unwrap();
        assert!(
            (small.zero_rate(1e-200, Compounding::Continuous).unwrap() + 1.6666666666666667e-93)
                .abs()
                < 5e-108
        );
        assert!((small.instantaneous_forward(1e-200).unwrap() + 5e-93).abs() < 1e-107);

        let ratio = ParametricCurve::builder("OVERFLOWING-RATIO")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.0, 1e308, 0.0, 1e-308).unwrap())
            .build()
            .unwrap();
        assert!((ratio.df(1e308).unwrap() - 0.36787944117144233).abs() < 2e-16);
        assert!(
            (ratio.zero_rate(1e308, Compounding::Continuous).unwrap() - 1e-308).abs() <= 5e-324
        );
    }

    #[test]
    fn extreme_x_ratio_avoids_inf_times_zero_nan() {
        let curve = ParametricCurve::builder("EXTREME-X")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::ns(0.03, -0.01, 0.02, 1e-305).expect("model"))
            .build()
            .expect("curve");
        // t / tau = 1e5 / 1e-305 -> 1e310 (overflows direct f64 quotient)
        let f = curve
            .instantaneous_forward(1e5)
            .expect("asymptotic forward");
        assert!((f - 0.03).abs() < 1e-15);
    }

    #[test]
    fn ns_and_nss_rolls_realize_discount_factors_and_survive_serde() {
        // Decimal Nelson–Siegel integrals over 0–1, 0–1.5 and 1–1.5 years
        // and the analytic forward at 1.5 years. Allow binary rounding only.
        for (model, one_year, eighteen_months, six_months, forward) in [
            (
                NelsonSiegelModel::ns(0.05, -0.03, 0.01, 1.2).unwrap(),
                0.9684248678620514,
                0.9478314923884373,
                0.9787351851888344,
                0.04498616605494668,
            ),
            (
                NelsonSiegelModel::nss(0.05, -0.03, 0.01, 0.004, 1.2, 5.0).unwrap(),
                0.9680855312832986,
                0.947131562932764,
                0.9783552509841172,
                0.04587514791976474,
            ),
        ] {
            let source = ParametricCurve::builder("NS-ROLL")
                .base_date(base_date())
                .day_count(DayCount::Act365F)
                .model(model)
                .build()
                .expect("source");
            let rolled = source
                .condition(source.base_date() + time::Duration::days(365))
                .expect("condition");
            assert!((source.df(1.).unwrap() - one_year).abs() < 1e-14);
            assert!((source.df(1.5).unwrap() - eighteen_months).abs() < 1e-14);
            assert!((source.instantaneous_forward(1.5).unwrap() - forward).abs() < 1e-14);
            assert!((rolled.df(0.5).unwrap() - six_months).abs() < 1e-14);
            assert!((rolled.instantaneous_forward(0.5).unwrap() - forward).abs() < 1e-14);
            let wire = serde_json::to_value(&rolled).expect("json");
            assert!(wire.get("time_offset").is_none());
            let restored: ParametricCurve = serde_json::from_value(wire).expect("restore");
            assert!((restored.df(0.5).expect("df") - six_months).abs() < 1e-14);
        }
    }

    #[test]
    fn conditioned_zero_rate_on_date_uses_source_clock_horizon() {
        use time::macros::date;

        let curve = ParametricCurve::builder("30U-360-NS-ROLL")
            .base_date(date!(2025 - 01 - 15))
            .day_count(DayCount::Thirty360)
            .model(NelsonSiegelModel::ns(0.04, 0.0, 0.0, 1.0).expect("flat curve model"))
            .build()
            .expect("curve")
            .condition(date!(2025 - 02 - 28))
            .expect("condition");
        let rate = curve
            .zero_rate_on_date(date!(2025 - 03 - 31), Compounding::Continuous)
            .expect("dated zero rate");
        assert!((rate - 0.04).abs() < 1e-13);
        assert!(
            curve
                .zero_rate_on_date(date!(2025 - 02 - 28), Compounding::Continuous)
                .is_err()
        );
    }

    #[test]
    fn parametric_curve_bumps_support_parallel_and_triangular() {
        let curve = ParametricCurve::builder("USD-NS")
            .base_date(base_date())
            .day_count(DayCount::Act365F)
            .model(NelsonSiegelModel::nss(0.03, -0.01, 0.005, 0.002, 1.5, 5.0).expect("nss"))
            .build()
            .expect("valid curve");

        let bumped = curve
            .apply_bump(BumpSpec::parallel_bp(25.0))
            .expect("parallel bump");
        assert_eq!(bumped.params().beta0(), 0.03);
        // Decimal zero yields before and after a 25 bp parallel shift.
        for (t, base, parallel) in [
            (0.25, 0.021210407293235364, 0.023710407293235362),
            (1.0, 0.023958773760645695, 0.026458773760645697),
            (5.0, 0.028903623258598847, 0.03140362325859885),
            (10.0, 0.029838585456634467, 0.03233858545663447),
        ] {
            assert!((curve.zero_rate(t, Compounding::Continuous).unwrap() - base).abs() < 1e-14);
            assert!(
                (bumped.zero_rate(t, Compounding::Continuous).unwrap() - parallel).abs() < 1e-14
            );
        }
        let kr_bumped = curve
            .apply_bump(BumpSpec::triangular_key_rate_bucket_bp(
                Some(0.5),
                1.0,
                Some(2.0),
                10.0,
            ))
            .expect("key-rate bump");
        assert!((kr_bumped.df(1.0).expect("df") - 0.9753501212170417).abs() < 1e-14);
    }
}
