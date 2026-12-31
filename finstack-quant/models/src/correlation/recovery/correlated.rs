//! Checked logistic-normal recovery with independent Gaussian coordinates.

use super::{Result, validate_correlated_inputs, validate_finite_recovery_input};
use finstack_quant_core::math::{
    integration::adaptive_simpson,
    scaled::{ScaledFloat as Scale, scaled_float_sum},
    special_functions::{logistic, logistic_tails, norm_cdf, norm_pdf},
};

/// Hard limit on integrand evaluations per recovery expectation.
const RECOVERY_EXPECTATION_MAX_EVALS: usize = 100_000;

/// Recovery with affine log odds and Gaussian systematic and residual shocks.
///
/// The zero-shock center is the unconditional median. The common loading
/// affects conditional outcomes, while the marginal logit standard deviation
/// is independent of that loading.
#[derive(Debug, Clone, Copy)]
pub struct CorrelatedRecovery {
    center: f64,
    logit: f64,
    logit_scale: f64,
    systematic_loading: f64,
    residual_loading: f64,
    unconditional_expected_recovery: f64,
    unconditional_lgd: f64,
}

impl CorrelatedRecovery {
    /// Construct a logistic-normal recovery distribution and integrate its marginal mean.
    ///
    /// # Arguments
    ///
    /// * `center` - Decimal recovery at zero total shock, strictly between zero and one.
    /// * `logit_scale` - Positive finite standard deviation of recovery log odds.
    /// * `systematic_loading` - Signed common Gaussian loading in [-1, 1].
    pub fn new(center: f64, logit_scale: f64, systematic_loading: f64) -> Result<Self> {
        validate_correlated_inputs(center, logit_scale, systematic_loading)?;
        let mut model = Self {
            center,
            logit: center.ln() - (-center).ln_1p(),
            logit_scale,
            systematic_loading,
            residual_loading: ((1.0 - systematic_loading) * (1.0 + systematic_loading)).sqrt(),
            unconditional_expected_recovery: center,
            unconditional_lgd: 1.0 - center,
        };
        (
            model.unconditional_expected_recovery,
            model.unconditional_lgd,
        ) = model.gaussian_expectation(Scale::new(0.0), 1.0)?;
        Ok(model)
    }

    fn shock(&self, market: f64, residual: f64) -> finstack_quant_core::Result<Scale> {
        if self.systematic_loading == 0.0 {
            return Ok(Scale::new(residual));
        }
        if self.residual_loading == 0.0 {
            return Ok(Scale::new(self.systematic_loading * market));
        }
        // Combine the signed shocks before scaling. The sum can be larger
        // than binary64 even if its logit displacement is small.
        let common = Scale::new(self.systematic_loading).mul_exact(Scale::new(market));
        let specific = Scale::new(self.residual_loading).mul_exact(Scale::new(residual));
        scaled_float_sum(common.into_iter().chain(specific))
    }

    fn sample_logit(&self, shock: Scale) -> finstack_quant_core::Result<Scale> {
        let [product, error] = Scale::new(self.logit_scale).mul_exact(shock);
        scaled_float_sum([Scale::new(self.logit), product, error])
    }

    // An overflow at the last conversion here implies log odds outside the
    // finite binary64 range, where both sigmoid tails round to their endpoints.
    fn sample(&self, shock: Scale) -> finstack_quant_core::Result<(f64, f64)> {
        if shock.is_zero() {
            return Ok((self.center, 1.0 - self.center));
        }
        logistic_tails(self.sample_logit(shock)?.at_exponent(0))
    }

