//! Regime-switching prepayment model.

use super::super::{capped_annual_to_monthly, expected_shocked_smm};
use super::traits::{PrepaymentState, StochasticPrepayment};

/// Two-state Markov prepayment model with factor-shocked CPR.
#[derive(Debug, Clone)]
pub(crate) struct RegimeSwitchingPrepay {
    low_cpr: f64,
    high_cpr: f64,
    transition_up: f64,
    transition_down: f64,
    factor_loading: f64,
    cpr_volatility: f64,
}

impl RegimeSwitchingPrepay {
    /// Create a regime-switching prepayment model.
    pub(crate) fn new(
        low_cpr: f64,
        high_cpr: f64,
        transition_up: f64,
        transition_down: f64,
        factor_loading: f64,
        cpr_volatility: f64,
    ) -> Self {
        Self {
            low_cpr: low_cpr.clamp(0.0, 1.0),
            high_cpr: high_cpr.clamp(0.0, 1.0),
            transition_up: transition_up.clamp(0.0, 1.0),
            transition_down: transition_down.clamp(0.0, 1.0),
            factor_loading: factor_loading.clamp(-1.0, 1.0),
            cpr_volatility: cpr_volatility.clamp(0.0, 1.0),
        }
    }

    fn high_regime_probability(&self, seasoning: u32) -> f64 {
        let up = self.transition_up;
        let down = self.transition_down;
        let total = up + down;
        if total == 0.0 {
            return 0.0;
        }

        let stationary_high = up / total;
        if total <= 1.0 {
            // Keep rare transitions accurate even when 1 - total rounds to 1.
            let transition_mass = if seasoning == 0 {
                0.0
            } else {
                -(f64::from(seasoning) * (-total).ln_1p()).exp_m1()
            };
            return (stationary_high * transition_mass).clamp(0.0, 1.0);
        }
        let persistence = (1.0 - total).clamp(-1.0, 1.0);
        let power = persistence.abs().powf(f64::from(seasoning));
        let signed_power = if persistence < 0.0 && seasoning % 2 == 1 {
            -power
        } else {
            power
        };
        (stationary_high * (1.0 - signed_power)).clamp(0.0, 1.0)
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
        if cpr == 0.0 || burnout == 0.0 {
            return Ok(0.0);
        }
        let z = factors.first().copied().unwrap_or(0.0);
        let shock = (self.factor_loading * z * self.cpr_volatility).exp();
        capped_annual_to_monthly(cpr * shock * burnout)
    }
}

impl StochasticPrepayment for RegimeSwitchingPrepay {
    fn initial_state(&self, seasoning: u32, uniform: f64) -> PrepaymentState {
        PrepaymentState {
            high_regime: uniform < self.high_regime_probability(seasoning),
        }
    }

    fn sample_smm(
        &self,
        _seasoning: u32,
        factors: &[f64],
        _market_rate: f64,
        burnout: f64,
        state: &mut PrepaymentState,
        uniform: f64,
    ) -> finstack_quant_core::Result<f64> {
        let high_regime = if state.high_regime {
            uniform >= self.transition_down
        } else {
            uniform < self.transition_up
        };
        let smm = self.state_smm(high_regime, factors, burnout)?;
        state.high_regime = high_regime;
        Ok(smm)
    }

