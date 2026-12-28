use std::f64::consts::LN_2;

use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::special_functions::log_norm_cdf;
use finstack_quant_core::{Error, Result};

use crate::closed_form::{black_log_time_value, mills_quotient};

use super::default_probability::{
    LOG_DENSITY_AT_ZERO, log_sum_probabilities, scaled_log_normal_tail,
};
use super::{AssetDynamics, MertonBarrierType, MertonModel};

/// Premium payments per year on a standard CDS contract (quarterly, ISDA).
const CDS_PREMIUM_PERIODS_PER_YEAR: f64 = 4.0;

/// Scale factor converting an ACT/365F year fraction into an ACT/360 premium
/// accrual. CDS premium legs accrue ACT/360 while survival and discount times
/// are measured ACT/365F, so the two axes differ by this ratio.
const ACT365F_TO_ACT360: f64 = 365.0 / 360.0;

/// Base date used for the throwaway survival curves built during CDS
/// calibration. The curves are only ever queried by year fraction, so the
/// anchor is immaterial; it exists because `HazardCurveBuilder` rejects the
/// 1970 sentinel to stop callers from accidentally anchoring real curves
/// there.
const CDS_CALIBRATION_ANCHOR: finstack_quant_core::dates::Date =
    time::macros::date!(2000 - 01 - 01);

/// ISDA-style CDS par spread implied by a survival curve.
///
/// Prices both legs on a uniform quarterly premium grid running to
/// `maturity`, using a flat continuously compounded discount rate:
///
/// - **Protection leg**: `(1 - R) * Σ DF(t_mid) * [S(t_{i-1}) - S(t_i)]`,
///   discounting each period's default mass at the period midpoint.
/// - **Premium leg (risky annuity)**: `Σ Δ * DF(t_i) * S(t_i)` plus the
///   standard half-period accrual-on-default term
///   `0.5 * Δ * DF(t_mid) * [S(t_{i-1}) - S(t_i)]`.
///
/// The par spread is the ratio, so the two legs balance at inception. This is
/// the O'Kane (2008) discretization of the ISDA Standard Model on a flat
/// curve; it deliberately does not model IMM roll dates, holiday calendars,
/// or settlement lags, because the structural model it serves is expressed
/// purely in year fractions.
///
/// # Arguments
///
/// * `hazard` - Survival curve to price against; its `recovery_rate()`
///   supplies the loss given default and its `sp(t)` the survival
///   probabilities, both keyed by year fraction from the curve base date
/// * `risk_free_rate` - Flat continuously compounded discount rate as a
///   decimal fraction
/// * `maturity` - Contract maturity in years; must be finite and strictly
///   positive
/// * `use_interval_defaults` - Use checked interval default mass from the
///   curve, preserving small defaults in the CreditGrades path.
///
/// # Errors
///
/// Returns [`Error::Validation`] if `maturity` is not finite and positive, or
/// if the risky annuity collapses to zero (survival has already decayed to
/// nothing), which would make the par spread infinite.
fn par_spread_from_survival(
    hazard: &HazardCurve,
    risk_free_rate: f64,
    maturity: f64,
    use_interval_defaults: bool,
) -> Result<f64> {
    if !(maturity.is_finite() && maturity > 0.0) {
        return Err(Error::Validation(format!(
            "par_spread_from_survival: maturity must be > 0, got {maturity}"
        )));
    }
    let periods = (maturity * CDS_PREMIUM_PERIODS_PER_YEAR).round().max(1.0);
    let dt = maturity / periods;
    let accrual = dt * ACT365F_TO_ACT360;
    let lgd = 1.0 - hazard.recovery_rate();

    let mut protection = 0.0;
    let mut annuity = 0.0;
    let (mut prev_t, mut prev_survival) = (0.0, 1.0);
    for i in 1..=(periods as usize) {
        let t = i as f64 * dt;
        let survival = hazard.sp(t)?;
        let default_mass = if use_interval_defaults {
            hazard.default_prob(prev_t, t)?
        } else {
            (prev_survival - survival).max(0.0)
        };
        let df_end = (-risk_free_rate * t).exp();
        let df_mid = (-risk_free_rate * (t - 0.5 * dt)).exp();

        protection += df_mid * default_mass;
        annuity += accrual * df_end * survival;
        annuity += 0.5 * accrual * df_mid * default_mass;

        (prev_t, prev_survival) = (t, survival);
    }

    if !(annuity.is_finite() && annuity > 0.0) {
        return Err(Error::Validation(format!(
            "par_spread_from_survival: risky annuity must be > 0, got {annuity}; \
             survival has decayed to zero over the contract life"
        )));
    }
    let spread = lgd * protection / annuity;
    if use_interval_defaults && !spread.is_finite() {
        return Err(Error::Validation(
            "CreditGrades CDS proxy spread is not representable".into(),
        ));
    }
    Ok(spread)
}

