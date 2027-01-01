//! Unified pricing engine for revolving credit facilities.
//!
//! Provides a single pricer that handles both deterministic and stochastic modes:
//! - **Deterministic**: Prices using pre-defined draw/repay events
//! - **Stochastic**: Generates 3-factor MC paths and prices each path deterministically
//!
//! # Architecture
//!
//! Stochastic pricing is implemented as averaging many deterministic path pricings,
//! ensuring consistency between modes and enabling full path capture for distribution analysis.

use crate::revolving_credit::types::{DrawRepaySpec, RevolvingCredit};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricSeed};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::{ValuationDetails, ValuationResult};
use std::sync::Arc;

/// Reuse the draw cost estimated by the base valuation in the same metric request.
#[derive(Debug, Clone, Copy)]
pub(in crate::revolving_credit) struct DrawCost(pub f64);

impl MetricSeed for DrawCost {
    fn seed(&self, context: &mut MetricContext) {
        context.set_ext(*self);
    }
}

/// Default utilization–credit correlation for the auto-synthesized `McConfig`.
///
/// When a stochastic facility carries a hazard curve but no explicit
/// `mc_config`, the pricer synthesizes one with this moderate positive
/// correlation between the utilization and credit-spread factors. This is the
/// default adverse-selection ("run on the bank") assumption: as a borrower's
/// credit deteriorates, drawn exposure rises, so exposure-at-default exceeds
/// the unconditional expected drawn balance. Simulating utilization
/// independently of the credit state (the previous default) understates EAD
/// and overstates lender PV for risky borrowers.
///
/// The empirical EAD/LEQ literature consistently finds materially higher
/// drawdown as borrowers approach default:
///
/// - Asarnow, E., & Marker, J. (1995). "Historical Performance of the U.S.
///   Corporate Loan Market: 1988–1993." *Journal of Commercial Lending*,
///   77(7), 13–32 — loan-equivalent usage of revolving commitments rises
///   sharply with deteriorating ratings.
/// - Jiménez, G., Lopez, J. A., & Saurina, J. (2009). "Empirical Analysis of
///   Corporate Credit Lines." *Review of Financial Studies*, 22(12),
///   5069–5098 — defaulting firms draw down their credit lines materially
///   more than non-defaulting firms in the years leading up to default.
///
/// Override by supplying an explicit `McConfig` (any `util_credit_corr` or a
/// full `correlation_matrix`); pass `util_credit_corr: Some(0.0)` to disable
/// adverse selection entirely.
pub const DEFAULT_UTIL_CREDIT_CORR: f64 = 0.3;

/// Default fractional implied volatility for the auto-synthesized
/// market-anchored credit-spread process.
///
/// Utilization–credit dependence enters the model **only** through the factor
/// correlation of the Brownian shocks (see `finstack_quant_models::monte_carlo::process::credit_line`), so
/// [`DEFAULT_UTIL_CREDIT_CORR`] has a pricing effect only when the credit
/// factor genuinely diffuses. The previously synthesized `implied_vol = 1e-10`
/// froze the credit factor, which would leave a default correlation silently
/// inert. 30% is at the low end of typical single-name credit-spread implied
/// volatilities and keeps the mean-anchored CIR comfortably inside the Feller
/// region (2κθ > σ²) for the synthesized `kappa = 0.1`.
///
/// Override by supplying an explicit `McConfig` with a custom
/// `credit_spread_process` (e.g. `implied_vol` near zero for deterministic
/// credit).
pub const DEFAULT_CREDIT_SPREAD_IMPLIED_VOL: f64 = 0.3;
/// Unified pricer for revolving credit facilities.
///
/// Handles both deterministic and stochastic pricing using a single implementation.
/// Stochastic pricing generates paths and applies deterministic pricing to each path.
pub struct RevolvingCreditPricer {
    model: ModelKey,
}

