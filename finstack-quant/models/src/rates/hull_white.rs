//! Product-independent Hull-White one-factor parameters and pricing kernels.
//!
//! This module owns the reusable equations of the Hull-White one-factor
//! short-rate model. Quote preparation and fitting live in the calibration
//! crate; fitted-input resolution and instrument pricing live in valuations.

use finstack_quant_core::math::piecewise::PiecewiseConstantCurve;
use finstack_quant_core::{Error, Result};

/// Market-scalar keys for swaption-calibrated HW1F mean reversion and volatility.
///
/// # Arguments
///
/// * `curve_id` - Discount or projection curve identifier prefixed into both keys.
#[must_use]
pub fn hw1f_scalar_keys(curve_id: &str) -> (String, String) {
    (
        format!("{curve_id}_HW1F_KAPPA"),
        format!("{curve_id}_HW1F_SIGMA"),
    )
}

/// Validated constant-parameter Hull-White one-factor model.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
///
/// let params = HullWhiteCalibrationParams::new(0.05, 0.01).unwrap();
/// assert_eq!(params.sigma, 0.01);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "RawHullWhiteCalibrationParams")]
pub struct HullWhiteCalibrationParams {
    /// Mean-reversion speed κ in inverse years; strictly positive and finite.
    pub kappa: f64,
    /// Short-rate volatility σ in absolute rate units per square-root year;
    /// strictly positive and finite.
    pub sigma: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawHullWhiteCalibrationParams {
    kappa: f64,
    sigma: f64,
}

impl TryFrom<RawHullWhiteCalibrationParams> for HullWhiteCalibrationParams {
    type Error = Error;

    fn try_from(raw: RawHullWhiteCalibrationParams) -> Result<Self> {
        Self::new(raw.kappa, raw.sigma)
    }
}

impl Default for HullWhiteCalibrationParams {
    /// Return generic uncalibrated initialization parameters.
    ///
    /// The defaults κ=3% and σ=1% are suitable for tests and initialization,
    /// but callers should calibrate or explicitly choose parameters for
    /// production pricing.
    fn default() -> Self {
        Self {
            kappa: 0.03,
            sigma: 0.01,
        }
    }
}

impl HullWhiteCalibrationParams {
    /// Construct validated constant Hull-White parameters.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean-reversion speed κ in inverse years; must be positive
    ///   and finite.
    /// * `sigma` - Short-rate volatility σ in absolute rate units per
    ///   square-root year; must be positive and finite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when either input is non-finite or not
    /// strictly positive.
    pub fn new(kappa: f64, sigma: f64) -> Result<Self> {
        if kappa <= 0.0 || !kappa.is_finite() {
            return Err(Error::Validation(format!(
                "Hull-White kappa (mean reversion) must be positive, got {kappa}"
            )));
        }
        if sigma <= 0.0 || !sigma.is_finite() {
            return Err(Error::Validation(format!(
                "Hull-White sigma (short rate volatility) must be positive, got {sigma}"
            )));
        }
        Ok(Self { kappa, sigma })
    }
}

/// Hull-White parameters with piecewise-constant short-rate volatility.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawHullWhiteParams")]
pub struct HullWhiteParams {
    /// Mean-reversion speed κ in inverse years; non-negative and finite.
    pub kappa: f64,
    /// Piecewise-constant short-rate volatility σ(t), in absolute rate units per
    /// square-root year.
    volatility: PiecewiseConstantCurve,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawHullWhiteParams {
    kappa: f64,
    volatility: PiecewiseConstantCurve,
}

impl TryFrom<RawHullWhiteParams> for HullWhiteParams {
    type Error = Error;

    fn try_from(raw: RawHullWhiteParams) -> Result<Self> {
        Self::new(raw.kappa, raw.volatility)
    }
}

/// Restore an output known to be positive, retaining its scale until the
/// requested units are available. Exact zero is handled by the caller.
fn checked_positive(value: f64, quantity: &str) -> Result<f64> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(Error::Internal(format!(
            "Hull-White {quantity} is outside numerical range"
        )))
    }
}

fn loaded_deviation(log2_variance: f64, log2_loading: f64) -> Result<f64> {
    let vol = (0.5 * log2_variance + log2_loading).exp2();
    checked_positive(vol, "loaded standard deviation")
}

impl HullWhiteParams {
    /// Construct a model from mean reversion and a validated volatility schedule.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean-reversion speed κ in inverse years; must be non-negative
    ///   and finite.
    /// * `volatility` - Right-continuous piecewise-constant σ(t) schedule.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when `kappa` is non-finite or negative.
    pub fn new(kappa: f64, volatility: PiecewiseConstantCurve) -> Result<Self> {
        if !kappa.is_finite() || kappa < 0.0 {
            return Err(Error::Validation(format!(
                "Hull-White kappa must be non-negative and finite, got {kappa}"
            )));
        }
        Ok(Self { kappa, volatility })
    }

    /// Construct a constant-volatility model.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean-reversion speed κ in inverse years; must be non-negative
    ///   and finite.
    /// * `sigma` - Constant short-rate volatility in absolute rate units per
    ///   square-root year; must be non-negative and finite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when either parameter violates its
    /// positivity or finiteness contract.
    pub fn constant(kappa: f64, sigma: f64) -> Result<Self> {
        Self::new(kappa, PiecewiseConstantCurve::constant(sigma)?)
    }

    /// Construct a model with a piecewise-constant volatility schedule.
    ///
    /// # Arguments
    ///
    /// * `kappa` - Mean-reversion speed κ in inverse years; must be non-negative
    ///   and finite.
    /// * `times` - Segment start times in years: the first must be `0.0` and
    ///   the rest strictly increasing; the last segment extends to infinity.
    /// * `values` - Short-rate volatility on each segment in absolute rate
    ///   units per square-root year; same length as `times`, non-negative.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when the schedule is empty, ragged, does
    /// not start at `0.0`, is not strictly increasing or holds an invalid
    /// value, or when `kappa` is invalid.
    pub fn piecewise(kappa: f64, times: Vec<f64>, values: Vec<f64>) -> Result<Self> {
        Self::new(kappa, PiecewiseConstantCurve::new(times, values)?)
    }

    /// Short-rate volatility σ(t) in force at model time `t`.
    ///
    /// # Arguments
    ///
    /// * `t` - Model time in years; the segment starting at or before `t`
    ///   supplies the value. Negative or non-finite times raise a validation error.
    pub fn get_sigma(&self, t: f64) -> Result<f64> {
        self.volatility.get_value(t)
    }

    /// Segment start times of the volatility schedule, in years.
    #[must_use]
    pub fn get_times(&self) -> &[f64] {
        self.volatility.get_times()
    }

    /// Volatility on each schedule segment, in absolute rate units per
    /// square-root year.
    #[must_use]
    pub fn get_values(&self) -> &[f64] {
        self.volatility.get_values()
    }

