//! Stochastic prepayment trait definition.
//!
//! The [`StochasticPrepayment`] trait provides a common interface for all
//! prepayment models that incorporate systematic risk factors.

/// State belonging to one simulated prepayment path.
///
/// Initialize through [`StochasticPrepayment::initial_state`] at the pool's
/// current seasoning, then retain the same state across monthly calls to
/// [`StochasticPrepayment::sample_smm`]. The default starts in the low regime
/// at origination; models without regimes leave this state unchanged.
#[derive(Debug, Clone, Default)]
pub struct PrepaymentState {
    pub(super) high_regime: bool,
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
    /// Initialize a path's latent state before its first simulated month.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Completed months since origination, before the first
    ///   simulated month. Regime models start low at origination and sample
    ///   the distribution after this many monthly transitions.
    /// * `uniform` - Independent uniform draw in `[0, 1)` used to select the
    ///   initial latent state; models without regimes ignore this draw.
    fn initial_state(&self, seasoning: u32, uniform: f64) -> PrepaymentState {
        let _ = (seasoning, uniform);
        PrepaymentState::default()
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
    ///   shock in the first entry; an empty slice supplies a zero shock.
    /// * `market_rate` - Current annual mortgage refinancing rate as a decimal.
    /// * `burnout` - Remaining prepayment propensity in `[0, 1]`, where one
    ///   means no burnout.
    /// * `state` - This path's persistent state, initialized at the preceding
    ///   seasoning and updated to the current month's regime.
    /// * `uniform` - Fresh independent uniform draw in `[0, 1)` for this
    ///   month's latent transition, independent of systematic factors.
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
        uniform: f64,
    ) -> finstack_quant_core::Result<f64> {
        let _ = (state, uniform);
        self.conditional_smm(seasoning, factors, market_rate, burnout)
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
    /// * `factors` - Systematic factor values `[prepay_factor, ...]`; an empty
    ///   slice supplies a zero prepayment shock.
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
    fn expected_smm(&self, seasoning: u32) -> finstack_quant_core::Result<f64>;

    /// Factor loading for correlation calculation.
    ///
    /// The factor loading β determines how sensitive prepayment is
    /// to the systematic factor:
    /// ```text
    /// CPR(Z) ≈ base_cpr × exp(β × Z × σ)
    /// ```
    fn factor_loading(&self) -> f64;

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
    fn update_burnout(&self, current_burnout: f64, realized_smm: f64, expected_smm: f64) -> f64 {
        let _ = (realized_smm, expected_smm);
        current_burnout.clamp(0.0, 1.0)
    }
}
