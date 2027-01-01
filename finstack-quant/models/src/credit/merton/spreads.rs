use std::f64::consts::LN_2;

use super::hazard_curve::SurvivalBasis;
use finstack_quant_core::math::special_functions::log_norm_cdf;
use finstack_quant_core::math::summation::log_add_exp;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_core::{Error, Result};

use crate::closed_form::{black_log_time_value, mills_quotient};

use super::default_probability::{LOG_DENSITY_AT_ZERO, scaled_log_normal_tail};
use super::{AssetDynamics, MertonBarrierType, MertonModel};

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
    let log_factor = log_add_exp(log_above, log_below);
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
            log_add_exp(log_time_value, (-log_forward.exp_m1()).ln())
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
    ///   [`Self::cds_proxy_spread`] for the model's time-only approximation.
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
        let (log_pd, log_survival) = self.log_tails(horizon)?;
        let log_lgd = (-recovery).ln_1p();
        zero_coupon_spread(
            log_pd + log_lgd,
            log_add_exp(recovery.ln(), log_lgd + log_survival),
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
                 hitting time. Use cds_proxy_spread or implied_spread instead."
            };
            return Err(Error::Validation(message.into()));
        }
        let log_moneyness = self.log_moneyness()?;
        let (mut log_factor, mut log_loss) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (weight, mean, width) in self.terminal_log_components(self.risk_free_rate, horizon)? {
            let log_weight = super::default_probability::log_weight(weight);
            let (factor, loss) = terminal_debt_log_tails(log_moneyness + mean, width)?;
            log_factor = log_add_exp(log_factor, log_weight + factor);
            log_loss = log_add_exp(log_loss, log_weight + loss);
        }
        let (loss, factor) = super::default_probability::complementary_tails(log_loss, log_factor)?;
        zero_coupon_spread(loss, factor, horizon)
    }

    /// Price a time-only CDS proxy with midpoint default and half-period premium on default.
    /// Discount at the model's continuous flat rate. No contractual calendar or settlement rules apply.
    ///
    /// # Arguments
    ///
    /// * `maturity` - Positive finite elapsed ACT/365F years.
    /// * `recovery` - Independent obligation recovery as a fraction of par in `[0, 1]`.
    /// * `intervals` - Positive number of uniform steps with ACT/360 premium accrual.
    /// * `survival_basis` - Explicit survival law and treatment of the origin atom.
    pub fn cds_proxy_spread(
        &self,
        maturity: f64,
        recovery: f64,
        intervals: usize,
        survival_basis: SurvivalBasis,
    ) -> Result<f64> {
        if !(0.0..=1.0).contains(&recovery) {
            return Err(Error::Validation(
                "CDS proxy recovery must be in [0,1]".into(),
            ));
        }
        let (_, origin) = self.survival_origin(survival_basis)?;
        let grid = TimeGrid::uniform(maturity, intervals)?;
        let mut previous = origin;
        let (mut protection, mut annuity) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for pair in grid.get_times().windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let log = self.next_log_survival(end, previous)?;
            let discount_mid = -self.risk_free_rate * start.midpoint(end);
            let discount_end = -self.risk_free_rate * end;
            let default = if log.partial_cmp(&previous) == Some(std::cmp::Ordering::Equal) {
                f64::NEG_INFINITY
            } else {
                discount_mid + (previous - origin) + (-(log - previous).exp_m1()).ln()
            };
            let premium = log_add_exp(discount_end + (log - origin), default - LN_2);
            let accrual_log = (end - start).ln() + (365.0_f64 / 360.0).ln();
            protection = log_add_exp(protection, default);
            annuity = log_add_exp(annuity, accrual_log + premium);
            previous = log;
        }
        let pv = annuity.exp();
        if !(pv.is_finite() && pv > 0.0) {
            return Err(Error::Validation(
                "CDS proxy requires finite positive annuity".into(),
            ));
        }
        if recovery.to_bits() == 1.0f64.to_bits() || protection == f64::NEG_INFINITY {
            return Ok(0.0);
        }
        let spread = (protection - annuity + (-recovery).ln_1p()).exp();
        if !spread.is_finite() || spread == 0.0 {
            return Err(Error::Validation(
                "CDS proxy spread is not representable".into(),
            ));
        }
        Ok(spread)
    }
}

#[cfg(test)]
mod tests {

    use super::super::{AssetDynamics, MertonBarrierType, MertonModel};
    use super::SurvivalBasis;

    #[test]
    fn implied_spread_rejects_invalid_inputs() {
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        assert!(m.implied_spread(0.0, 0.40).is_err(), "horizon = 0");
        assert!(m.implied_spread(-1.0, 0.40).is_err(), "horizon < 0");
        assert!(m.implied_spread(5.0, -0.1).is_err(), "recovery < 0");
        assert!(m.implied_spread(5.0, 1.1).is_err(), "recovery > 1");
    }