    /// Take the fitted ACT/365F volatility schedule for market-state publication.
    pub fn into_volatility(self) -> PiecewiseConstantCurve {
        self.volatility
    }

    /// Compute zero-coupon bond-option volatility under scheduled σ(t).
    ///
    /// # Arguments
    ///
    /// * `t` - Current model time in years.
    /// * `expiry` - Bond-option expiry time in years.
    /// * `maturity` - Underlying bond maturity time in years.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for non-finite, negative, or incorrectly
    /// ordered times, or when schedule integration fails.
    pub fn bond_vol(&self, t: f64, expiry: f64, maturity: f64) -> Result<f64> {
        if !t.is_finite()
            || !expiry.is_finite()
            || !maturity.is_finite()
            || t < 0.0
            || expiry < t
            || maturity < expiry
        {
            return Err(Error::Validation(format!(
                "invalid HW bond option times t={t}, T={expiry}, S={maturity}"
            )));
        }
        let Some(log2_variance) = self.log2_state_variance_between(t, expiry)? else {
            return Ok(0.0);
        };
        if maturity - expiry == 0.0 {
            return Ok(0.0);
        }
        loaded_deviation(log2_variance, hw_b(self.kappa, expiry, maturity).log2())
    }

    /// Compute centered short-rate state variance `Var[x(t)]`.
    ///
    /// # Arguments
    ///
    /// * `t` - Model time in years at which to evaluate the variance.
    ///
    /// # Errors
    ///
    /// Returns an error when the integration interval or volatility schedule
    /// is invalid.
    pub fn state_variance(&self, t: f64) -> Result<f64> {
        self.state_variance_between(0.0, t)
    }

    /// Exact centered-state variance contributed over an interval in years.
    pub(crate) fn state_variance_between(&self, start: f64, end: f64) -> Result<f64> {
        match self.log2_state_variance_between(start, end)? {
            Some(log) => checked_positive(log.exp2(), "state variance"),
            None => Ok(0.0),
        }
    }

    fn log2_state_variance_between(&self, start: f64, end: f64) -> Result<Option<f64>> {
        // The general curve kernel also accepts growth. The rate model does not.
        if self.kappa < 0.0 {
            return Err(Error::Validation(
                "Hull-White kappa must be nonnegative".into(),
            ));
        }
        self.volatility.integrate_log2(self.kappa, end, start, end)
    }

    /// Compute covariance of the centered short-rate state at two times.
    ///
    /// # Arguments
    ///
    /// * `left_time` - First model time in years.
    /// * `right_time` - Second model time in years.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid times or unrepresentable covariance.
    pub fn state_covariance(&self, left_time: f64, right_time: f64) -> Result<f64> {
        if ![left_time, right_time]
            .iter()
            .all(|&t| t.is_finite() && t >= 0.0)
        {
            return Err(Error::Validation(
                "state covariance requires two finite nonnegative model times".into(),
            ));
        }
        let earlier = left_time.min(right_time);
        let Some(log2_variance) = self.log2_state_variance_between(0.0, earlier)? else {
            return Ok(0.0);
        };
        let decay = -self.kappa * (left_time - right_time).abs();
        let covariance = decay
            .mul_add(std::f64::consts::LOG2_E, log2_variance)
            .exp2();
        checked_positive(covariance, "state covariance")
    }
}

impl TryFrom<HullWhiteCalibrationParams> for HullWhiteParams {
    type Error = Error;

    fn try_from(params: HullWhiteCalibrationParams) -> Result<Self> {
        Self::constant(params.kappa, params.sigma)
    }
}

/// Evaluate `B(t1,t2) = (1 - exp(-κ(t2-t1))) / κ`.
///
/// Use the continuous duration limit when the dimensionless decay product
/// vanishes or is subnormal. Its relative correction is below binary64 resolution.
///
/// # Arguments
///
/// * `kappa` - Mean-reversion speed κ in inverse years.
/// * `t1` - Earlier model time in years.
/// * `t2` - Later model time in years.
#[must_use]
pub fn hw_b(kappa: f64, t1: f64, t2: f64) -> f64 {
    let tau = t2 - t1;
    let decay = kappa * tau;
    if decay.abs() < f64::MIN_POSITIVE {
        tau
    } else {
        -(-decay).exp_m1() / kappa
    }
}

/// Evaluate the exact Ornstein–Uhlenbeck / Hull–White constant-parameter
/// transition standard deviation `σ √((1 - exp(-2κΔt)) / (2κ))` using [`hw_b`].
///
/// Guards doubled mean-reversion overflow (`2κ`), non-positive step/volatility,
/// and small `κΔt` cancellation so small-`κ` transitions converge smoothly to the
/// continuous Brownian limit `σ √Δt`.
///
/// # Arguments
///
/// * `kappa` - Non-negative mean-reversion speed `κ` in inverse years.
/// * `sigma` - Annualized short-rate or factor volatility `σ`.
/// * `dt` - Time step `Δt` in years.
#[must_use]
pub fn ou_transition_std_dev(kappa: f64, sigma: f64, dt: f64) -> f64 {
    if !kappa.is_finite() || !sigma.is_finite() || !dt.is_finite() {
        return f64::NAN;
    }
    if dt <= 0.0 || sigma <= 0.0 {
        return 0.0;
    }
    let two_kappa = 2.0 * kappa;
    if !two_kappa.is_finite() {
        sigma * (0.5 / kappa).sqrt()
    } else {
        sigma * hw_b(two_kappa, 0.0, dt).max(0.0).sqrt()
    }
}