fn zero_coupon_spread(log_loss: f64, log_factor: f64, horizon: f64) -> Result<f64> {
    let spread = if log_loss < f64::MIN_POSITIVE.ln() {
        // Annualize before restoring a subnormal loss; its log1p correction
        // is already below resolution.
        (log_loss - horizon.ln()).exp()
    } else if log_loss <= -LN_2 {
        -(-log_loss.exp()).ln_1p() / horizon
    } else {
        -log_factor / horizon
    };
    if !spread.is_finite() || spread < 0.0 {
        return Err(Error::Validation(
            "zero-coupon spread requires a positive price factor and a finite spread".into(),
        ));
    }
    Ok(spread)
}

// Conditional log E[min(V_T/B, 1)] and its complementary put loss.
fn terminal_debt_log_tails(mean: f64, width: f64) -> Result<(f64, f64)> {
    if !mean.is_finite() || !width.is_finite() || width <= 0.0 {
        return Err(Error::Validation(
            "terminal debt log moneyness or width is not representable".into(),
        ));
    }
    let d = mean / width;
    let c = d + width;
    let log_gaussian = -0.5 * d * d;
    let log_below = if c >= 0.0 {
        // E[(V_T/B) 1_{V_T<B}] = exp(m+s²/2) Φ(-c). The large
        // exponents cancel analytically: m+s²/2 - c²/2 = -d²/2.
        log_gaussian + scaled_log_normal_tail(c)?
    } else {
        (0.5 * width).mul_add(width, mean) + log_norm_cdf(-c)?
    };
    let log_above = if d < 0.0 {
        log_gaussian + scaled_log_normal_tail(-d)?
    } else {
        log_norm_cdf(d)?
    };
    let log_factor = log_sum_probabilities(log_above, log_below);
    if log_factor <= -LN_2 {
        return Ok((log_factor, (-log_factor.exp()).ln_1p()));
    }

    let log_loss = if d >= 4.0 {
        // Φ(-d) - exp(m+s²/2) Φ(-c) = φ(d) * s * [R(d)-R(c)]/(c-d).
        // This also covers c rounded to d and avoids forming exp(m+s²/2).
        log_gaussian + LOG_DENSITY_AT_ZERO + width.ln() + mills_quotient(d, c).ln()
    } else if width <= 1.0 {
        // For small widths the Gaussian legs can coincide. The Black kernel
        // keeps their difference, including when total variance underflows.
        let log_forward = (0.5 * width).mul_add(width, mean);
        let log_time_value = black_log_time_value(log_forward.abs(), width)?;
        if log_forward >= 0.0 {
            log_time_value + log_forward
        } else {
            log_sum_probabilities(log_time_value, (-log_forward.exp_m1()).ln())
        }
    } else {
        let log_pd = log_norm_cdf(-d)?;
        log_pd + (-(log_below - log_pd).exp_m1()).ln()
    };
    if log_loss.is_nan() || log_loss >= 0.0 {
        return Err(Error::Internal(
            "terminal debt put loss is unresolved".into(),
        ));
    }
    Ok(((-log_loss.exp()).ln_1p(), log_loss))
}