    #[test]
    fn implied_spread_monotonic_in_leverage() {
        let low_lev = MertonModel::new(
            100.0,
            0.25,
            40.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let mid_lev = MertonModel::new(
            100.0,
            0.25,
            70.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let high_lev = MertonModel::new(
            100.0,
            0.25,
            95.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");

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
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::CreditGrades {
                barrier_uncertainty: 0.1,
                mean_recovery: 0.4,
            },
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
        let spread = model
            .cds_proxy_spread(1.0, 0.60, 4, SurvivalBasis::Unconditional)
            .unwrap();
        assert!((spread - 2.224_946_356_333_012_5e-24).abs() < 2e-37);
    }

    #[test]
    fn cds_proxy_spread_exceeds_zero_coupon_spread() {
        // The zero-coupon formula ignores the premium leg, accrual on
        // default, and discounting of the protection payment. For a name
        // with a material cumulative PD the proxy spread is visibly
        // higher, which is why calibration must not use implied_spread.
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let zero_coupon = m.implied_spread(5.0, 0.40).expect("zc");
        // Independent Gaussian survival worksheet with quarterly ACT/360 premium
        // and midpoint default payments. Allow compounded binary64 roundoff.
        assert!((zero_coupon - 0.04212346579703016).abs() < 1e-12);
        let par = m
            .cds_proxy_spread(5.0, 0.40, 20, SurvivalBasis::TerminalProxy)
            .expect("R=40%");
        assert!((par - 0.05141992454779549).abs() < 1e-13);

        // Halving LGD halves the protection leg and leaves the annuity unchanged.
        let lgd_30 = m
            .cds_proxy_spread(5.0, 0.70, 20, SurvivalBasis::TerminalProxy)
            .expect("R=70%");
        assert!((lgd_30 - 0.025709962273897744).abs() < 1e-14);
    }

    #[test]
    fn cds_proxy_spread_increases_with_leverage() {
        let low = MertonModel::new(
            100.0,
            0.25,
            60.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let high = MertonModel::new(
            100.0,
            0.25,
            90.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        assert!(
            high.cds_proxy_spread(5.0, 0.40, 20, SurvivalBasis::TerminalProxy)
                .expect("high")
                > low
                    .cds_proxy_spread(5.0, 0.40, 20, SurvivalBasis::TerminalProxy)
                    .expect("low")
        );
    }

    // Endogenous debt spread

    #[test]
    fn debt_spread_matches_black_scholes_put_valuation() {
        // D = B e^{-rT} - Put(V, B), so the endogenous spread must agree with
        // an independently computed Black-Scholes put.
        let (v, sigma, b, r, t) = (100.0_f64, 0.25_f64, 80.0_f64, 0.04_f64, 5.0_f64);
        let m = MertonModel::new(
            v,
            sigma,
            b,
            r,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");

        // QuantLib 1.43 BlackCalculator put, spread in continuously compounded units.
        let expected = 0.018317779298837183;
        assert!((m.debt_spread(t).expect("spread") - expected).abs() < 1e-12);
    }

    #[test]
    fn zero_coupon_spreads_preserve_near_par_loss() {
        let model = MertonModel::new(
            7.538_324_933_661_922,
            0.2,
            1.0,
            0.0,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        // Credit record 04 tail case, evaluated at 95-digit Decimal precision
        // for the represented inputs. The two losses differ by recovery basis.
        assert!((model.debt_spread(1.0).unwrap() - 1.466_402_797_233_999e-25).abs() < 1e-37);
        assert!(
            (model.implied_spread(1.0, 0.4).unwrap() - 4.571_911_814_496_338e-24).abs() < 2e-36
        );
    }

    #[test]
    fn terminal_debt_spread_survives_price_factor_underflow() {
        let model = MertonModel::new(
            1e-300,
            0.2,
            1e300,
            0.0,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        // The normalized terminal payoff is the undiscounted asset/face ratio
        // to the shown precision; the -log of that ratio is finite.
        assert!((model.debt_spread(1.0).unwrap() - 1_381.551_055_796_427_4).abs() < 1e-11);
        // 80-digit continued fraction for Mills' ratio at z=(600 ln(10)+.02)/.2.
        // The price underflows, but log survival resolves the zero-recovery spread.
        // Allow rounding in the squared tail coordinate (roughly ten ulps).
        assert!((model.implied_spread(1.0, 0.0).unwrap() - 23_859_242.037_033_733).abs() < 4e-8);
        let defaulted = MertonModel::new(
            1.0,
            0.2,
            2.0,
            0.0,
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        assert!(defaulted.implied_spread(1.0, 0.0).is_err());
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
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 0.6,
                jump_mean: -0.12,
                jump_vol: 0.2,
                omitted_mass_budget: 1e-16,
                max_terms: 1_000_000,
            },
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
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        assert!(m.debt_spread(5.0).expect("endogenous") < m.implied_spread(5.0, 0.40).expect("zc"));
    }

    #[test]
    fn debt_spread_rejects_first_passage_barrier() {
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        assert!(m.debt_spread(5.0).is_err());
    }
}
