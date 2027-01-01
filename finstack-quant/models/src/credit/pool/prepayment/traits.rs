//! Stochastic prepayment trait definition.
//!
//! The [`StochasticPrepayment`] trait provides a common interface for all
//! prepayment models that incorporate systematic risk factors.

use super::super::{MonthlyControls, MonthlyEstimate};
/// State belonging to one simulated prepayment path.
///
/// Initialize through [`StochasticPrepayment::initial_state`] at the pool's
/// current seasoning, then retain the same state across monthly calls to
/// [`StochasticPrepayment::sample_smm`]. The default starts in the low regime
/// at origination; models without regimes leave this state unchanged.
#[derive(Debug, Clone, Default)]
pub struct PrepaymentState {
    pub(super) high_regime: bool,
    pub(super) completed_months: u32,
}

/// Stochastic prepayment model interface.
///
/// Implementations provide conditional prepayment rates given:
/// - Loan seasoning (months since origination)
/// - Systematic factor realizations
/// - Market conditions (interest rates)
/// - AssetPool burnout state
///
/// # Mathematical Framework
///
/// General form:
/// ```text
/// SMM(t, Z) = f(base_smm, Z, market_rate, burnout)
/// ```
///
/// where:
/// - Z is the systematic factor realization
/// - market_rate is the current mortgage rate
/// - burnout captures historical prepayment exhaustion
pub trait StochasticPrepayment: Send + Sync + std::fmt::Debug {
    /// Whether a uniform is needed for initialization at the supplied age.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Number of completed model months before the first path step.
    fn needs_initial_draw(&self, seasoning: u32) -> bool {
        let _ = seasoning;
        false
    }

    /// Whether the next transition has two possible destinations.
    ///
    /// # Arguments
    ///
    /// * `state` - Known state immediately preceding the next applied month.
    fn needs_transition_draw(&self, state: &PrepaymentState) -> bool {
        let _ = state;
        false
    }