    pub(in crate::correlation) fn sample_loss_amount(
        &self,
        notional: f64,
        market_factor: f64,
        idiosyncratic_normal: f64,
    ) -> finstack_quant_core::Result<f64> {
        let shock = self.shock(market_factor, idiosyncratic_normal)?;
        if shock.is_zero() {
            return super::spec::fixed_loss_amount(notional, 1.0 - self.center);
        }
        let logit = self.sample_logit(shock)?.at_exponent(0);
        let amount = if logit > -f64::MIN_POSITIVE.ln() {
            // Here 1 + exp(-logit) rounds to one. Split the exponent
            // so neither factor becomes subnormal before scaling.
            let half = (-0.5 * logit).exp();
            (notional * half) * half
        } else {
            notional * logistic(-logit)?
        };
        if !amount.is_finite() || (notional != 0.0 && amount == 0.0) {
            return Err(crate::invalid_input(
                "positive recovery-model loss cannot be represented",
            ));
        }
        Ok(amount)
    }

    // Evaluate the smaller of E[sigmoid(X)] and E[sigmoid(-X)] directly.
    // Even a representable LGD can be smaller than half an ulp at recovery 1.
    fn gaussian_expectation(&self, shock_mean: Scale, shock_std: f64) -> Result<(f64, f64)> {
        if shock_std == 0.0 {
            return Ok(self.sample(shock_mean)?);
        }
        let logit = self.sample_logit(shock_mean)?;
        let center = logit.at_exponent(0);
        let deviation = self.logit_scale * shock_std;
        let tail = if center == 0.0 {
            0.5
        } else if deviation <= 1.0 {
            // Pair positive and negative normal shocks, scaling the
            // integrand by exp(|center|) to resolve a tiny expectation.
            // exp(c) sigmoid(-c+x) = exp(x) sigmoid(c-x).
            let c = center.abs();
            let integral =
                adaptive_simpson(
                    |x| {
                        let shift = deviation * x;
                        Ok((shift.exp() * logistic(c - shift)?
                            + (-shift).exp() * logistic(c + shift)?)
                            * norm_pdf(x)?)
                    },
                    0.0,
                    10.0,
                    1e-12,
                    24,
                    RECOVERY_EXPECTATION_MAX_EVALS,
                )?;
            (-c).exp() * integral
        } else {
            // Integration by parts against the logistic density resolves
            // arbitrarily steep logits. Standardize before multiplying by
            // the scale, which itself may exceed the floating-point range.
            let distance = logit.abs().div_scaled(Scale::new(deviation)).at_exponent(0);
            // If c >= d², tilt the Gaussian before integrating:
            // E[S(-c+dZ)] = exp(-c+d²/2) E[S(c-d²+dZ)]. This keeps
            // the dominant mass inside the logistic integration range.
            let (a, scale) = if distance >= deviation {
                let log_scale = (0.5 * deviation - distance) * deviation;
                (distance - deviation, log_scale.exp())
            } else {
                (-distance, 1.0)
            };
            scale
                * adaptive_simpson(
                    |x| {
                        let tail = (-x).exp();
                        let density = tail / (1.0 + tail).powi(2);
                        Ok(density * (norm_cdf(a + x / deviation)? + norm_cdf(a - x / deviation)?))
                    },
                    0.0,
                    36.0,
                    1e-12,
                    24,
                    RECOVERY_EXPECTATION_MAX_EVALS,
                )?
        };
        if !(0.0..=1.0).contains(&tail) {
            return Err(finstack_quant_core::Error::Internal(
                "recovery expectation outside [0, 1]".into(),
            )
            .into());
        }
        Ok(if center > 0.0 {
            (1.0 - tail, tail)
        } else {
            (tail, 1.0 - tail)
        })
    }
}

impl CorrelatedRecovery {
    /// Expected (unconditional) recovery rate in decimal form.
    pub fn expected_recovery(&self) -> f64 {
        self.unconditional_expected_recovery
    }

    /// Expected recovery rate conditional on the systematic market factor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization; low
    ///   values represent credit stress.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a non-finite factor, or a core computation
    /// error if conditional integration fails.
    pub fn conditional_recovery(&self, market_factor: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        if self.systematic_loading == 0.0 {
            return Ok(self.unconditional_expected_recovery);
        }
        self.gaussian_expectation(self.shock(market_factor, 0.0)?, self.residual_loading)
            .map(|(recovery, _)| recovery)
    }