/// Approximate the Hull-White simple-rate futures-to-forward convexity adjustment.
///
/// The returned decimal-rate adjustment is subtracted from a futures-implied
/// simple deposit rate: `forward_rate ≈ futures_rate - adjustment`. This is
/// the low-rate, small-variance expansion of the Kirikos-Novak formula used by
/// [QuantLib's HullWhite::convexityBias](https://github.com/lballabio/QuantLib/blob/master/ql/models/shortrate/onefactormodels/hullwhite.cpp).
/// It assumes constant κ and σ and that the fixing and accrual start coincide
/// at `t_settle`, with payment at `t_end`.
///
/// With `τ = t_end - t_settle`, `B(u) = (1-exp(-κu))/κ`, and
/// `z = σ²/2 · [B(2t_settle) B(τ) + B(t_settle)²]`, the full simple-rate bias
/// is `(1-exp(-z B(τ))) · (futures_rate + 1/τ)`. This helper returns
/// `z B(τ)/τ`: it drops the rate-dependent factor and linearizes the
/// exponential, requiring both `|futures_rate · τ| ≪ 1` and `|z B(τ)| ≪ 1`.
/// A futures quote is not an input, so this helper does not evaluate the full
/// simple-rate bias. It is not a compounded-in-arrears overnight-rate adjustment.
///
/// The continuous Ho-Lee limit is `σ²/2 · t_settle · (2t_end - t_settle)`.
///
/// # Arguments
///
/// * `kappa` - Finite non-negative mean-reversion speed κ in inverse years;
///   zero selects the continuous Ho-Lee limit.
/// * `sigma` - Finite non-negative short-rate volatility σ in absolute decimal
///   rate units per square-root year, not Black percentage volatility.
/// * `t_settle` - Finite fixing and accrual-start time measured from valuation
///   with the underlying deposit's day-count convention.
/// * `t_end` - Finite accrual-end/payment time on the same year-fraction scale
///   as `t_settle`; their difference is the underlying simple-rate accrual fraction.
///
/// # Returns
///
/// An additive decimal-rate approximation. Returns zero for non-positive
/// fixing time or accrual length, and `NaN` for non-finite inputs or negative
/// κ or σ. No date-to-year-fraction or futures-price-to-rate conversion is performed.
#[must_use]
pub fn hw1f_convexity_adjustment(kappa: f64, sigma: f64, t_settle: f64, t_end: f64) -> f64 {
    if !kappa.is_finite()
        || kappa < 0.0
        || !sigma.is_finite()
        || sigma < 0.0
        || !t_settle.is_finite()
        || !t_end.is_finite()
    {
        return f64::NAN;
    }
    let tau = t_end - t_settle;
    if t_settle <= 0.0 || tau <= 0.0 {
        return 0.0;
    }
    let b_0s = hw_b(kappa, 0.0, t_settle);
    let b_se = hw_b(kappa, t_settle, t_end);
    let b_02s = hw_b(kappa, 0.0, 2.0 * t_settle);
    0.5 * sigma * sigma * (b_se / tau) * (b_02s * b_se + b_0s * b_0s)
}

/// Compute total bond-option log standard deviation under constant σ.
///
/// # Arguments
///
/// * `kappa` - Finite nonnegative mean reversion in inverse model years.
/// * `sigma` - Finite nonnegative absolute decimal short-rate volatility per square-root year.
/// * `t` - Nonnegative valuation time in model years.
/// * `expiry` - Option expiry in model years at or after `t`.
/// * `maturity` - Bond maturity in model years at or after `expiry`.
///
/// # Errors
///
/// Rejects invalid parameters, unordered or nonfinite times, and unrepresentable
/// bond volatility, using the same checks as [`HullWhiteParams::bond_vol`].
pub fn hw_bond_vol(kappa: f64, sigma: f64, t: f64, expiry: f64, maturity: f64) -> Result<f64> {
    HullWhiteParams::constant(kappa, sigma)?.bond_vol(t, expiry, maturity)
}

/// Compute `ln A(t,T)` for the affine Hull-White zero-coupon bond price.
///
/// # Arguments
///
/// * `kappa` - Finite non-negative mean-reversion speed κ in inverse years; zero
///   selects the continuous Ho-Lee limit.
/// * `sigma` - Finite non-negative constant short-rate volatility σ in absolute rate units per
///   square-root year.
/// * `t` - Finite non-negative bond valuation time in years.
/// * `maturity` - Finite bond maturity time in years, at or after `t`.
/// * `df` - Initial discount-factor function returning `P(0,u)` for time `u`
///   in years, normalized so `P(0,0) = 1`; queried factors must be positive and finite.
///
/// # Errors
///
/// Returns a validation error for invalid parameters, discount factors or
/// instantaneous-forward samples, and a computation error if the coefficient
/// cannot be represented as a finite number.
pub fn hw_ln_a(
    kappa: f64,
    sigma: f64,
    t: f64,
    maturity: f64,
    df: &dyn Fn(f64) -> f64,
) -> Result<f64> {
    if !kappa.is_finite()
        || kappa < 0.0
        || !sigma.is_finite()
        || sigma < 0.0
        || !t.is_finite()
        || t < 0.0
        || !maturity.is_finite()
        || maturity < t
    {
        return Err(Error::Validation("Hull-White coefficients require finite non-negative kappa, sigma and time, with maturity at or after time".into()));
    }
    let p0t = df(t);
    let p0_maturity = df(maturity);
    if !p0t.is_finite() || p0t <= 0.0 || !p0_maturity.is_finite() || p0_maturity <= 0.0 {
        return Err(Error::Validation(format!(
            "Hull-White discount factors must be positive and finite: P(0,{t})={p0t}, P(0,{maturity})={p0_maturity}"
        )));
    }
    let b = hw_b(kappa, t, maturity);
    let f0t = fd_instantaneous_forward(df, t).ok_or_else(|| {
        Error::Validation(format!(
            "Hull-White instantaneous forward is undefined or non-finite at t={t}"
        ))
    })?;
    let vol = hw_bond_vol(kappa, sigma, 0.0, t, maturity)?;
    let var_term = 0.5 * vol * vol;
    let ln_a = p0_maturity.ln() - p0t.ln() + b * f0t - var_term;
    if !ln_a.is_finite() {
        return Err(Error::Internal(format!(
            "Hull-White log bond coefficient is non-finite at t={t}, maturity={maturity}"
        )));
    }
    Ok(ln_a)
}

/// Payment-measure adjustment to a simple or compounded floating coupon's bond ratio.
///
/// Multiplying `P(t,start) / P(t,end)` by this factor gives the expected
/// accumulation factor under the payment-date measure. The coupon value is
/// `(adjusted_ratio - 1) * P(t,payment)` per unit notional. A payment at accrual
/// end has adjustment one. Compounded coupons cover an unshifted overnight
/// accrual window; observation shifts, lookbacks and rate cutoffs require their
/// own observation schedule and must not use this kernel.
///
/// # Arguments
///
/// * `params` - Constant Hull-White mean reversion and absolute short-rate volatility.
/// * `valuation_time` - Conditional valuation time in ACT/365F model years,
///   at or before fixing and accrual start.
/// * `start` - Coupon accrual-start time on the same model clock.
/// * `end` - Coupon accrual-end time, strictly after `start`.
/// * `payment` - Coupon payment time, at or after `start` for a simple term
///   coupon and at or after `end` for a compounded overnight coupon.
///   Business-day adjustments may move simple payments before accrual end.
/// * `fixing` - Simple-rate fixing time, at or before `start`; ignored for
///   compounded overnight coupons, whose rate remains stochastic through `end`.
/// * `is_compounded` - `true` for an unshifted compounded overnight coupon;
///   `false` for a simple term rate fixed at `fixing`.
#[must_use]
pub fn hw1f_delayed_coupon_adjustment(
    params: HullWhiteCalibrationParams,
    valuation_time: f64,
    start: f64,
    end: f64,
    payment: f64,
    fixing: f64,
    is_compounded: bool,
) -> f64 {
    let HullWhiteCalibrationParams { kappa, sigma } = params;
    if is_compounded {
        let b = hw_b(kappa, start, end);
        let state_variance = sigma * sigma * hw_b(2.0 * kappa, valuation_time, start);
        let covariance =
            b * (-kappa * (end - start)).exp() * state_variance + 0.5 * sigma * sigma * b * b;
        (-hw_b(kappa, end, payment) * covariance).exp()
    } else {
        let variance = sigma * sigma * hw_b(2.0 * kappa, valuation_time, fixing);
        let loading = hw_b(kappa, fixing, end) - hw_b(kappa, fixing, start);
        (variance * loading * (hw_b(kappa, fixing, end) - hw_b(kappa, fixing, payment))).exp()
    }
}