impl MertonModel {
    /// Zero-coupon bond credit spread with an exogenous recovery rate.
    ///
    /// s = -ln(1 - PD * (1 - R)) / T
    ///
    /// # Convention
    ///
    /// This is the **continuously compounded zero-coupon spread** of a risky
    /// discount bond whose recovery `R` is a fixed fraction of face value
    /// **paid at maturity**: `price = e^{-rT}(1 - PD·LGD)`, hence the formula
    /// above. It is deliberately not:
    ///
    /// - Merton's *endogenous* debt spread, where recovery is the firm's own
    ///   terminal asset value — see [`Self::debt_spread`], which can differ
    ///   by a factor of two or more for the same model;
    /// - a CDS par spread, which has a premium leg, accrual on default, and
    ///   discounting of the protection payment at the default time — see
    ///   [`Self::cds_par_spread`] for the model's time-only approximation.
    ///
    /// With a first-passage barrier the underlying PD refers to a default
    /// that can occur at any time before `T`, while this formula still
    /// assumes recovery is paid at `T`. For CreditGrades it uses the native
    /// cumulative PD, including any origin mass.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for invalid inputs, a nonpositive price
    /// factor or an unrepresentable spread. Probability calculation errors
    /// propagate from the underlying default law.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Bond maturity T in years from the valuation date; must
    ///   be finite and strictly positive
    /// * `recovery` - Recovery rate as a decimal fraction of face value
    ///   (`0.40` is the senior-unsecured market convention), assumed paid at
    ///   maturity; must lie in `[0, 1]` independently of CreditGrades barrier
    ///   mean recovery
    #[inline]
    pub fn implied_spread(&self, horizon: f64, recovery: f64) -> Result<f64> {
        if !(horizon.is_finite() && horizon > 0.0) {
            return Err(Error::Validation(format!(
                "implied_spread: horizon must be > 0, got {horizon}"
            )));
        }
        if !(0.0..=1.0).contains(&recovery) {
            return Err(Error::Validation(format!(
                "implied_spread: recovery must be in [0, 1], got {recovery}"
            )));
        }
        let (log_pd, log_survival) = if let AssetDynamics::CreditGrades {
            barrier_uncertainty,
            ..
        } = self.dynamics
        {
            self.credit_grades_log_tails(horizon, barrier_uncertainty)?
        } else {
            let pd = self.default_probability(horizon)?;
            (pd.ln(), (-pd).ln_1p())
        };
        let log_lgd = (-recovery).ln_1p();
        zero_coupon_spread(
            log_pd + log_lgd,
            log_sum_probabilities(recovery.ln(), log_lgd + log_survival),
            horizon,
        )
    }