    /// Sample bounded recovery from the canonical logistic-normal law for one obligor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization; low
    ///   values represent credit stress.
    /// * `idiosyncratic_normal` - Finite independent obligor standard-normal
    ///   realization (ignored when `|rho| = 1` or the distribution is degenerate).
    ///
    /// # Errors
    ///
    /// Returns a validation error if either factor is non-finite.
    pub fn sample_recovery(&self, market_factor: f64, idiosyncratic_normal: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        validate_finite_recovery_input("idiosyncratic_normal", idiosyncratic_normal)?;
        Ok(self
            .sample(self.shock(market_factor, idiosyncratic_normal)?)?
            .0)
    }

    pub(in crate::correlation) fn uses_systematic_factor(&self) -> bool {
        self.systematic_loading != 0.0
    }

    /// Whether sampling needs an independent obligor recovery draw.
    pub fn has_idiosyncratic_dispersion(&self) -> bool {
        self.systematic_loading.abs() < 1.0
    }

    /// Unconditional loss given default (`1 - expected_recovery`).
    pub fn lgd(&self) -> f64 {
        self.unconditional_lgd
    }

    /// Conditional LGD given the systematic market factor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization.
    ///
    /// # Errors
    ///
    /// Propagates validation and computation errors from [`Self::conditional_recovery`].
    pub fn conditional_lgd(&self, market_factor: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        if self.systematic_loading == 0.0 {
            return Ok(self.unconditional_lgd);
        }
        self.gaussian_expectation(self.shock(market_factor, 0.0)?, self.residual_loading)
            .map(|(_, lgd)| lgd)
    }

    /// Standard deviation of the recovery log odds.
    pub fn get_logit_scale(&self) -> f64 {
        self.logit_scale
    }