/// Price a zero-coupon bond option from discount factors and bond volatility.
///
/// # Arguments
///
/// * `p0_expiry` - Positive finite initial discount factor to the option expiry.
/// * `p0_maturity` - Positive finite initial discount factor to the underlying bond maturity.
/// * `strike` - Positive finite bond-price strike per unit face paid at expiry.
/// * `bond_vol` - Finite nonnegative total lognormal bond-price volatility through expiry.
/// * `is_call` - `true` for a bond call and `false` for a bond put.
///
/// # Errors
///
/// Rejects invalid inputs and unrepresentable discounted strikes or premiums.
pub fn hw1f_zcb_option_price(
    p0_expiry: f64,
    p0_maturity: f64,
    strike: f64,
    bond_vol: f64,
    is_call: bool,
) -> Result<f64> {
    use crate::types::OptionType;
    if !p0_expiry.is_finite()
        || !p0_maturity.is_finite()
        || !strike.is_finite()
        || !bond_vol.is_finite()
        || p0_expiry <= 0.0
        || p0_maturity <= 0.0
        || strike <= 0.0
        || bond_vol < 0.0
    {
        return Err(Error::Validation(
            "invalid Hull-White bond option inputs".into(),
        ));
    }
    if bond_vol == 0.0 {
        // Subtract before rounding the discounted strike. A rounded tie can
        // conceal nonzero intrinsic on the represented legs.
        use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
        let difference = rational(p0_maturity)? - rational(strike)? * rational(p0_expiry)?;
        let payoff = if is_call { difference } else { -difference };
        return rational_to_f64(&payoff.max(rational(0.0)?));
    }
    let strike_pv = strike * p0_expiry;
    if !strike_pv.is_finite() || strike_pv <= 0.0 {
        return Err(Error::Internal(
            "Hull-White discounted bond strike is out of range".into(),
        ));
    }
    // Homogeneity puts both bond and strike in present-value units. The
    // supplied volatility already spans the full option life.
    let side = if is_call {
        OptionType::Call
    } else {
        OptionType::Put
    };
    crate::closed_form::black76_price(p0_maturity, strike_pv, bond_vol, 1.0, side)
}

/// Discount factors and model times of one term-index caplet period, priced
/// by [`hw1f_term_caplet_price_from_dfs_with_model`].
///
/// All times are on the same model clock (ACT/365F years from valuation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TermCapletPeriod {
    /// Projection-curve discount factor to coupon-period start.
    pub pf_start: f64,
    /// Projection-curve discount factor to coupon-period end.
    pub pf_end: f64,
    /// Discount-curve discount factor to payment.
    pub pd_pay: f64,
    /// Contractual fixing time in years.
    pub t_fix: f64,
    /// Coupon-period start time in years, at or after `t_fix`.
    pub t_start: f64,
    /// Coupon-period end time in years, after `t_start`.
    pub t_end: f64,
    /// Contractual payment time in years, at or after `t_start`.
    /// Business-day adjustment may place it before `t_end`; either payment
    /// timing changes the projected ratio under the payment measure.
    pub t_pay: f64,
    /// Positive coupon accrual fraction in years.
    pub accrual: f64,
}

/// Price an exact term-index caplet or floorlet under scheduled σ(t).
///
/// # Arguments
///
/// * `params` - Validated mean reversion and piecewise volatility schedule.
/// * `period` - Projection and discount factors, fixing/start/end/payment
///   times in model years and the accrual fraction; see [`TermCapletPeriod`].
/// * `strike` - Caplet or floorlet strike as a decimal rate.
/// * `is_cap` - `true` for a caplet and `false` for a floorlet.
///
/// # Errors
///
/// Returns [`Error::Validation`] when discount factors, times, or accrual are
/// invalid. Nonfinite prices and loss of positive intrinsic value fail.
/// A pure time value below the binary64 rounding threshold returns zero.
pub fn hw1f_term_caplet_price_from_dfs_with_model(
    params: &HullWhiteParams,
    period: &TermCapletPeriod,
    strike: f64,
    is_cap: bool,
) -> Result<f64> {
    let &TermCapletPeriod {
        pf_start,
        pf_end,
        pd_pay,
        t_fix,
        t_start,
        t_end,
        t_pay,
        accrual,
    } = period;
    let valid_df = |value: f64| value.is_finite() && value > 0.0;
    if !valid_df(pf_start)
        || !valid_df(pf_end)
        || !valid_df(pd_pay)
        || !accrual.is_finite()
        || !strike.is_finite()
        || ![t_fix, t_start, t_end, t_pay]
            .iter()
            .all(|time| time.is_finite())
        || t_fix < 0.0
        || t_pay < t_start
        || accrual <= 0.0
        || t_end <= t_start
        || t_start < t_fix
    {
        return Err(Error::Validation(
            "invalid term caplet discount factors or times".into(),
        ));
    }
    // The term rate is a martingale under its accrual-end measure. A delayed
    // payment requires the lognormal change of measure through fixing; its
    // covariance is exact for constant mean reversion and scheduled sigma.
    let Some(log2_variance) = params.log2_state_variance_between(0.0, t_fix)? else {
        // At fixing or under a deterministic curve there is no measure
        // correction or time value. Separate logarithms lose exact parity
        // and a tiny accrual × strike can vanish before discounting.
        use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
        let difference = rational(pf_start)? / rational(pf_end)?
            - rational(1.0)?
            - rational(accrual)? * rational(strike)?;
        let payoff = if is_cap { difference } else { -difference };
        return rational_to_f64(&(rational(pd_pay)? * payoff.max(rational(0.0)?)));
    };
    // Keep both loadings in scale: a delayed accrual can have negligible
    // loading by itself and still have a representable standard deviation.
    let log2_loading = |start: f64, end: f64| {
        (-params.kappa * (start - t_fix)).mul_add(
            std::f64::consts::LOG2_E,
            hw_b(params.kappa, start, end).log2(),
        )
    };
    let ratio_loading = log2_loading(t_start, t_end);
    let relative = (pf_start - pf_end) / pf_end;
    let ratio = pf_start / pf_end;
    let log_ratio = if relative.abs() < 0.5 {
        relative.ln_1p()
    } else if ratio.is_normal() {
        ratio.ln()
    } else {
        pf_start.ln() - pf_end.ln()
    };
    let vol = loaded_deviation(log2_variance, ratio_loading)?;
    let log_forward = if t_pay - t_end == 0.0 {
        log_ratio
    } else {
        let payment_loading = log2_loading(t_pay.min(t_end), t_pay.max(t_end));
        let correction = (log2_variance + ratio_loading + payment_loading).exp2();
        log_ratio - correction.copysign(t_pay - t_end)
    };
    let gross_strike = accrual.mul_add(strike, 1.0);
    if !log_forward.is_finite() || !gross_strike.is_finite() {
        return Err(Error::Internal(
            "Hull-White caplet coordinates are out of range".into(),
        ));
    }
    let (price, has_intrinsic) = if gross_strike <= 0.0 {
        if !is_cap {
            return Ok(0.0);
        }
        (
            (pd_pay.ln() + log_forward).exp() - pd_pay * gross_strike,
            true,
        )
    } else {
        let log_strike = if (accrual * strike).abs() < 0.5 {
            (accrual * strike).ln_1p()
        } else {
            gross_strike.ln()
        };
        let m = log_forward - log_strike;
        let log_scale = pd_pay.ln() + log_forward.max(log_strike);
        let itm = if is_cap { m > 0.0 } else { m < 0.0 };
        let intrinsic = if itm { -(-m.abs()).exp_m1() } else { 0.0 };
        let log_tv = crate::closed_form::black_log_time_value(m.abs(), vol)?;
        let log_value = if itm {
            (intrinsic + log_tv.exp()).ln()
        } else {
            log_tv
        };
        // At low calibration trial volatilities an out-of-the-money tail
        // can round to zero, even after including the full discount scale.
        ((log_scale + log_value).exp(), itm)
    };
    if !price.is_finite() || (has_intrinsic && price <= 0.0) {
        return Err(Error::Internal(
            "Hull-White caplet premium is outside numerical range".into(),
        ));
    }
    Ok(price)
}

