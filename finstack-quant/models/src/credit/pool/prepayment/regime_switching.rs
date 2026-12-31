//! Regime-switching prepayment model.

use super::super::expected_shocked_smm;
use super::super::{MonthlyControls, MonthlyEstimate};
use super::spec::RegimeInitialization;
use super::traits::{PrepaymentState, StochasticPrepayment};
use finstack_quant_core::{Error, Result};

/// Two-state Markov prepayment model with factor-shocked CPR.
#[derive(Debug, Clone)]
pub(crate) struct RegimeSwitchingPrepay {
    low_cpr: f64,
    high_cpr: f64,
    transition_up: f64,
    transition_down: f64,
    log_loading: f64,
    initialization: RegimeInitialization,
}
impl RegimeSwitchingPrepay {
    pub(crate) fn new(
        low_cpr: f64,
        high_cpr: f64,
        transition_up: f64,
        transition_down: f64,
        log_loading: f64,
        initialization: RegimeInitialization,
    ) -> Self {
        Self {
            low_cpr,
            high_cpr,
            transition_up,
            transition_down,
            log_loading,
            initialization,
        }
    }

    fn age_weights(&self, months: u32) -> (f64, f64) {
        let (u, d) = (self.transition_up, self.transition_down);
        if months == 0 || u == 0.0 {
            return (1.0, 0.0);
        }
        if months == 1 {
            return (1.0 - u, u);
        }
        let total = u + d;
        let n = f64::from(months);
        let (low, high) = if total <= 1.0 {
            // Near 1, subtract the larger probability first to retain a tiny eigenvalue.
            let eigen = (1.0 - u.max(d)) - u.min(d);
            let log_power = if total < 0.5 {
                n * (-total).ln_1p()
            } else {
                n * eigen.max(0.0).ln()
            };
            (
                d / total + (u / total) * log_power.exp(),
                (u / total) * -log_power.exp_m1(),
            )
        } else {
            // For odd n compute low as P(L_1) plus elapsed even-step switch mass.
            // This avoids subtracting nearly equal terms in an alternating chain.
            let stay = (1.0 - u) + (1.0 - d);
            if stay == 0.0 {
                return if months % 2 == 1 {
                    (0.0, 1.0)
                } else {
                    (1.0, 0.0)
                };
            }
            let log_abs = (-stay).ln_1p();
            let log_power = n * log_abs;
            if months % 2 == 1 {
                (
                    (1.0 - u) + (u / total) * (1.0 - stay) * -((n - 1.0) * log_abs).exp_m1(),
                    (u / total) * (1.0 + log_power.exp()),
                )
            } else {
                // Each two-step cycle adds u * stay to High from Low.
                // Sum that geometric series directly so a rounded total
                // of 2 cannot discard a rare stay in either regime.
                let cycles = log_power.exp_m1() / (2.0 * log_abs).exp_m1();
                (d / total + (u / total) * log_power.exp(), u * stay * cycles)
            }
        };
        if low < high {
            (low, 1.0 - low)
        } else {
            (1.0 - high, high)
        }
    }

    fn switch_probability(&self, state: &PrepaymentState) -> f64 {
        if state.high_regime {
            self.transition_down
        } else {
            self.transition_up
        }
    }