impl RevolvingCreditPricer {
    /// A positive `leq` (or LC `leq`) is contingent exposure at default: with
    /// no default model it is silently inert, so a standalone valuation
    /// requires a hazard curve or a stochastic credit-spread process that
    /// actually moves. Inside a structured-credit pool the deal model supplies
    /// default probabilities, so this guard applies to the standalone pricer
    /// only.
    pub(crate) fn require_default_model_for_contingent_exposure(
        facility: &RevolvingCredit,
    ) -> Result<()> {
        use crate::revolving_credit::types::CreditSpreadProcessSpec;
        let contingent = facility.leq > 0.0 || facility.lc.as_ref().is_some_and(|lc| lc.leq > 0.0);
        if !contingent || facility.credit_curve_id.is_some() {
            return Ok(());
        }
        if let DrawRepaySpec::Stochastic(spec) = &facility.draw_repay_spec {
            let has_default_model =
                spec.mc_config
                    .as_ref()
                    .is_some_and(|config| match &config.credit_spread_process {
                        CreditSpreadProcessSpec::Cir { .. }
                        | CreditSpreadProcessSpec::MarketAnchored { .. } => true,
                        CreditSpreadProcessSpec::Constant(spread) => *spread > 0.0,
                    });
            if has_default_model {
                return Ok(());
            }
        }
        Err(finstack_quant_core::Error::Validation(format!(
            "RevolvingCredit {}: leq or lc.leq is positive but the facility has no default \
             model (no credit_curve_id and no stochastic credit-spread process); the draw at \
             default would be silently inert. Add a credit_curve_id or set leq to 0",
            facility.id
        )))
    }

    /// Create a pricer for the given registered model key.
    ///
    /// # Arguments
    ///
    /// * `model` - `Discounting` for deterministic facilities or
    ///   `MonteCarloThreeFactor` for stochastic utilization paths.
    pub fn new(model: ModelKey) -> Self {
        Self { model }
    }
    /// Main pricing entry point.
    ///
    /// Automatically dispatches to deterministic or stochastic pricing based on
    /// the facility's `draw_repay_spec`.
    ///
    /// # Arguments
    ///
    /// * `facility` - The revolving credit facility
    /// * `market` - Market context with curves
    /// * `as_of` - Valuation date
    ///
    /// # Returns
    ///
    /// Present value as `Money`
    pub(crate) fn price(
        facility: &RevolvingCredit,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        Self::require_default_model_for_contingent_exposure(facility)?;
        match &facility.draw_repay_spec {
            DrawRepaySpec::Deterministic(_) => Self::price_deterministic(facility, market, as_of),
            DrawRepaySpec::Stochastic(_) => {
                Ok(Self::price_monte_carlo(facility, market, as_of)?.pv.mean)
            }
        }
    }
}

impl Pricer for RevolvingCreditPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::RevolvingCredit, self.model)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        use finstack_quant_valuations_core::pricer::expect_inst;

        let facility: &RevolvingCredit = expect_inst(instrument, InstrumentType::RevolvingCredit)?;

        let ctx = PricingErrorContext::new()
            .instrument_id(facility.id.as_str())
            .instrument_type(InstrumentType::RevolvingCredit)
            .model(self.model);

        match self.model {
            ModelKey::Discounting if facility.is_deterministic() => {
                let pv = Self::price(facility, market, as_of)
                    .map_err(|e| PricingError::from_core(e, ctx))?;
                Ok(ValuationResult::stamped(facility.id.as_str(), as_of, pv))
            }
            ModelKey::Discounting => Err(PricingError::model_failure_with_context(
                format!(
                    "RevolvingCredit '{}' has stochastic draws and requires ModelKey::MonteCarloThreeFactor (cannot auto-run MC under ModelKey::Discounting)",
                    facility.id
                ),
                ctx,
            )),
            ModelKey::MonteCarloThreeFactor => {
                let details = facility
                    .validate()
                    .and_then(|()| Self::require_default_model_for_contingent_exposure(facility))
                    .and_then(|()| Self::price_monte_carlo(facility, market, as_of))
                    .map_err(|e| PricingError::from_core(e, ctx))?;
                let mut result =
                    ValuationResult::stamped(facility.id.as_str(), as_of, details.pv.mean);
                finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(
                    &mut result,
                    &details.pv,
                )?;
                Ok(result
                    .with_metric_seed(Arc::new(DrawCost(
                        details.draw_spread_attribution.mean.amount(),
                    )))
                    .with_details(ValuationDetails::RevolvingCredit(details)))
            }
            _ => Err(PricingError::model_failure_with_context(
                format!("Unsupported model for RevolvingCredit: {}", self.model),
                ctx,
            )),
        }
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let result = self.price_dyn(instrument, market, as_of)?;
        Ok((result.value.amount(), result.value.currency()))
    }
}

#[cfg(test)]
#[path = "tests/unified.rs"]
mod tests;