/// Price a cap or floor per unit notional with explicit contractual periods.
///
/// # Arguments
///
/// * `params` - Hull–White state with constant or scheduled short-rate volatility.
/// * `discount_df` - Discount factors on the model clock from valuation to payment.
/// * `forward_df` - Projection factors on the same clock at accrual start and end.
/// * `periods` - Ordered (fixing, accrual start, accrual end, payment, accrual fraction)
///   periods. Times are in ACT/365F years from valuation. Each accrual fraction uses
///   the index convention. Payment can precede accrual end after a calendar adjustment.
/// * `strike` - Finite cap or floor strike as a decimal annual rate.
/// * `is_cap` - Select caplets if true and floorlets otherwise.
///
/// # Errors
///
/// Returns an error for invalid periods, factors, or a nonfinite total.
pub fn hw1f_cap_floor_price(
    params: &HullWhiteParams,
    discount_df: &dyn Fn(f64) -> Result<f64>,
    forward_df: &dyn Fn(f64) -> Result<f64>,
    periods: &[(f64, f64, f64, f64, f64)],
    strike: f64,
    is_cap: bool,
) -> Result<f64> {
    if !strike.is_finite() {
        return Err(Error::Validation("cap/floor strike must be finite".into()));
    }
    let mut total = 0.0;
    let mut last_end = 0.0;
    for &(t_fix, t_start, t_end, t_pay, accrual) in periods {
        if t_start < last_end {
            return Err(Error::Validation(
                "cap/floor periods must be ordered and non-overlapping".into(),
            ));
        }
        let period = TermCapletPeriod {
            pf_start: forward_df(t_start)?,
            pf_end: forward_df(t_end)?,
            pd_pay: discount_df(t_pay)?,
            t_fix,
            t_start,
            t_end,
            t_pay,
            accrual,
        };
        total += hw1f_term_caplet_price_from_dfs_with_model(params, &period, strike, is_cap)?;
        if !total.is_finite() {
            return Err(Error::Validation(
                "nonfinite Hull–White cap/floor price".into(),
            ));
        }
        last_end = t_end;
    }
    Ok(total)
}

/// Convert constant Hull-White σ to the approximate caplet normal volatility.
///
/// # Arguments
///
/// * `kappa` - Finite nonnegative mean-reversion speed κ in inverse years.
/// * `sigma` - Finite nonnegative short-rate volatility σ in absolute rate units per
///   square-root year.
/// * `t_fix` - Finite nonnegative fixing time in years. Zero gives zero volatility.
/// * `accrual` - Finite positive coupon accrual fraction in years.
///
/// # Errors
///
/// Rejects values outside those domains or an unrepresentable positive result.
pub fn hw1f_caplet_forward_rate_normal_vol(
    kappa: f64,
    sigma: f64,
    t_fix: f64,
    accrual: f64,
) -> Result<f64> {
    let params = HullWhiteParams::constant(kappa, sigma)?;
    if !accrual.is_finite() || accrual <= 0.0 {
        return Err(Error::Validation(
            "Hull-White caplet accrual must be finite and positive".into(),
        ));
    }
    let Some(log2_variance) = params.log2_state_variance_between(0.0, t_fix)? else {
        return Ok(0.0);
    };
    let loading = hw_b(kappa, 0.0, accrual).log2() - accrual.log2();
    loaded_deviation(log2_variance - t_fix.log2(), loading)
}