    /// Initialize a path's latent state before its first simulated month.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Completed months since origination, before the first
    ///   simulated month. Regime models start low at origination and sample
    ///   the distribution after this many monthly transitions.
    /// * `draw` - Independent uniform in [0, 1), requested once only for uncertain age-only initialization.
    fn initial_state(
        &self,
        seasoning: u32,
        draw: Option<f64>,
    ) -> finstack_quant_core::Result<PrepaymentState> {
        if draw.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "non-regime prepayment takes no uniform".into(),
            ));
        }
        Ok(PrepaymentState {
            high_regime: false,
            completed_months: seasoning,
        })
    }

    /// Advance one month and sample its SMM while retaining path state.
    ///
    /// Models without a latent regime use their factor-conditional rate.
    /// Regime models first transition from the prior month's state, then
    /// compute SMM from the resulting state's annual CPR.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Months since origination at the end of this simulated
    ///   month; advance sequentially by one month after initialization.
    /// * `factors` - Current systematic factor values, with the prepayment
    ///   shock in the first entry; exactly one finite shock is required.
    /// * `market_rate` - Current annual mortgage refinancing rate as a decimal.
    /// * `burnout` - Remaining prepayment propensity in `[0, 1]`, where one
    ///   means no burnout.
    /// * `state` - This path's persistent state, initialized at the preceding
    ///   seasoning and updated to the current month's regime.
    /// * `draw` - Independent uniform in [0, 1), requested once only for a stochastic regime transition.
    ///
    /// # Errors
    ///
    /// Returns a validation error if this month's base curve or rate
    /// conversion fails. The latent regime advances only on success.
    fn sample_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        market_rate: f64,
        burnout: f64,
        state: &mut PrepaymentState,
        draw: Option<f64>,
    ) -> finstack_quant_core::Result<f64> {
        if draw.is_some() {
            return Err(finstack_quant_core::Error::Validation(
                "non-regime prepayment takes no uniform".into(),
            ));
        }
        if state.completed_months.checked_add(1) != Some(seasoning) {
            return Err(finstack_quant_core::Error::Validation(
                "prepayment requires the next applied month".into(),
            ));
        }
        let rate = self.conditional_smm(seasoning, factors, market_rate, burnout)?;
        state.completed_months = seasoning;
        Ok(rate)
    }

    /// Conditional SMM given factor realizations.
    ///
    /// Averages over latent regimes. Use [`Self::sample_smm`] for a simulated
    /// path that must preserve regime persistence.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Months since origination; regime probabilities start
    ///   in the low state at month zero.
    /// * `factors` - Systematic factor values `[prepay_factor, ...]`; exactly one
    ///   finite shock is required.
    /// * `market_rate` - Annual mortgage refinancing rate as a decimal.
    /// * `burnout` - Burnout factor in `[0, 1]`, where one means no burnout.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid curve month or an undefined
    /// rate conversion. Factor-correlated curves start at month one.
    fn conditional_smm(
        &self,
        seasoning: u32,
        factors: &[f64],
        market_rate: f64,
        burnout: f64,
    ) -> finstack_quant_core::Result<f64>;

    /// Expected (unconditional) SMM at given seasoning.
    ///
    /// This is E[SMM(t)] integrated over the factor distribution.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Months since origination at which to average monthly
    ///   prepayment, including the latent regime distribution where present.
    /// * `controls` - Checked normal quadrature limits for the monthly rate.
    ///   Required for nonzero stochastic rates. Refinancing uses the
    ///   at-the-money baseline with unit remaining propensity.
    fn expected_smm(
        &self,
        seasoning: u32,
        controls: Option<MonthlyControls>,
    ) -> finstack_quant_core::Result<MonthlyEstimate>;

    /// Next-month SMM averaged over transitions from a known regime.
    ///
    /// # Arguments
    ///
    /// * `prior` - Carried state at the preceding completed model month.
    /// * `factor` - Fixed standardized common shock, or None for the independent standard-normal reference.
    /// * `controls` - Integration limits for the normal reference only, shared across both regimes.
    fn expected_next_smm(
        &self,
        prior: &PrepaymentState,
        factor: Option<f64>,
        controls: Option<MonthlyControls>,
    ) -> finstack_quant_core::Result<MonthlyEstimate> {
        let _ = (prior, factor, controls);
        Err(finstack_quant_core::Error::Validation(
            "a known-regime expectation requires a regime model".into(),
        ))
    }

    /// Average monthly prepayment under a fixed refinancing state.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - One-based applied month after origination.
    /// * `market_rate` - Finite annual decimal refinancing rate.
    /// * `burnout` - Remaining prepayment propensity in `[0, 1]`.
    /// * `controls` - Explicit quadrature limits for a nonzero stochastic base.
    fn expected_refinancing_smm(
        &self,
        seasoning: u32,
        market_rate: f64,
        burnout: f64,
        controls: Option<MonthlyControls>,
    ) -> finstack_quant_core::Result<MonthlyEstimate> {
        let _ = (seasoning, market_rate, burnout, controls);
        Err(finstack_quant_core::Error::Validation(
            "refinancing state requires a refinancing model".into(),
        ))
    }

    /// Whether the model incorporates burnout.
    fn has_burnout(&self) -> bool {
        false
    }

    /// Update the remaining propensity to prepay after one month.
    ///
    /// Models without burnout retain the current propensity within `[0, 1]`.
    ///
    /// # Arguments
    ///
    /// * `current_burnout` - Fraction of the original propensity still available.
    /// * `realized_smm` - Observed monthly prepayment rate as a decimal, used
    ///   by models that track burnout.
    /// * `expected_smm` - Unconditional monthly prepayment rate as a decimal,
    ///   used as the reference speed by models that track burnout.
    fn update_burnout(
        &self,
        current_burnout: f64,
        realized_smm: f64,
        expected_smm: f64,
    ) -> finstack_quant_core::Result<f64> {
        use finstack_quant_core::validation::validate_f64_unit_interval;
        validate_f64_unit_interval(current_burnout, "current_burnout")?;
        validate_f64_unit_interval(realized_smm, "realized_smm")?;
        validate_f64_unit_interval(expected_smm, "expected_smm")?;
        Ok(current_burnout)
    }
}