    /// Merton (1974) endogenous credit spread on the firm's zero-coupon debt.
    ///
    /// s = -ln(D / (B * e^{-rT})) / T
    ///
    /// where `D` is the model value of the firm's debt claim. Recovery is
    /// **endogenous**: debt holders receive `min(V_T, B)`, so the recovery
    /// rate is the firm's own terminal asset value relative to face rather
    /// than an assumed constant. The method values this capped payoff directly
    /// as a fraction of risk-free face value, using complementary put loss
    /// near par and the normalized truncated Poisson mixture under
    /// `JumpDiffusion`.
    ///
    /// This is the "risk structure of interest rates" of Merton (1974) and is
    /// the model-consistent spread. It is typically well below
    /// [`Self::implied_spread`] with a 40% exogenous recovery, because a firm
    /// that defaults in the Merton model usually retains substantial asset
    /// value.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `horizon <= 0`, if the barrier type
    /// is not `Terminal` (Black-Cox and CreditGrades do not specify the
    /// terminal asset-recovery payoff used here), or if terminal coordinates,
    /// a positive price factor or a finite spread cannot be represented.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Maturity T of the firm's debt in years from the
    ///   valuation date; must be finite and strictly positive
    pub fn debt_spread(&self, horizon: f64) -> Result<f64> {
        if !(horizon.is_finite() && horizon > 0.0) {
            return Err(Error::Validation(format!(
                "debt_spread: horizon must be > 0, got {horizon}"
            )));
        }
        if !matches!(self.barrier_type, MertonBarrierType::Terminal) {
            let message = if matches!(self.dynamics, AssetDynamics::CreditGrades { .. }) {
                "debt_spread: CreditGrades does not specify a terminal asset-recovery payoff; \
                 use implied_spread for a zero-coupon bond with an explicit maturity recovery."
            } else {
                "debt_spread: the endogenous Merton (1974) debt spread is defined for \
                 MertonBarrierType::Terminal only; a first-passage claim pays recovery at the \
                 hitting time. Use cds_par_spread or implied_spread instead."
            };
            return Err(Error::Validation(message.into()));
        }
        let log_moneyness = self.log_moneyness()?;
        let (mut log_factor, mut log_loss, mut log_mass) =
            (f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (weight, mean, width) in
            self.terminal_log_components(self.log_drift(self.risk_free_rate)?, horizon)?
        {
            if weight == 0.0 {
                continue;
            }
            if !(0.0..=1.0).contains(&weight) {
                return Err(Error::Internal("invalid terminal mixture weight".into()));
            }
            let log_weight = weight.ln();
            let (factor, loss) = terminal_debt_log_tails(log_moneyness + mean, width)?;
            log_factor = log_sum_probabilities(log_factor, log_weight + factor);
            log_loss = log_sum_probabilities(log_loss, log_weight + loss);
            log_mass = log_sum_probabilities(log_mass, log_weight);
        }
        zero_coupon_spread(log_loss - log_mass, log_factor - log_mass, horizon)
    }

    /// Approximate time-only CDS par spread implied by the model's survival curve.
    ///
    /// The model's risk-neutral survival probabilities are exported to a
    /// [`HazardCurve`] on the quarterly premium grid — the same object
    /// [`Self::to_hazard_curve`] hands to downstream pricers — and both CDS
    /// legs are priced against it on a quarterly premium grid: a protection
    /// leg discounting each period's default mass at the period midpoint, and
    /// a risky annuity carrying the standard half-period accrual on default.
    /// Because the curve is built through the standard
    /// bootstrap, a model whose survival curve cannot produce a usable hazard
    /// curve fails here rather than silently returning a spread no pricer
    /// could reproduce.
    ///
    /// Unlike [`Self::implied_spread`], this proxy includes the premium leg,
    /// accrual on default, and the timing of protection payments. It does not
    /// use a contractual CDS schedule or replace a CDS instrument pricer.
    ///
    /// # Arguments
    ///
    /// * `maturity` - CDS maturity in years from the valuation date; must be
    ///   finite and strictly positive
    /// * `recovery` - Recovery rate as a decimal fraction of notional
    ///   (`0.40` is the senior-unsecured market convention); must lie in
    ///   `[0, 1]`, independent of CreditGrades barrier mean recovery
    ///
    /// # Returns
    ///
    /// Par spread as a decimal fraction per annum (multiply by 10,000 for
    /// basis points).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `maturity` is not positive, if
    /// `recovery` is outside `[0, 1]`, if CreditGrades has origin default mass,
    /// if the implied survival curve is non-monotonic, or if the risky
    /// annuity collapses to zero. Propagates [`HazardCurve`] builder errors.
    pub fn cds_par_spread(&self, maturity: f64, recovery: f64) -> Result<f64> {
        if !(maturity.is_finite() && maturity > 0.0) {
            return Err(Error::Validation(format!(
                "cds_par_spread: maturity must be > 0, got {maturity}"
            )));
        }
        self.require_unit_credit_grades_origin()?;
        let periods = (maturity * CDS_PREMIUM_PERIODS_PER_YEAR).round().max(1.0);
        let tenors: Vec<f64> = (1..=(periods as usize))
            .map(|i| i as f64 * maturity / periods)
            .collect();
        let hazard = self.to_hazard_curve(
            "MERTON-CDS-PAR",
            CDS_CALIBRATION_ANCHOR,
            &tenors,
            recovery,
            DayCount::Act365F,
        )?;
        par_spread_from_survival(
            &hazard,
            self.risk_free_rate,
            maturity,
            matches!(self.dynamics, AssetDynamics::CreditGrades { .. }),
        )
    }
}

#[cfg(test)]
mod tests {