    /// Model name for diagnostics.
    pub fn model_name(&self) -> &'static str {
        "Logistic-Normal Recovery"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditional_and_unconditional_means_match_independent_quadrature() {
        // Offline logistic-normal integration over [-12,12] on 192
        // Gauss-Legendre panels with 24 points each. The allowance covers
        // the production quadrature error even at 1% and 99% locations.
        // Columns are center, logit scale, loading, unconditional and Z=-2,0,+2.
        // Logit scales convert the independent panel inputs from local decimal
        // recovery units using s = local / (center * (1-center)) offline.
        let cases = [
            (
                0.01,
                1.01010101010101,
                -1.0,
                0.016118108769410257,
                [
                    0.07077021531643665,
                    0.010000000000000005,
                    0.0013378911714961414,
                ],
            ),
            (
                0.01,
                1.01010101010101,
                -0.4,
                0.016118108769410257,
                [
                    0.03234218523837058,
                    0.014980103849575533,
                    0.006802235774744243,
                ],
            ),
            (
                0.01,
                1.01010101010101,
                0.0,
                0.016118108769410257,
                [
                    0.016118108769410257,
                    0.016118108769410257,
                    0.016118108769410257,
                ],
            ),
            (
                0.01,
                1.01010101010101,
                0.4,
                0.016118108769410257,
                [
                    0.006802235774744243,
                    0.014980103849575533,
                    0.03234218523837058,
                ],
            ),
            (
                0.01,
                1.01010101010101,
                1.0,
                0.016118108769410257,
                [
                    0.0013378911714961414,
                    0.010000000000000005,
                    0.07077021531643665,
                ],
            ),
            (
                0.01,
                25.25252525252525,
                -1.0,
                0.4279876161844497,
                [1.0, 0.010000000000000005, 1.1757095958444378e-24],
            ),
            (
                0.01,
                25.25252525252525,
                -0.4,
                0.4279876161844497,
                [0.7492945523948933, 0.4215474971885207, 0.1427281937731387],
            ),
            (
                0.01,
                25.25252525252525,
                0.0,
                0.4279876161844497,
                [0.4279876161844497, 0.4279876161844497, 0.4279876161844497],
            ),
            (
                0.01,
                25.25252525252525,
                0.4,
                0.4279876161844497,
                [0.1427281937731387, 0.4215474971885207, 0.7492945523948933],
            ),
            (
                0.01,
                25.25252525252525,
                1.0,
                0.4279876161844497,
                [1.1757095958444378e-24, 0.010000000000000005, 1.0],
            ),
            (
                0.01,
                50.5050505050505,
                -1.0,
                0.46377618050780056,
                [1.0, 0.010000000000000005, 1.368470123223071e-46],
            ),
            (
                0.01,
                50.5050505050505,
                -0.4,
                0.46377618050780056,
                [0.7802410465326538, 0.46049175837860035, 0.16567523012642688],
            ),
            (
                0.01,
                50.5050505050505,
                0.0,
                0.46377618050780056,
                [
                    0.46377618050780056,
                    0.46377618050780056,
                    0.46377618050780056,
                ],
            ),
            (
                0.01,
                50.5050505050505,
                0.4,
                0.46377618050780056,
                [0.16567523012642688, 0.46049175837860035, 0.7802410465326538],
            ),
            (
                0.01,
                50.5050505050505,
                1.0,
                0.46377618050780056,
                [1.368470123223071e-46, 0.010000000000000005, 1.0],
            ),
            (
                0.4,
                0.04166666666666667,
                -1.0,
                0.40004163270615756,
                [0.42015630603786325, 0.4000000000000001, 0.38017666496845925],
            ),
            (
                0.4,
                0.04166666666666667,
                -0.4,
                0.40004163270615756,
                [0.40805838538941464, 0.4000349760331422, 0.39206481774667645],
            ),
            (
                0.4,
                0.04166666666666667,
                0.0,
                0.40004163270615756,
                [
                    0.40004163270615756,
                    0.40004163270615756,
                    0.40004163270615756,
                ],
            ),
            (
                0.4,
                0.04166666666666667,
                0.4,
                0.40004163270615756,
                [0.39206481774667645, 0.4000349760331422, 0.40805838538941464],
            ),
            (
                0.4,
                0.04166666666666667,
                1.0,
                0.40004163270615756,
                [0.38017666496845925, 0.4000000000000001, 0.42015630603786325],
            ),
            (
                0.4,
                1.0416666666666667,
                -1.0,
                0.4179341099624816,
                [0.8426220426065224, 0.4000000000000001, 0.07664719128875165],
            ),
            (
                0.4,
                1.0416666666666667,
                -0.4,
                0.4179341099624816,
                [0.5887711189574557, 0.41579596812139974, 0.25965932164956096],
            ),
            (
                0.4,
                1.0416666666666667,
                0.0,
                0.4179341099624816,
                [0.4179341099624816, 0.4179341099624816, 0.4179341099624816],
            ),
            (
                0.4,
                1.0416666666666667,
                0.4,
                0.4179341099624816,
                [0.25965932164956096, 0.41579596812139974, 0.5887711189574557],
            ),
            (
                0.4,
                1.0416666666666667,
                1.0,
                0.4179341099624816,
                [0.07664719128875165, 0.4000000000000001, 0.8426220426065224],
            ),
            (
                0.4,
                2.0833333333333335,
                -1.0,
                0.44034219193628366,
                [0.9772727593198087, 0.4000000000000001, 0.01023016441838195],
            ),
            (
                0.4,
                2.0833333333333335,
                -0.4,
                0.44034219193628366,
                [0.688315749785765, 0.4371727464636531, 0.21061834762403936],
            ),
            (
                0.4,
                2.0833333333333335,
                0.0,
                0.44034219193628366,
                [
                    0.44034219193628366,
                    0.44034219193628366,
                    0.44034219193628366,
                ],
            ),
            (
                0.4,
                2.0833333333333335,
                0.4,
                0.44034219193628366,
                [0.21061834762403936, 0.4371727464636531, 0.688315749785765],
            ),
            (
                0.4,
                2.0833333333333335,
                1.0,
                0.44034219193628366,
                [0.01023016441838195, 0.4000000000000001, 0.9772727593198087],
            ),
            (
                0.5,
                0.04,
                -1.0,
                0.5,
                [0.519989340155582, 0.5, 0.48001065984441826],
            ),
            (
                0.5,
                0.04,
                -0.4,
                0.5,
                [0.5079966321238465, 0.5, 0.49200336787615356],
            ),
            (0.5, 0.01, 0.0, 0.5, [0.5, 0.5, 0.5]),
            (
                0.5,
                0.04,
                0.4,
                0.5,
                [0.49200336787615356, 0.5, 0.5079966321238465],
            ),
            (
                0.5,
                0.04,
                1.0,
                0.5,
                [0.48001065984441826, 0.5, 0.519989340155582],
            ),
            (
                0.5,
                1.0,
                -1.0,
                0.5,
                [0.8807970779778824, 0.5, 0.11920292202211755],
            ),
            (
                0.5,
                1.0,
                -0.4,
                0.5,
                [0.6638632887562665, 0.5, 0.33613671124373357],
            ),
            (0.5, 0.25, 0.0, 0.5, [0.5, 0.5, 0.5]),
            (
                0.5,
                1.0,
                0.4,
                0.5,
                [0.33613671124373357, 0.5, 0.6638632887562665],
            ),
            (
                0.5,
                1.0,
                1.0,
                0.5,
                [0.11920292202211755, 0.5, 0.8807970779778824],
            ),
            (
                0.5,
                2.0,
                -1.0,
                0.5,
                [0.9820137900379085, 0.5, 0.017986209962091562],
            ),
            (
                0.5,
                2.0,
                -0.4,
                0.5,
                [0.7378458541160141, 0.5, 0.262154145883986],
            ),
            (0.5, 0.5, 0.0, 0.5, [0.5, 0.5, 0.5]),
            (
                0.5,
                2.0,
                0.4,
                0.5,
                [0.262154145883986, 0.5, 0.7378458541160141],
            ),
            (
                0.5,
                2.0,
                1.0,
                0.5,
                [0.017986209962091562, 0.5, 0.9820137900379085],
            ),
            (
                0.99,
                1.010101010101009,
                -1.0,
                0.9838818912305898,
                [0.9986621088285039, 0.99, 0.9292297846835634],
            ),
            (
                0.99,
                1.010101010101009,
                -0.4,
                0.9838818912305898,
                [0.9931977642252559, 0.9850198961504245, 0.9676578147616295],
            ),
            (
                0.99,
                1.010101010101009,
                0.0,
                0.9838818912305898,
                [0.9838818912305898, 0.9838818912305898, 0.9838818912305898],
            ),
            (
                0.99,
                1.010101010101009,
                0.4,
                0.9838818912305898,
                [0.9676578147616295, 0.9850198961504245, 0.9931977642252559],
            ),
            (
                0.99,
                1.010101010101009,
                1.0,
                0.9838818912305898,
                [0.9292297846835634, 0.99, 0.9986621088285039],
            ),
            (
                0.99,
                25.252525252525228,
                -1.0,
                0.5720123838155504,
                [1.0, 0.99, 1.1523129748871763e-20],
            ),
            (
                0.99,
                25.252525252525228,
                -0.4,
                0.5720123838155504,
                [0.8572718062268614, 0.5784525028114795, 0.2507054476051068],
            ),
            (
                0.99,
                25.252525252525228,
                0.0,
                0.5720123838155504,
                [0.5720123838155504, 0.5720123838155504, 0.5720123838155504],
            ),
            (
                0.99,
                25.252525252525228,
                0.4,
                0.5720123838155504,
                [0.2507054476051068, 0.5784525028114795, 0.8572718062268614],
            ),
            (
                0.99,
                25.252525252525228,
                1.0,
                0.5720123838155504,
                [1.1523129748871763e-20, 0.99, 1.0],
            ),
            (
                0.99,
                50.505050505050455,
                -1.0,
                0.5362238194921995,
                [1.0, 0.99, 1.3412375677710578e-42],
            ),
            (
                0.99,
                50.505050505050455,
                -0.4,
                0.5362238194921995,
                [0.8343247698735732, 0.5395082416213997, 0.21975895346734625],
            ),
            (
                0.99,
                50.505050505050455,
                0.0,
                0.5362238194921995,
                [0.5362238194921995, 0.5362238194921995, 0.5362238194921995],
            ),
            (
                0.99,
                50.505050505050455,
                0.4,
                0.5362238194921995,
                [0.21975895346734625, 0.5395082416213997, 0.8343247698735732],
            ),
            (
                0.99,
                50.505050505050455,
                1.0,
                0.5362238194921995,
                [1.3412375677710578e-42, 0.99, 1.0],
            ),
        ];
        for (mean, vol, rho, unconditional, conditional) in cases {
            let model = CorrelatedRecovery::new(mean, vol, rho).expect("valid parameters");
            assert!((model.expected_recovery() - unconditional).abs() < 1e-10);
            for (z, expected) in [-2.0, 0.0, 2.0].into_iter().zip(conditional) {
                let actual = model.conditional_recovery(z).expect("conditional mean");
                assert!(
                    (actual - expected).abs() < 1e-10,
                    "{mean}/{vol}/{rho}/{z}: {actual} vs {expected}"
                );
            }
        }
    }