    fn weighted_rate(
        &self,
        weights: (f64, f64),
        factor: Option<f64>,
        controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        let (p_low, p_high) = weights;
        let estimate = |cpr, controls| match factor {
            Some(z) => super::shocked_smm(cpr, self.log_loading, &[z]).map(MonthlyEstimate::exact),
            None => expected_shocked_smm(cpr, self.log_loading, controls),
        };
        if p_low == 0.0 {
            return estimate(self.high_cpr, controls);
        }
        if p_high == 0.0 {
            return estimate(self.low_cpr, controls);
        }
        let split = controls.map(|mut c| {
            if self.low_cpr > 0.0 && self.log_loading != 0.0 {
                c.tolerance *= 0.5;
            }
            c
        });
        let low = estimate(self.low_cpr, split)?;
        let high = estimate(
            self.high_cpr,
            split.map(|mut c| {
                c.max_evaluations -= low.evaluations;
                c
            }),
        )?;
        let mix = |a: f64, b: f64| {
            if a < b {
                p_high.mul_add(b - a, a)
            } else {
                p_low.mul_add(a - b, b)
            }
        };
        let rate = mix(low.rate, high.rate);
        let estimator = low.estimator + high.estimator;
        if !(0.0..=1.0).contains(&rate)
            || (rate == 0.0 && (low.rate > 0.0 || high.rate > 0.0))
            || controls.is_some_and(|c| estimator > c.tolerance)
        {
            return Err(Error::Computation("unresolved regime SMM mixture".into()));
        }
        Ok(MonthlyEstimate {
            rate,
            estimator,
            omitted_mass: mix(low.omitted_mass, high.omitted_mass),
            evaluations: low.evaluations + high.evaluations,
        })
    }

    fn state_smm(
        &self,
        high_regime: bool,
        factors: &[f64],
        burnout: f64,
    ) -> finstack_quant_core::Result<f64> {
        let cpr = if high_regime {
            self.high_cpr
        } else {
            self.low_cpr
        };
        if burnout.to_bits() != 1.0_f64.to_bits() {
            return Err(Error::Validation(
                "regime prepayment has no burnout state".into(),
            ));
        }
        super::shocked_smm(cpr, self.log_loading, factors)
    }
}

fn checked_draw(draw: Option<f64>) -> Result<f64> {
    let value = draw.ok_or_else(|| Error::Validation("missing regime uniform".into()))?;
    if !(0.0..1.0).contains(&value) {
        return Err(Error::Validation("regime draw must be in [0,1)".into()));
    }
    Ok(value)
}

impl StochasticPrepayment for RegimeSwitchingPrepay {
    fn needs_initial_draw(&self, seasoning: u32) -> bool {
        let (low, high) = self.age_weights(seasoning);
        self.initialization == RegimeInitialization::AgeOnly && low > 0.0 && high > 0.0
    }
    fn needs_transition_draw(&self, state: &PrepaymentState) -> bool {
        let p = self.switch_probability(state);
        p > 0.0 && p < 1.0
    }
    fn initial_state(&self, seasoning: u32, draw: Option<f64>) -> Result<PrepaymentState> {
        if draw.is_some() != self.needs_initial_draw(seasoning) {
            return Err(Error::Validation(
                "initial regime draw must be supplied only when uncertain".into(),
            ));
        }
        let high_regime = match self.initialization {
            RegimeInitialization::AgeOnly => {
                let (low, high) = self.age_weights(seasoning);
                if high == 0.0 {
                    false
                } else if low == 0.0 {
                    true
                } else if high <= low {
                    checked_draw(draw)? < high
                } else {
                    1.0 - checked_draw(draw)? > low
                }
            }
            RegimeInitialization::KnownLow => false,
            RegimeInitialization::KnownHigh if seasoning > 0 => true,
            RegimeInitialization::KnownHigh => {
                return Err(Error::Validation(
                    "the regime at origination must be Low".into(),
                ));
            }
        };
        Ok(PrepaymentState {
            high_regime,
            completed_months: seasoning,
        })
    }