/// Instantaneous forward `f(0,t) = -d/dt ln P(0,t)` by finite difference.
///
/// Uses a central difference with step `h = clamp(t * 1e-3, 1e-6, 1e-3)`
/// where there is room, and a one-sided forward difference against
/// `P(0,0) = 1` for `t <= h`.
///
/// # Arguments
///
/// * `df` - Initial discount-factor function returning `P(0,u)` for time `u`
///   in years.
/// * `t` - Time in years at which the forward is evaluated; `t < 0` is
///   treated like `t = 0`.
///
/// # Returns
///
/// `None` when `t`, a sampled discount factor, or the estimated forward is
/// non-finite, or a factor is non-positive. Callers must propagate a curve
/// validation failure when the forward is required for pricing.
#[must_use]
pub fn fd_instantaneous_forward(df: &dyn Fn(f64) -> f64, t: f64) -> Option<f64> {
    if !t.is_finite() {
        return None;
    }
    let h = (t * 1e-3).clamp(1e-6, 1e-3);
    let forward = if t > h {
        let dfp = df(t + h);
        let dfm = df(t - h);
        if !dfp.is_finite() || dfp <= 0.0 || !dfm.is_finite() || dfm <= 0.0 {
            return None;
        }
        -(dfp.ln() - dfm.ln()) / (2.0 * h)
    } else {
        let dfh = df(h);
        if !dfh.is_finite() || dfh <= 0.0 {
            return None;
        }
        -dfh.ln() / h
    };
    forward.is_finite().then_some(forward)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::special_functions::norm_cdf;

    #[test]
    fn affine_coefficients_reject_invalid_discount_factors_and_forward_samples() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.1] {
            assert!(fd_instantaneous_forward(&|_| bad, 0.0).is_none());
            assert!(fd_instantaneous_forward(&|_| bad, 1.0).is_none());
            assert!(hw_ln_a(0.1, 0.01, 1.0, 2.0, &|_| bad).is_err());
            let bad_neighbors = |time: f64| if time == 1.0 || time == 2.0 { 1.0 } else { bad };
            assert!(hw_ln_a(0.1, 0.01, 1.0, 2.0, &bad_neighbors).is_err());
        }
        assert!(fd_instantaneous_forward(&|_| 1.0, f64::NAN).is_none());
        assert!(fd_instantaneous_forward(&|_| 1.0, f64::INFINITY).is_none());
    }

    #[test]
    fn affine_log_discount_ratio_avoids_overflow_and_preserves_ho_lee_limit() {
        let df = |time: f64| if time < 1.5 { 1e-300 } else { 1e300 };
        let actual = hw_ln_a(0.1, 0.0, 1.0, 2.0, &df).expect("finite log coefficient");
        assert!((actual - 600.0 * 10.0_f64.ln()).abs() < 1e-12);
        let flat = |time: f64| (-0.03 * time).exp();
        let ho_lee = hw_ln_a(0.0, 0.01, 2.0, 5.0, &flat).expect("Ho-Lee limit");
        assert!((ho_lee + 0.0009).abs() < 1e-10);
    }

    #[test]
    fn scalar_and_scheduled_variance_agree() {
        let scalar = HullWhiteCalibrationParams::new(0.05, 0.01).expect("scalar parameters");
        let model = HullWhiteParams::try_from(scalar).expect("constant model");
        let expected = 0.01_f64.powi(2) * (1.0 - (-0.1_f64).exp()) / 0.1;
        let actual = model.state_variance(1.0).expect("state variance");
        assert!((actual - expected).abs() < 1.0e-15);
    }

    #[test]
    fn bond_vol_preserves_scale_when_standalone_variance_cannot_fit() {
        for sigma in [1e-200, 1e200] {
            let scheduled =
                HullWhiteParams::piecewise(0.0, vec![0.0, 0.5], vec![sigma; 2]).unwrap();
            assert!(scheduled.state_variance(1.0).is_err());
            for vol in [
                hw_bond_vol(0.0, sigma, 0.0, 1.0, 2.0).unwrap(),
                scheduled.bond_vol(0.0, 1.0, 2.0).unwrap(),
            ] {
                assert!((vol / sigma - 1.0).abs() < 1e-13);
            }
            assert_eq!(scheduled.bond_vol(0.0, 1.0, 1.0).unwrap(), 0.0);
        }
        let expected = 1e-200 / (2.0 * std::f64::consts::PI).sqrt();
        let caplet = hw1f_cap_floor_price(
            &HullWhiteParams::constant(0.0, 1e-200).unwrap(),
            &|_| Ok(1.0),
            &|_| Ok(1.0),
            &[(1.0, 1.0, 2.0, 2.0, 1.0)],
            0.0,
            true,
        )
        .unwrap();
        assert!((caplet / expected - 1.0).abs() < 2e-13);

        // The loading exp(-800) * (1 - exp(-1)) underflows on its own.
        // Evaluate q / sqrt(2π) at 65 decimal digits for this ATM caplet.
        let delayed_start = hw1f_cap_floor_price(
            &HullWhiteParams::constant(1.0, 1e150).unwrap(),
            &|_| Ok(1.0),
            &|_| Ok(1.0),
            &[(1.0, 801.0, 802.0, 802.0, 1.0)],
            0.0,
            true,
        )
        .unwrap();
        assert!((delayed_start / 6.08181673908929e-199 - 1.0).abs() < 5e-13);
    }

    #[test]
    fn covariance_scales_before_exponential_decay() {
        // Independently evaluated as sigma² (1 - exp(-2)) exp(-800) / 2.
        let model = HullWhiteParams::constant(1.0, 1e150).unwrap();
        let actual = model.state_covariance(1.0, 801.0).unwrap();
        assert!((actual / 1.5857408692258135e-48 - 1.0).abs() < 2e-13);
        assert_eq!(actual, model.state_covariance(801.0, 1.0).unwrap());
        assert!(model.state_covariance(1.0, 2_000.0).is_err());
        assert_eq!(model.state_covariance(0.0, 2_000.0).unwrap(), 0.0);
    }

    #[test]
    fn deterministic_bond_options_compare_original_discounted_legs() {
        // 0.9² rounds to 0.81, but the represented legs differ.
        let call = hw1f_zcb_option_price(0.9, 0.81, 0.9, 0.0, true).unwrap();
        assert_eq!(call, 1.3322676295501878e-17);
        assert_eq!(
            hw1f_zcb_option_price(0.9, 0.81, 0.9, 0.0, false).unwrap(),
            0.0
        );
        assert_eq!(
            hw1f_zcb_option_price(f64::MAX, 1.0, 2.0, 0.0, true).unwrap(),
            0.0
        );
        assert!(hw1f_zcb_option_price(f64::MAX, 1.0, 2.0, 0.0, false).is_err());
    }

    #[test]
    fn caplet_proxy_checks_the_domain_before_zero_limits() {
        for bad in [-0.01, f64::NAN, f64::INFINITY] {
            assert!(hw1f_caplet_forward_rate_normal_vol(bad, 0.0, 0.0, 1.0).is_err());
            assert!(hw1f_caplet_forward_rate_normal_vol(0.0, bad, 0.0, 1.0).is_err());
            assert!(hw1f_caplet_forward_rate_normal_vol(0.0, 0.0, bad, 1.0).is_err());
            assert!(hw1f_caplet_forward_rate_normal_vol(0.0, 0.0, 1.0, bad).is_err());
        }
        assert!(hw1f_caplet_forward_rate_normal_vol(0.0, 0.0, 0.0, 0.0).is_err());
        let vol = hw1f_caplet_forward_rate_normal_vol(0.0, 1e-200, 1.0, 0.25).unwrap();
        assert!((vol / 1e-200 - 1.0).abs() < 1e-13);
    }

    #[test]
    fn subnormal_decay_product_preserves_the_loading_duration() {
        // Rounding 1.5 × 2^-1074 to 2^-1073 before dividing by κ gives 2, not 1.5.
        let vol = hw_bond_vol(f64::from_bits(1), 1.0, 0.0, 1.0, 2.5).unwrap();
        assert_eq!(vol, 1.5);
    }

    #[test]
    fn scalar_bond_vol_handles_small_products_and_invalid_times() {
        for kappa in [0.0, 1e-10] {
            let vol = hw_bond_vol(kappa, 0.01, 0.0, 1e-7, 1.0000001).unwrap();
            assert!((vol - 0.01 * 1e-7_f64.sqrt()).abs() < 2e-16);
            assert!(hw_bond_vol(kappa, 0.01, 1.0, 0.5, 2.0).is_err());
        }
    }

    #[test]
    fn caplet_and_floorlet_round_only_the_final_tail_premium_to_zero() {
        for is_cap in [true, false] {
            let strike = if is_cap { 0.0065 } else { -0.0065 };
            let price = |sigma| {
                hw1f_cap_floor_price(
                    &HullWhiteParams::constant(0.0, sigma).unwrap(),
                    &|_| Ok(1.0),
                    &|_| Ok(1.0),
                    &[(1.0, 1.0, 2.0, 2.0, 1.0)],
                    strike,
                    is_cap,
                )
                .unwrap()
            };
            // More than 600 standard deviations from the money at the lower
            // trial volatility, but only about 32 at the higher one.
            assert_eq!(price(1e-5).to_bits(), 0.0_f64.to_bits());
            assert!(price(2e-4) > 0.0);
        }
    }

    #[test]
    fn zero_variance_caplet_preserves_exact_moneyness_at_extreme_scales() {
        let params = HullWhiteParams::constant(0.0, 0.0).unwrap();
        let mut period = TermCapletPeriod {
            pf_start: 1e300,
            pf_end: 5e299,
            pd_pay: 1.0,
            t_fix: 1.0,
            t_start: 1.0,
            t_end: 2.0,
            t_pay: 2.0,
            accrual: 1.0,
        };
        for side in [true, false] {
            let at_money =
                hw1f_term_caplet_price_from_dfs_with_model(&params, &period, 1.0, side).unwrap();
            assert_eq!(at_money.to_bits(), 0);
        }
        let stochastic = HullWhiteParams::constant(0.0, 1e-20).unwrap();
        let atm =
            hw1f_term_caplet_price_from_dfs_with_model(&stochastic, &period, 1.0, true).unwrap();
        let expected = 2e-20 / (2.0 * std::f64::consts::PI).sqrt();
        assert!((atm / expected - 1.0).abs() < 1e-13);
        period.pf_start = period.pf_end;
        period.pd_pay = 1e200;
        period.accrual = 1e-200;
        let floor =
            hw1f_term_caplet_price_from_dfs_with_model(&params, &period, 1e-200, false).unwrap();
        assert!((floor / 1e-200 - 1.0).abs() < 1e-14);
    }

    #[test]
    fn delayed_floor_survives_unrepresentable_gross_forward() {
        let params = HullWhiteParams::constant(0.0, 30.0).unwrap();
        let price = hw1f_cap_floor_price(
            &params,
            &|_| Ok(1.0),
            &|_| Ok(1.0),
            &[(1.0, 1.0, 2.0, 3.0, 1.0)],
            0.0,
            false,
        )
        .unwrap();
        // Payoff bounds are 1 - exp(-900) and 1, both round to one.
        assert_eq!(price.to_bits(), 1.0_f64.to_bits());
    }

    #[test]
    fn constant_and_scheduled_bond_vol_agree() {
        let scalar = HullWhiteCalibrationParams::new(0.05, 0.01).expect("scalar parameters");
        let model = HullWhiteParams::try_from(scalar).expect("constant model");
        let expected = hw_bond_vol(0.05, 0.01, 0.0, 1.0, 2.0).expect("scalar vol");
        assert!(
            expected > 0.0,
            "Bond option vol should be positive: {expected}"
        );
        let actual = model.bond_vol(0.0, 1.0, 2.0).expect("model vol");
        assert!((actual - expected).abs() < 1.0e-15);
    }

    #[test]
    fn convexity_uses_ho_lee_limit() {
        let sigma = 0.01;
        let t1 = 1.0;
        let t2 = 1.25;
        let expected = 0.5 * sigma * sigma * t1 * (2.0 * t2 - t1);
        for kappa in [0.0, 1.0e-14, 1.0e-12, 0.999e-8, 1.001e-8, 1.0e-7] {
            let actual = hw1f_convexity_adjustment(kappa, sigma, t1, t2);
            assert!(
                (actual - expected).abs() < 2.0e-7 * expected,
                "κ={kappa}: got {actual}, expected continuous limit {expected}"
            );
        }
    }

    #[test]
    fn convexity_matches_quantlib_low_rate_small_variance_expansion() {
        // Kirikos-Novak benchmark parameters from QuantLib's short-rate-model
        // test suite. This four-input helper evaluates the leading expansion,
        // not the full quote-dependent simple-rate bias.
        let approximation = hw1f_convexity_adjustment(0.03, 0.015, 5.0, 5.25);
        assert!((approximation - 0.002657379853909778).abs() < 1.0e-15);

        let futures_rate = 0.06;
        let tau = 0.25;
        // The bias uses 1-exp(-exponent), with exponent=approximation*tau.
        let full_bias = -(-approximation * tau).exp_m1() * (futures_rate + 1.0 / tau);
        assert!((futures_rate - full_bias - 0.0573037).abs() < 1.0e-7);

        // At vanishing volatility and zero futures rate, the independently
        // evaluated full expression converges to the approximation.
        for sigma in [1.0e-3, 1.0e-4, 1.0e-5] {
            let leading = hw1f_convexity_adjustment(0.03, sigma, 5.0, 5.25);
            let full = -(-leading * tau).exp_m1() / tau;
            assert!((full / leading - 1.0).abs() < 1.0e-5);
        }
    }

    #[test]
    fn convexity_rejects_invalid_model_inputs_before_zero_time_shortcut() {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.01] {
            assert!(hw1f_convexity_adjustment(invalid, 0.01, 0.0, 0.25).is_nan());
            assert!(hw1f_convexity_adjustment(0.03, invalid, 0.0, 0.25).is_nan());
        }
        assert!(hw1f_convexity_adjustment(0.03, 0.01, f64::NAN, 1.0).is_nan());
        assert!(hw1f_convexity_adjustment(0.03, 0.01, 0.0, f64::INFINITY).is_nan());
        assert_eq!(hw1f_convexity_adjustment(0.03, 0.0, 5.0, 5.25), 0.0);
    }

    #[test]
    fn zcb_option_distinguishes_small_volatility_from_deterministic_payoff() {
        let price = hw1f_zcb_option_price(1.0, 1.0, 1.0, 1e-16, true).unwrap();
        assert!((price - 1e-16 / (2.0 * std::f64::consts::PI).sqrt()).abs() < 1e-30);
        assert_eq!(
            hw1f_zcb_option_price(1.0, 1.0, 1.0, 0.0, true).unwrap(),
            0.0
        );
        assert!(hw1f_zcb_option_price(1.0, 1.0, 1.0, -1.0, false).is_err());
        assert!(hw1f_zcb_option_price(-1.0, 1.0, -1.0, 0.1, false).is_err());
        assert!(hw1f_zcb_option_price(f64::MAX, 1.0, 2.0, 0.1, true).is_err());
    }

    #[test]
    fn zcb_option_satisfies_put_call_parity() {
        let p_expiry = 0.98;
        let p_maturity = 0.94;
        let strike = 0.96;
        let vol = 0.03;
        let call = hw1f_zcb_option_price(p_expiry, p_maturity, strike, vol, true).unwrap();
        let put = hw1f_zcb_option_price(p_expiry, p_maturity, strike, vol, false).unwrap();
        assert!((call - put - (p_maturity - strike * p_expiry)).abs() < 1.0e-14);
    }

    #[test]
    fn caplet_and_floorlet_satisfy_parity() {
        let kappa = 0.05;
        let sigma = 0.01;
        let model = HullWhiteParams::constant(kappa, sigma).expect("model");
        let df = |t: f64| Ok((-0.05 * t).exp());
        let start = 1.0 + 2.0 / 365.0;
        let end = start + 91.0 / 365.0;
        let accrual = 91.0 / 360.0;
        let strike = 0.025;
        let period = [(1.0, start, end, end, accrual)];
        let cap = hw1f_cap_floor_price(&model, &df, &df, &period, strike, true).expect("cap");
        let floor = hw1f_cap_floor_price(&model, &df, &df, &period, strike, false).expect("floor");
        let forward = 0.04962372444469541;
        assert!((cap - floor - (-0.05 * end).exp() * accrual * (forward - strike)).abs() < 1e-14);
    }

    #[test]
    fn delayed_term_caplet_matches_independent_payment_measure_integral() {
        let (kappa, sigma) = (0.07, 0.025);
        let model = HullWhiteParams::constant(kappa, sigma).expect("valid model");
        let (fixing, start, end) = (2.0, 2.02, 2.52);
        for payment in [2.72, 2.50] {
            let accrual = 0.5 * 365.0 / 360.0;
            let strike = 0.03;
            let df = |time: f64| (-0.03 * time).exp();
            // Integrate the term-ratio and end-to-payment discount loadings
            // directly, independently of the analytical state-variance kernel.
            let n = 20_000;
            let du = fixing / f64::from(n);
            let covariance: f64 = (0..n)
                .map(|i| {
                    let u = (f64::from(i) + 0.5) * du;
                    let ratio_loading =
                        sigma * ((-kappa * (start - u)).exp() - (-kappa * (end - u)).exp()) / kappa;
                    let delay_loading = sigma
                        * ((-kappa * (end - u)).exp() - (-kappa * (payment - u)).exp())
                        / kappa;
                    ratio_loading * delay_loading * du
                })
                .sum();
            let ratio = df(start) / df(end) * (-covariance).exp();
            let variance: f64 = (0..n)
                .map(|i| {
                    let u = (f64::from(i) + 0.5) * du;
                    let loading =
                        sigma * ((-kappa * (start - u)).exp() - (-kappa * (end - u)).exp()) / kappa;
                    loading * loading * du
                })
                .sum();
            let vol = variance.sqrt();
            let gearing = 1.0 + strike * accrual;
            let d1 = (ratio / gearing).ln() / vol + 0.5 * vol;
            let expected = df(payment)
                * (ratio * norm_cdf(d1).expect("valid Gaussian variate")
                    - gearing * norm_cdf(d1 - vol).expect("valid Gaussian variate"));
            let actual = hw1f_term_caplet_price_from_dfs_with_model(
                &model,
                &TermCapletPeriod {
                    pf_start: df(start),
                    pf_end: df(end),
                    pd_pay: df(payment),
                    t_fix: fixing,
                    t_start: start,
                    t_end: end,
                    t_pay: payment,
                    accrual,
                },
                strike,
                true,
            )
            .expect("delayed caplet");
            assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
            let no_measure_adjustment = hw1f_term_caplet_price_from_dfs_with_model(
                &model,
                &TermCapletPeriod {
                    pf_start: df(start),
                    pf_end: df(end),
                    pd_pay: df(payment),
                    t_fix: fixing,
                    t_start: start,
                    t_end: end,
                    t_pay: end,
                    accrual,
                },
                strike,
                true,
            )
            .expect("unadjusted caplet");
            assert!((actual - no_measure_adjustment).abs() > 1e-6);
        }
    }

    #[test]
    fn term_caplet_without_payment_delay_matches_bond_option_and_parity() {
        let (kappa, sigma) = (0.05, 0.01);
        let model = HullWhiteParams::constant(kappa, sigma).expect("valid model");
        let df = |time: f64| (-0.03 * time).exp();
        let strike = 0.025;
        let cap = hw1f_term_caplet_price_from_dfs_with_model(
            &model,
            &TermCapletPeriod {
                pf_start: df(1.0),
                pf_end: df(2.0),
                pd_pay: df(2.0),
                t_fix: 1.0,
                t_start: 1.0,
                t_end: 2.0,
                t_pay: 2.0,
                accrual: 1.0,
            },
            strike,
            true,
        )
        .expect("caplet");
        let floor = hw1f_term_caplet_price_from_dfs_with_model(
            &model,
            &TermCapletPeriod {
                pf_start: df(1.0),
                pf_end: df(2.0),
                pd_pay: df(2.0),
                t_fix: 1.0,
                t_start: 1.0,
                t_end: 2.0,
                t_pay: 2.0,
                accrual: 1.0,
            },
            strike,
            false,
        )
        .expect("floorlet");
        let gearing = 1.0 + strike;
        let bond_option = gearing
            * hw1f_zcb_option_price(
                df(1.0),
                df(2.0),
                1.0 / gearing,
                hw_bond_vol(kappa, sigma, 0.0, 1.0, 2.0).unwrap(),
                false,
            )
            .unwrap();
        assert!((cap - bond_option).abs() < 1e-14);
        assert!((cap - floor - (df(1.0) - (1.0 + strike) * df(2.0))).abs() < 1e-14);
    }

    #[test]
    fn ou_transition_std_dev_preserves_tiny_kappa_and_extreme_regimes() {
        let dt: f64 = 1.0 / 12.0;
        let expected_brownian = 0.01 * dt.sqrt();
        let tiny_kappa_sd = ou_transition_std_dev(1e-17, 0.01, dt);
        assert!(
            (tiny_kappa_sd - expected_brownian).abs() < 1e-14,
            "tiny kappa sd={tiny_kappa_sd}"
        );
        assert_eq!(ou_transition_std_dev(0.0, 0.01, dt), expected_brownian);
        assert_eq!(ou_transition_std_dev(0.5, 0.01, 0.0), 0.0);
        assert_eq!(ou_transition_std_dev(0.5, 0.0, dt), 0.0);

        let long_sd = ou_transition_std_dev(0.5, 0.02, 1000.0);
        assert!((long_sd - 0.02).abs() < 1e-15);

        let huge_kappa = f64::MAX * 0.75;
        let huge_sd = ou_transition_std_dev(huge_kappa, 1e160, 1.0);
        assert!(huge_sd.is_finite() && huge_sd > 0.0);
    }
}
