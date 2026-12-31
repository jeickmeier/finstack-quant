//! CDS option hedge ratio for spread and clean-price strikes.

use crate::cds::CreditDefaultSwap;
use crate::cds_option::pricer::{ensure_valuation_not_after_expiry, synthetic_underlying_cds};
use crate::cds_option::spread_quadrature::{Exercise, ForwardCdsContext};
use crate::cds_option::{CdsOption, estimate::Estimate};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};

use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::require_hazard_replay;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
    provider_missing,
};
use std::sync::Arc;

pub(crate) struct DeltaCalculator;

impl MetricCalculator for DeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let estimate = delta_with_provider(
            context.instrument_as()?,
            &context.curves,
            context.as_of,
            context.get_recalibration_provider().as_deref(),
            bump_config::resolve(context)?.credit_spread_bump_bp,
        )?;
        Ok(estimate.publish(
            context,
            &finstack_quant_valuations_core::metrics::MetricId::Delta,
        ))
    }
}

pub(in crate::cds_option) fn delta_with_provider(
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
    if option.is_cdx_market() {
        let Some(ctx) = crate::cds_option::pricer::live_context(option, curves, as_of)? else {
            return Ok(Estimate::default());
        };
        return cash_delta(&ctx, 0.0);
    }
    let Some(hedge) = ForwardHedge::prepare(option, curves, as_of, provider, bump_bp)? else {
        return Ok(Estimate::default());
    };
    hedge.delta()
}

/// Differentiate the option PV with respect to the discounted loss-adjusted
/// forward cash. Both are per original notional. A step of one part per
/// million of the live notional keeps the spread resolution factor invariant.
pub(super) fn cash_delta(ctx: &ForwardCdsContext, shift_pv: f64) -> Result<Estimate> {
    let step = 1e-6 * ctx.scale;
    let high = shift_pv + step;
    let low = shift_pv - step;
    if !step.is_finite() || high <= shift_pv || low >= shift_pv {
        return Err(finstack_quant_core::Error::Validation(
            "CDX cash delta bump is lost to rounding".into(),
        ));
    }
    ctx.price_with_forward_shift(high)?
        .difference(ctx.price_with_forward_shift(low)?, 2.0 * step)
}

/// One fixed volatility, strike and source of par quotes for all credit
/// scenarios. Every shock starts from the original calibration recipe.
pub(super) struct ForwardHedge<'a> {
    option: &'a CdsOption,
    provider: &'a dyn RecalibrationProvider,
    market: Arc<MarketContext>,
    discount: Arc<DiscountCurve>,
    hazard: Arc<HazardCurve>,
    cds: CreditDefaultSwap,
    as_of: Date,
    exercise: Exercise,
    schedule: Arc<crate::cds::IsdaCdsSchedule>,
    bump_bp: f64,
}

impl<'a> ForwardHedge<'a> {
    pub(super) fn prepare(
        option: &'a CdsOption,
        curves: &MarketContext,
        as_of: Date,
        provider: Option<&'a dyn RecalibrationProvider>,
        bump_bp: f64,
    ) -> Result<Option<Self>> {
        if option.outcome.is_some() {
            return Ok(None);
        }
        ensure_valuation_not_after_expiry(option, as_of)?;
        if as_of == option.expiry || option.depleted() {
            return Ok(None);
        }
        let provider = provider.ok_or_else(|| provider_missing("cds_option_quote_risk"))?;
        let hazard = curves.get_hazard(&option.credit_curve_id)?;
        require_hazard_replay(&hazard, "CDS option forward hedge")?;
        if !bump_bp.is_finite() || bump_bp <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS option credit spread bump must be finite and positive in bp, got {bump_bp}"
            )));
        }
        let cds = synthetic_underlying_cds(option, as_of)?;
        let discount = curves.get_discount(&option.discount_curve_id)?;
        let schedule = Arc::new(crate::cds_option::spread_quadrature::prepare(
            option, &cds, &discount, as_of,
        )?);
        let exercise = Exercise::for_risk(option, &cds, curves, as_of)?;
        Ok(Some(Self {
            option,
            provider,
            market: Arc::new(curves.clone()),
            discount,
            hazard,
            cds,
            as_of,
            exercise,
            schedule,
            bump_bp,
        }))
    }

    fn replay(&self, action: HazardRecalibrationAction) -> Result<ForwardCdsContext> {
        let bumped = self
            .provider
            .rebuild_hazard_curve(&HazardRecalibrationRequest {
                hazard: Arc::clone(&self.hazard),
                source_market: Arc::clone(&self.market),
                target_market: Arc::clone(&self.market),
                discount_curve_id: self.option.discount_curve_id.clone(),
                doc_clause: Some(crate::cds::metrics::market_doc_clause(&self.cds)),
                cds_valuation_convention: Some(self.cds.valuation_convention),
                deal_quote_override: None,
                action,
            })?;
        ForwardCdsContext::with_shared_schedule(
            self.option,
            &self.discount,
            &bumped,
            Arc::clone(&self.schedule),
            self.as_of,
            self.exercise,
        )
    }

    /// Both sides use the same equivalent par quotes, including when the
    /// source curve was calibrated to a strip of clean upfronts.
    pub(super) fn upward_cs01(&self) -> Result<Estimate> {
        let base = self.replay(HazardRecalibrationAction::SpreadRiskCenterReplay)?;
        let up = self.replay(HazardRecalibrationAction::SpreadBump(
            QuoteBump::ParallelBp(self.bump_bp),
        ))?;
        up.estimate()?
            .difference(base.estimate()?, self.bump_bp)?
            .scale(self.option.notional.amount())
    }

    /// Price the option and the protection buyer's clean delivered residual
    /// under one quote shock. Both values are per original notional so the
    /// common notional cancels from the hedge ratio. Only the option includes
    /// strike, confirmed losses and front-end protection.
    fn endpoint(&self, shift_bp: f64) -> Result<(Estimate, Estimate)> {
        let context = self.replay(HazardRecalibrationAction::SpreadBump(
            QuoteBump::ParallelBp(shift_bp),
        ))?;
        Ok((context.estimate()?, context.clean_hedge()?))
    }

    /// Matched central CS01 ratio on the original par-quote strip.
    pub(super) fn delta(&self) -> Result<Estimate> {
        let (option_up, forward_up) = self.endpoint(self.bump_bp)?;
        let (option_down, forward_down) = self.endpoint(-self.bump_bp)?;
        option_up
            .difference(option_down, 1.0)?
            .hedge(forward_up.difference(forward_down, 1.0)?)
    }

    /// Currency per squared decimal spread. Each quote shift starts from
    /// the same market, including the equivalent par centre for upfronts.
    pub(super) fn spread_gamma(&self) -> Result<Estimate> {
        let step = self.bump_bp / finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
        let width = step * step;
        if !width.is_finite() || width <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "unrepresentable CDS option spread gamma step".into(),
            ));
        }
        let amount = self.option.notional.amount();
        let center = self
            .replay(HazardRecalibrationAction::SpreadRiskCenterReplay)?
            .estimate()?
            .scale(amount)?;
        let price = |shift| {
            self.replay(HazardRecalibrationAction::SpreadBump(
                QuoteBump::ParallelBp(shift),
            ))?
            .estimate()?
            .scale(amount)
        };
        let high = price(self.bump_bp)?.difference(center, 1.0)?;
        let low = center.difference(price(-self.bump_bp)?, 1.0)?;
        high.difference(low, width)
    }
}