    use super::super::{AssetDynamics, MertonBarrierType, MertonModel};

    #[test]
    fn implied_spread_rejects_invalid_inputs() {
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).unwrap();
        assert!(m.implied_spread(0.0, 0.40).is_err(), "horizon = 0");
        assert!(m.implied_spread(-1.0, 0.40).is_err(), "horizon < 0");
        assert!(m.implied_spread(5.0, -0.1).is_err(), "recovery < 0");
        assert!(m.implied_spread(5.0, 1.1).is_err(), "recovery > 1");
    }

    #[test]
    fn implied_spread_monotonic_in_leverage() {
        let low_lev = MertonModel::new(100.0, 0.25, 40.0, 0.04, None, None, None).expect("valid");
        let mid_lev = MertonModel::new(100.0, 0.25, 70.0, 0.04, None, None, None).expect("valid");
        let high_lev = MertonModel::new(100.0, 0.25, 95.0, 0.04, None, None, None).expect("valid");

        let s_low = low_lev.implied_spread(5.0, 0.40).expect("spread");
        let s_mid = mid_lev.implied_spread(5.0, 0.40).expect("spread");
        let s_high = high_lev.implied_spread(5.0, 0.40).expect("spread");

        assert!(
            s_low < s_mid && s_mid < s_high,
            "Spread should increase with leverage: {s_low} < {s_mid} < {s_high}"
        );
    }