    #[test]
    fn conditional_lgd_preserves_the_logistic_tail() {
        // The logit has center 40 and variance scale²(1-rho²). The difference
        // between sigmoid(-x) and exp(-x) is bounded by exp(-2x), so the
        // lognormal moment is a relative oracle to better than 1e-15 here.
        for (vol, rho, z, reference) in [
            (1.0, 1.0, 40.0, 4.248354255291589e-18),
            (1.0, 0.5, 80.0, 6.181318967705964e-18),
            (2.0, 0.5, 40.0, 1.903980283286452e-17),
        ] {
            let model = CorrelatedRecovery::new(0.5, vol, rho).unwrap();
            let spec = RecoverySpec::logistic_normal(0.5, vol, rho).unwrap();
            for value in [
                model.conditional_lgd(z).unwrap(),
                model.conditional_recovery(-z).unwrap(),
                spec.build().unwrap().conditional_lgd(z).unwrap(),
            ] {
                assert!((value / reference - 1.0).abs() < 1e-11, "{value}");
            }
        }
    }

    #[test]
    fn loss_scales_the_complementary_tail_before_rounding() {
        let model = CorrelatedRecovery::new(0.5, 1.0, 1.0).unwrap();
        assert_eq!(model.sample_recovery(40.0, 0.0).unwrap(), 1.0);
        let loss = model.sample_loss_amount(1e20, 40.0, 0.0).unwrap();
        assert!((loss - 424.8354255291589).abs() < 1e-11);
        let loss = model.sample_loss_amount(1e300, 800.0, 0.0).unwrap();
        assert!((loss / 3.667874584177687e-48 - 1.0).abs() < 1e-13);
        assert!(model.sample_loss_amount(1.0, 800.0, 0.0).is_err());
        assert_eq!(model.sample_loss_amount(0.0, 800.0, 0.0).unwrap(), 0.0);
    }

