//! Quote-space spread curvature and the separate CDX market delta change.

use super::delta::{ForwardHedge, cash_delta};
use crate::cds_option::pricer::synthetic_underlying_cds;
use crate::cds_option::spread_quadrature::forward::prepare;
use crate::cds_option::{CdsOption, estimate::Estimate};
use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::recalibration::RecalibrationProvider;

/// The quoted gamma interval is independent of the configured CS01 step.
const GAMMA_SPREAD_BUMP_BP: f64 = 5.0;

pub(crate) struct GammaCalculator;
pub(crate) struct SpreadGammaCalculator;

impl MetricCalculator for GammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option = context.instrument_as::<CdsOption>()?;
        if !option.is_cdx_market() {
            return Err(Error::Validation("CDS option gamma is a CDX market delta change. Use spread_gamma for par-quote curvature".into()));
        }
        let estimate = cdx_gamma(option, &context.curves, context.as_of)?;
        Ok(estimate.publish(
            context,
            &finstack_quant_valuations_core::metrics::MetricId::Gamma,
        ))
    }
}

impl MetricCalculator for SpreadGammaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let estimate = spread_gamma_with_provider(
            context.instrument_as()?,
            &context.curves,
            context.as_of,
            context.get_recalibration_provider().as_deref(),
            bump_config::resolve(context)?.credit_spread_bump_bp,
        )?;
        Ok(estimate.publish(
            context,
            &finstack_quant_valuations_core::metrics::MetricId::SpreadGamma,
        ))
    }
}

pub(in crate::cds_option) fn spread_gamma_with_provider(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: Date,
    provider: Option<&dyn RecalibrationProvider>,
    bump_bp: f64,
) -> Result<Estimate> {
    finstack_quant_core::validation::validate_f64_positive(
        bump_bp,
        "CDS option spread bump in bp",
    )?;
    let Some(hedge) = ForwardHedge::prepare(option, curves, as_of, provider, bump_bp)? else {
        return Ok(Estimate::default());
    };
    hedge.spread_gamma()
}

/// Reconstruct today's conventional spread from the clean spot CDS. A
/// conventional quote moves the flat-intensity conversion at the index
/// maturity, while the original term structure supplies the option forward.
fn cdx_gamma(option: &CdsOption, curves: &MarketContext, as_of: Date) -> Result<Estimate> {
    let Some(ctx) = crate::cds_option::pricer::live_context(option, curves, as_of)? else {
        return Ok(Estimate::default());
    };
    let discount = curves.get_discount(&option.discount_curve_id)?;
    let hazard = curves.get_hazard(&option.credit_curve_id)?;
    let spec = crate::cds::CreditDefaultSwap::market_conventions(
        option.underlying_convention,
        option.notional.currency(),
    )?;
    let calendar = calendar_by_id_strict(&spec.calendar_id)?;
    let settlement = crate::cds::IsdaCdsSchedule::spot_settlement(as_of, calendar)?;
    let mut spot = option.clone();
    spot.expiry = as_of;
    spot.exercise_settlement_date = Some(settlement);
    // A forward-only accrual start cannot price the spot index hedge.
    // In that case resolve the active coupon on the valuation date.
    if spot.underlying_start_date.is_none_or(|start| start > as_of) {
        spot.underlying_start_date = None;
        spot.protection_start_convention = crate::cds_option::ProtectionStartConvention::Spot;
    }
    let cds = synthetic_underlying_cds(&spot, as_of)?;
    let schedule = prepare(&spot, &cds, &discount, as_of)?;
    let legs = schedule.value(&hazard)?;
    let base = legs.protection - ctx.coupon * legs.annuity;
    let cash_move = |spread| {
        let bumped = schedule.fit(spread)?;
        Ok(bumped.protection - ctx.coupon * bumped.annuity - base)
    };
    let par = legs.protection / legs.annuity;
    let step = GAMMA_SPREAD_BUMP_BP / BASIS_POINTS_PER_UNIT;
    let quote = BrentSolver::new(1e-13, 100)?.solve(cash_move, par, 0.0, f64::MAX, step, 12)?;
    if quote < step {
        return Err(Error::Validation(format!(
            "CDX gamma requires a non-negative lower spot quote for the ±{GAMMA_SPREAD_BUMP_BP} bp move"
        )));
    }
    // Move the PV of the surviving index only. The contractual strike and
    // already realized losses remain fixed throughout both delta stencils.
    let scale = ctx.scale * discount.df_between_dates(as_of, settlement)?;
    let high = cash_delta(&ctx, scale * cash_move(quote + step)?)?;
    let low = cash_delta(&ctx, scale * cash_move(quote - step)?)?;
    high.difference(low, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cds_option::metrics::delta::delta_with_provider;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_models::types::OptionType;
    use rust_decimal::Decimal;
    use time::macros::date;

    const AS_OF: Date = date!(2025 - 03 - 27);

    fn market(hazard: f64) -> Result<MarketContext> {
        let disc = DiscountCurve::flat("USD-OIS", AS_OF, 0.04, DayCount::Act365F)?;
        let credit = HazardCurve::flat("CORP-HAZARD", AS_OF, hazard, 0.4, DayCount::Act365F)?;
        MarketContext::new().insert(disc)?.insert(credit)
    }

    fn index_option(factor: f64) -> Result<CdsOption> {
        let mut option = CdsOption::example()?;
        option.underlying_is_index = true;
        option.index_factor = factor;
        option.strike_index_factor = Some(factor);
        option.coupon_bp = Some(Decimal::from(100));
        option.exercise_settlement_date = Some(date!(2025 - 06 - 25));
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.45);
        Ok(option)
    }

    #[test]
    fn cash_hedges_are_factor_invariant_and_obey_payer_receiver_parity() -> Result<()> {
        let curves = market(0.016)?;
        let hedges = |option: &CdsOption| -> Result<(f64, f64)> {
            Ok((
                delta_with_provider(option, &curves, AS_OF, None, 1.0)?.value,
                cdx_gamma(option, &curves, AS_OF)?.value,
            ))
        };
        let (delta, gamma) = hedges(&index_option(1.0)?)?;
        assert!(delta > 0.0 && delta < 1.0 && gamma > 0.0);
        let mut receiver = index_option(0.70)?;
        receiver.option_type = OptionType::Put;
        let (receiver_delta, receiver_gamma) = hedges(&receiver)?;
        assert!((delta - receiver_delta - 1.0).abs() < 1e-6);
        assert!((gamma - receiver_gamma).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn market_gamma_rejects_a_negative_spot_shock_and_expires_without_curves() -> Result<()> {
        let option = index_option(1.0)?;
        let error =
            cdx_gamma(&option, &market(0.0002)?, AS_OF).expect_err("negative conventional quote");
        assert!(error.to_string().contains("lower spot quote"));
        assert_eq!(
            cdx_gamma(&option, &MarketContext::new(), option.expiry)?.value,
            0.0
        );
        Ok(())
    }
}