    fn sample_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        _market_rate: f64,
        burnout: f64,
        state: &mut PrepaymentState,
        draw: Option<f64>,
    ) -> Result<f64> {
        if state.completed_months.checked_add(1) != Some(seasoning) {
            return Err(Error::Validation(
                "regime requires the next applied month".into(),
            ));
        }
        if !matches!(factors,[z] if z.is_finite()) || burnout.to_bits() != 1.0f64.to_bits() {
            return Err(Error::Validation(
                "regime requires one finite factor and no burnout".into(),
            ));
        }
        if draw.is_some() != self.needs_transition_draw(state) {
            return Err(Error::Validation(
                "transition draw must be supplied only for stochastic switches".into(),
            ));
        }
        let p = self.switch_probability(state);
        let switch = p.to_bits() == 1.0f64.to_bits() || (p != 0.0 && checked_draw(draw)? < p);
        let high_regime = state.high_regime != switch;
        let smm = self.state_smm(high_regime, factors, burnout)?;
        state.high_regime = high_regime;
        state.completed_months = seasoning;
        Ok(smm)
    }

    fn conditional_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        _market_rate: f64,
        burnout: f64,
    ) -> Result<f64> {
        let [z] = factors else {
            return Err(Error::Validation("one prepayment factor required".into()));
        };
        if seasoning == 0 || burnout.to_bits() != 1.0f64.to_bits() {
            return Err(Error::Validation(
                "regime requires positive applied age and no burnout".into(),
            ));
        }
        Ok(self
            .weighted_rate(self.age_weights(seasoning), Some(*z), None)?
            .rate)
    }

    fn expected_smm(
        &self,
        seasoning: u32,
        controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        self.weighted_rate(self.age_weights(seasoning), None, controls)
    }

    fn expected_next_smm(
        &self,
        prior: &PrepaymentState,
        factor: Option<f64>,
        controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        if prior.completed_months == u32::MAX || (factor.is_some() && controls.is_some()) {
            return Err(Error::Validation(
                "invalid next-month age or controls with fixed factor".into(),
            ));
        }
        let p = self.switch_probability(prior);
        let weights = if prior.high_regime {
            (p, 1.0 - p)
        } else {
            (1.0 - p, p)
        };
        self.weighted_rate(weights, factor, controls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_smm_averages_monthly_rates_instead_of_annual_cpr() {
        let model =
            RegimeSwitchingPrepay::new(0.04, 0.80, 0.5, 0.5, 0.0, RegimeInitialization::AgeOnly);
        let expected = 0.06445539048887487;
        assert!(
            (model
                .expected_smm(1, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate
                - expected)
                .abs()
                < 1e-14
        );
        assert!((model.conditional_smm(1, &[0.0], 0.05, 1.0).unwrap() - expected).abs() < 1e-14);
        assert_eq!(
            model
                .expected_smm(0, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate,
            0.0033960531989175877
        );
    }

    #[test]
    fn expected_smm_integrates_factor_shocks_within_each_regime() {
        let model =
            RegimeSwitchingPrepay::new(0.04, 0.80, 0.3, 0.1, 0.4, RegimeInitialization::AgeOnly);
        // Offline transition matrix power and clipped-rate integrals using
        // 128 Gauss-Legendre points per regime with the cap cusp removed.
        assert!((model.age_weights(12).1 - 0.7483674132479999).abs() < 1e-14);
        assert!(
            (model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap() - 0.09478568980356254).abs()
                < 1e-14
        );
        assert!(
            (model
                .expected_smm(12, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate
                - 0.27505100802291055)
                .abs()
                < 1e-10
        );
    }

    #[test]
    fn failed_rate_conversion_leaves_the_regime_unchanged() {
        let model =
            RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.08, RegimeInitialization::AgeOnly);
        let mut state = model.initial_state(0, None).expect("initial state");
        // A draw of 0.2 would transition from low to high.
        assert!(
            model
                .sample_smm(1, &[f64::NAN], 0.05, 1.0, &mut state, Some(0.2))
                .is_err()
        );
        assert!(!state.high_regime);
        let rate = model
            .sample_smm(1, &[0.0], 0.05, 1.0, &mut state, Some(0.2))
            .unwrap();
        assert!(state.high_regime);
        for skipped in [1, 3] {
            assert!(
                model
                    .sample_smm(skipped, &[0.0], 0.05, 1.0, &mut state, Some(0.5))
                    .is_err()
            );
        }
        assert_eq!(state.completed_months, 1);
        assert_eq!(rate, 0.12551472777883216);
    }

    #[test]
    fn sampled_path_retains_regime_between_months_even_without_factor_volatility() {
        let model =
            RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.0, RegimeInitialization::AgeOnly);
        let mut state = model.initial_state(0, None).expect("initial state");
        let low = 0.0033960531989175877;
        let high = 0.12551472777883216;
        let sample = |month, state: &mut PrepaymentState, u| {
            model
                .sample_smm(month, &[0.0], 0.05, 1.0, state, Some(u))
                .unwrap()
        };
        assert_eq!(sample(1, &mut state, 0.8), low);
        assert_eq!(sample(2, &mut state, 0.2), high);
        // The same draw stays high, whereas a new low-state path stays low.
        assert_eq!(sample(3, &mut state, 0.8), high);
        assert_eq!(sample(4, &mut state, 0.05), low);
        let mut fresh_path = model.initial_state(0, None).expect("initial state");
        assert_eq!(sample(1, &mut fresh_path, 0.8), low);
    }

    #[test]
    fn seasoned_initialization_and_first_transition_match_markov_probabilities() {
        let model =
            RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.0, RegimeInitialization::AgeOnly);
        // Explicit uniforms bracket both transition boundaries and the
        // seven-month initial probability (independent matrix powers).
        assert!((model.age_weights(7).1 - 0.6792698007812501).abs() < 1e-14);
        assert!((model.age_weights(8).1 - 0.6915253705078127).abs() < 1e-14);
        assert!(
            (model
                .expected_smm(8, Some(crate::credit::pool::smm::TEST_CONTROLS))
                .unwrap()
                .rate
                - 0.08784421488371602)
                .abs()
                < 1e-14
        );
        for (u, initial, v, next, expected) in [
            (0.6792698, true, 0.099999, false, 0.0033960531989175877),
            (0.6792698, true, 0.10, true, 0.12551472777883216),
            (0.6792699, false, 0.249999, true, 0.12551472777883216),
            (0.6792699, false, 0.25, false, 0.0033960531989175877),
        ] {
            let mut state = model.initial_state(7, Some(u)).expect("initial state");
            assert_eq!(state.high_regime, initial);
            let actual = model
                .sample_smm(8, &[0.0], 0.05, 1.0, &mut state, Some(v))
                .unwrap();
            assert_eq!(state.high_regime, next);
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn known_regime_one_step_is_distinct_from_origin_law() {
        // 85-digit Decimal twelfth-root complements mixed with transition
        // probabilities 0.25 after Low and 0.90 after High.
        for (init, expected) in [
            (RegimeInitialization::KnownLow, 0.03392572184389623),
            (RegimeInitialization::KnownHigh, 0.113_302_860_320_840_7),
        ] {
            let m = RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.0, init);
            let state = m.initial_state(7, None).unwrap();
            assert!(!m.needs_initial_draw(7));
            assert!(m.needs_transition_draw(&state));
            for factor in [None, Some(0.0)] {
                let e = m.expected_next_smm(&state, factor, None).unwrap();
                assert!((e.rate - expected).abs() < 1e-15);
                assert_eq!(e.evaluations, 0);
            }
        }
    }

    #[test]
    fn forced_alternation_consumes_no_uniform_and_preserves_rare_stay_mass() {
        let m = RegimeSwitchingPrepay::new(0.0, 1.0, 1.0, 1.0, 0.0, RegimeInitialization::AgeOnly);
        assert!(!m.needs_initial_draw(999));
        let mut state = m.initial_state(999, None).unwrap();
        assert!(!m.needs_transition_draw(&state));
        assert_eq!(
            m.sample_smm(1000, &[0.0], 0.0, 1.0, &mut state, None)
                .unwrap(),
            0.0
        );
        assert_eq!(
            m.sample_smm(1001, &[0.0], 0.0, 1.0, &mut state, None)
                .unwrap(),
            1.0
        );
        let m = RegimeSwitchingPrepay::new(
            0.0,
            1.0,
            1.0,
            0.9999999999999999,
            0.0,
            RegimeInitialization::AgeOnly,
        );
        // One mandatory up switch followed by a one-ulp chance of staying High.
        assert_eq!(
            m.expected_smm(2, None).unwrap().rate,
            1.1102230246251565e-16
        );
        let m =
            RegimeSwitchingPrepay::new(0.0, 1.0, 1e-20, 0.0, 0.0, RegimeInitialization::AgeOnly);
        assert!((m.expected_smm(12, None).unwrap().rate - 1.2e-19).abs() < 1e-34);
    }
}