    #[test]
    fn samples_use_both_shocks_and_location_is_not_conditional_mean() {
        let model = CorrelatedRecovery::new(0.4, 1.0416666666666667, 0.4).expect("model");
        assert_eq!(model.sample_recovery(0.0, 0.0).expect("sample"), 0.4);
        assert!((model.conditional_recovery(0.0).expect("mean") - 0.4).abs() > 1e-3);
        for (z, e, expected) in [
            (-2.0, 1.0, 0.4294500774294832),
            (0.0, -1.0, 0.20421293782795827),
            (2.0, -0.5, 0.48763167124604956),
        ] {
            assert!((model.sample_recovery(z, e).expect("sample") - expected).abs() < 1e-14);
        }
        let independent = CorrelatedRecovery::new(0.4, 1.0416666666666667, 0.0).expect("model");
        assert!(independent.has_idiosyncratic_dispersion());
        assert_ne!(
            independent.sample_recovery(0.0, -1.0).expect("sample"),
            independent.sample_recovery(0.0, 1.0).expect("sample")
        );
        assert_eq!(
            independent.conditional_recovery(4.0).expect("mean"),
            independent.expected_recovery()
        );
    }

    #[test]
    fn constant_and_perfect_systematic_cases_are_exact() {
        for mean in [0.0, 1.0, 0.4] {
            let model = RecoverySpec::constant(mean).unwrap().build().unwrap();
            assert!(!model.is_stochastic());
            assert!(!model.has_idiosyncratic_dispersion());
            assert_eq!(model.expected_recovery(), mean);
            for z in [-100.0, 0.0, 100.0] {
                assert_eq!(model.conditional_recovery(z).expect("mean"), mean);
                assert_eq!(model.sample_recovery(z, -z).expect("sample"), mean);
            }
        }
        for rho in [-1.0, 1.0] {
            let model = CorrelatedRecovery::new(0.4, 1.0416666666666667, rho).expect("model");
            assert!(!model.has_idiosyncratic_dispersion());
            for z in [-2.0, 0.0, 2.0] {
                assert_eq!(
                    model.conditional_recovery(z).expect("mean"),
                    model.sample_recovery(z, 7.0).expect("sample")
                );
            }
        }
    }