    #[test]
    fn credit_grades_zero_coupon_spread_uses_independent_maturity_recovery() {
        let model = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, 0.40).unwrap();
        // Credit record 04 parameters; independently evaluate the cumulative
        // PD and maturity payoff factor at 65-digit Decimal precision.
        for (recovery, expected) in [
            (0.2, 0.083_399_582_544_231_32),
            (0.6, 0.040_830_606_832_426_15),
        ] {
            assert!((model.implied_spread(1.0, recovery).unwrap() - expected).abs() < 1e-15);
        }
        assert!(model.debt_spread(1.0).is_err());
    }

    #[test]
    fn credit_grades_zero_recovery_spread_uses_log_survival_when_pd_rounds_to_one() {
        let model = MertonModel::new(
            1.0,
            100.0,
            1.0,
            0.04,
            None,
            Some(MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            }),
            Some(AssetDynamics::CreditGrades {
                barrier_uncertainty: 0.1,
                mean_recovery: 0.4,
            }),
        )
        .unwrap();
        assert_eq!(model.default_probability(1.0).unwrap(), 1.0);
        // Independent 125-digit Decimal Mills expansion with zero recovery.
        assert!((model.implied_spread(1.0, 0.0).unwrap() - 1_267.257_627_563_676).abs() < 1e-9);
    }

    #[test]
    fn credit_grades_cds_proxy_retains_default_mass_when_survival_rounds_to_one() {
        let model = MertonModel::credit_grades(25.0, 0.13, 80.0, 0.04, 0.0, 0.40).unwrap();
        // Standalone Decimal Gaussian survival and quarterly ACT/360 midpoint
        // calculation. Tolerance covers the far-tail and curve rounding.
        let spread = model.cds_par_spread(1.0, 0.60).unwrap();
        assert!((spread - 2.224_946_356_333_012_5e-24).abs() < 2e-37);
    }

    #[test]
    fn cds_par_spread_exceeds_zero_coupon_spread() {
        // The zero-coupon formula ignores the premium leg, accrual on
        // default, and discounting of the protection payment. For a name
        // with a material cumulative PD the true par spread is visibly
        // higher, which is why calibration must not use implied_spread.
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).expect("valid");
        let zero_coupon = m.implied_spread(5.0, 0.40).expect("zc");
        // Independent Gaussian survival worksheet with quarterly ACT/360 premium
        // and midpoint default payments. Allow compounded binary64 roundoff.
        assert!((zero_coupon - 0.04212346579703016).abs() < 1e-12);
        let par = m.cds_par_spread(5.0, 0.40).expect("R=40%");
        assert!((par - 0.05141992454779549).abs() < 1e-13);

        // Halving LGD halves the protection leg and leaves the annuity unchanged.
        let lgd_30 = m.cds_par_spread(5.0, 0.70).expect("R=70%");
        assert!((lgd_30 - 0.025709962273897744).abs() < 1e-14);
    }

    #[test]
    fn cds_par_spread_increases_with_leverage() {
        let low = MertonModel::new(100.0, 0.25, 60.0, 0.04, None, None, None).expect("valid");
        let high = MertonModel::new(100.0, 0.25, 90.0, 0.04, None, None, None).expect("valid");
        assert!(
            high.cds_par_spread(5.0, 0.40).expect("high")
                > low.cds_par_spread(5.0, 0.40).expect("low")
        );
    }

    // Endogenous debt spread

    #[test]
    fn debt_spread_matches_black_scholes_put_valuation() {
        // D = B e^{-rT} - Put(V, B), so the endogenous spread must agree with
        // an independently computed Black-Scholes put.
        let (v, sigma, b, r, t) = (100.0_f64, 0.25_f64, 80.0_f64, 0.04_f64, 5.0_f64);
        let m = MertonModel::new(v, sigma, b, r, None, None, None).expect("valid");

        // QuantLib 1.43 BlackCalculator put, spread in continuously compounded units.
        let expected = 0.018317779298837183;
        assert!((m.debt_spread(t).expect("spread") - expected).abs() < 1e-12);
    }

    #[test]
    fn zero_coupon_spreads_preserve_near_par_loss() {
        let model =
            MertonModel::new(7.538_324_933_661_922, 0.2, 1.0, 0.0, None, None, None).unwrap();
        // Credit record 04 tail case, evaluated at 95-digit Decimal precision
        // for the represented inputs. The two losses differ by recovery basis.
        assert!((model.debt_spread(1.0).unwrap() - 1.466_402_797_233_999e-25).abs() < 1e-37);
        assert!(
            (model.implied_spread(1.0, 0.4).unwrap() - 4.571_911_814_496_338e-24).abs() < 2e-36
        );
    }

    #[test]
    fn terminal_debt_spread_survives_price_factor_underflow() {
        let model = MertonModel::new(1e-300, 0.2, 1e300, 0.0, None, None, None).unwrap();
        // The normalized terminal payoff is the undiscounted asset/face ratio
        // to the shown precision; the -log of that ratio is finite.
        assert!((model.debt_spread(1.0).unwrap() - 1_381.551_055_796_427_4).abs() < 1e-11);
        assert!(model.implied_spread(1.0, 0.0).is_err());
        // Positive obligation recovery makes the price factor positive.
        assert!((model.implied_spread(1.0, 1e-300).unwrap() - 690.775_527_898_213_7).abs() < 1e-11);
    }

    #[test]
    fn terminal_debt_spread_prices_the_jump_mixture() {
        let model = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            None,
            None,
            Some(AssetDynamics::JumpDiffusion {
                jump_intensity: 0.6,
                jump_mean: -0.12,
                jump_vol: 0.2,
            }),
        )
        .unwrap();
        // Standalone 90-digit Decimal Poisson/Gaussian integration over
        // counts 0 through 60; omitted weight is below 1e-79.
        assert!((model.debt_spread(2.0).unwrap() - 0.036_952_883_323_295_4).abs() < 1e-14);
    }

    #[test]
    fn debt_spread_below_exogenous_forty_percent_recovery_spread() {
        // Endogenous recovery in the Merton model is the firm's own terminal
        // asset value, which for a moderately levered firm is far above 40%.
        let m = MertonModel::new(100.0, 0.25, 80.0, 0.04, None, None, None).expect("valid");
        assert!(m.debt_spread(5.0).expect("endogenous") < m.implied_spread(5.0, 0.40).expect("zc"));
    }

    #[test]
    fn debt_spread_rejects_first_passage_barrier() {
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            Some(0.0),
            Some(MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            }),
            Some(AssetDynamics::GeometricBrownian),
        )
        .expect("valid");
        assert!(m.debt_spread(5.0).is_err());
    }
}