    fn conditional_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        _market_rate: f64,
        burnout: f64,
    ) -> finstack_quant_core::Result<f64> {
        let high_prob = self.high_regime_probability(seasoning);
        Ok((1.0 - high_prob) * self.state_smm(false, factors, burnout)?
            + high_prob * self.state_smm(true, factors, burnout)?)
    }

    fn expected_smm(&self, seasoning: u32) -> finstack_quant_core::Result<f64> {
        let high_prob = self.high_regime_probability(seasoning);
        let volatility = self.factor_loading * self.cpr_volatility;
        Ok(
            (1.0 - high_prob) * expected_shocked_smm(self.low_cpr, volatility)?
                + high_prob * expected_shocked_smm(self.high_cpr, volatility)?,
        )
    }

    fn factor_loading(&self) -> f64 {
        self.factor_loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_smm_averages_monthly_rates_instead_of_annual_cpr() {
        let model = RegimeSwitchingPrepay::new(0.04, 0.80, 0.5, 0.5, 0.4, 0.0);
        let expected = 0.06445539048887487;
        assert!((model.expected_smm(1).unwrap() - expected).abs() < 1e-14);
        assert!((model.conditional_smm(1, &[0.0], 0.05, 1.0).unwrap() - expected).abs() < 1e-14);
        assert_eq!(model.expected_smm(0).unwrap(), 0.0033960531989175877);
    }

    #[test]
    fn expected_smm_integrates_factor_shocks_within_each_regime() {
        let model = RegimeSwitchingPrepay::new(0.04, 0.80, 0.3, 0.1, 0.8, 0.5);
        // Offline transition matrix power and clipped-rate integrals using
        // 128 Gauss-Legendre points per regime with the cap cusp removed.
        assert!((model.high_regime_probability(12) - 0.7483674132479999).abs() < 1e-14);
        assert!(
            (model.conditional_smm(12, &[0.0], 0.05, 1.0).unwrap() - 0.09478568980356254).abs()
                < 1e-14
        );
        assert!((model.expected_smm(12).unwrap() - 0.27505100802291055).abs() < 1e-10);
    }

    #[test]
    fn failed_rate_conversion_leaves_the_regime_unchanged() {
        let model = RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.4, 0.2);
        let mut state = model.initial_state(0, 0.5);
        // A draw of 0.2 would transition from low to high.
        assert!(
            model
                .sample_smm(1, &[f64::NAN], 0.05, 1.0, &mut state, 0.2)
                .is_err()
        );
        assert!(!state.high_regime);
        let rate = model
            .sample_smm(1, &[0.0], 0.05, 1.0, &mut state, 0.2)
            .unwrap();
        assert!(state.high_regime);
        assert_eq!(rate, 0.12551472777883216);
    }

    #[test]
    fn sampled_path_retains_regime_between_months_even_without_factor_volatility() {
        let model = RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.4, 0.0);
        let mut state = model.initial_state(0, 0.0);
        let low = 0.0033960531989175877;
        let high = 0.12551472777883216;
        let sample = |month, state: &mut PrepaymentState, u| {
            model
                .sample_smm(month, &[0.0], 0.05, 1.0, state, u)
                .unwrap()
        };
        assert_eq!(sample(1, &mut state, 0.8), low);
        assert_eq!(sample(2, &mut state, 0.2), high);
        // The same draw stays high, whereas a new low-state path stays low.
        assert_eq!(sample(3, &mut state, 0.8), high);
        assert_eq!(sample(4, &mut state, 0.05), low);
        let mut fresh_path = model.initial_state(0, 0.0);
        assert_eq!(sample(1, &mut fresh_path, 0.8), low);
    }

    #[test]
    fn seasoned_initialization_and_first_transition_match_markov_probabilities() {
        let model = RegimeSwitchingPrepay::new(0.04, 0.80, 0.25, 0.10, 0.0, 0.0);
        // Explicit uniforms bracket both transition boundaries and the
        // seven-month initial probability (independent matrix powers).
        assert!((model.high_regime_probability(7) - 0.6792698007812501).abs() < 1e-14);
        assert!((model.high_regime_probability(8) - 0.6915253705078127).abs() < 1e-14);
        assert!((model.expected_smm(8).unwrap() - 0.08784421488371602).abs() < 1e-14);
        for (u, initial, v, next, expected) in [
            (0.6792698, true, 0.099999, false, 0.0033960531989175877),
            (0.6792698, true, 0.10, true, 0.12551472777883216),
            (0.6792699, false, 0.249999, true, 0.12551472777883216),
            (0.6792699, false, 0.25, false, 0.0033960531989175877),
        ] {
            let mut state = model.initial_state(7, u);
            assert_eq!(state.high_regime, initial);
            let actual = model
                .sample_smm(8, &[0.0], 0.05, 1.0, &mut state, v)
                .unwrap();
            assert_eq!(state.high_regime, next);
            assert_eq!(actual, expected);
        }
    }
}