    #[test]
    fn tiny_locations_and_scales_do_not_overflow_or_erase_shocks() {
        for mean in [f64::from_bits(1), f64::MIN_POSITIVE, 0.01, 0.99] {
            let model = CorrelatedRecovery::new(mean, 0.5, 0.4).expect("model");
            assert!(model.expected_recovery().is_finite());
            for z in [-100.0, 0.0, 100.0] {
                assert!((0.0..=1.0).contains(&model.conditional_recovery(z).expect("mean")));
            }
            assert_eq!(model.sample_recovery(0.0, 0.0).expect("sample"), mean);
        }
        let model = CorrelatedRecovery::new(f64::from_bits(1), 0.5, 1.0).expect("model");
        let tiny = f64::from_bits(1);
        let actual = model.sample_recovery(tiny, 0.0).expect("sample");
        assert!(actual >= tiny && actual.is_finite());
    }

    #[test]
    fn scaled_affine_shock_preserves_finite_log_odds() {
        // The affine shock overflows binary64, but scaling by 2^-1022
        // yields ±5.6 within roundoff. Decimal sigmoid values at 70 digits.
        let model = CorrelatedRecovery::new(0.5, f64::MIN_POSITIVE, 0.6).unwrap();
        for (z, expected) in [
            (f64::MAX, 0.996315760100564),
            (-f64::MAX, 0.0036842398994359878),
        ] {
            let actual = model.sample_recovery(z, z).unwrap();
            assert!((actual - expected).abs() < 1.0e-15);
        }
        let steep = CorrelatedRecovery::new(0.5, f64::MAX, 1.0).unwrap();
        assert_eq!(steep.sample_recovery(0.0, f64::MAX).unwrap(), 0.5);
        assert_eq!(steep.sample_recovery(-2.0, f64::MAX).unwrap(), 0.0);
        assert_eq!(steep.sample_recovery(2.0, -f64::MAX).unwrap(), 1.0);
    }

    #[test]
    fn nonfinite_factors_are_errors_for_every_model() {
        for model in [
            RecoverySpec::constant(0.4)
                .expect("spec")
                .build()
                .expect("model"),
            RecoverySpec::logistic_normal(0.4, 0.25, 0.4)
                .expect("spec")
                .build()
                .expect("model"),
        ] {
            for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                assert!(model.conditional_recovery(bad).is_err());
                assert!(model.conditional_lgd(bad).is_err());
                assert!(model.sample_recovery(bad, 0.0).is_err());
                assert!(model.sample_recovery(0.0, bad).is_err());
            }
        }
    }

    use crate::correlation::RecoverySpec;
}
