//! CDS option hedge ratio for spread and clean-price strikes.

use crate::cds::CreditDefaultSwap;
use crate::cds_option::CdsOption;
use crate::cds_option::pricer::{ensure_valuation_not_after_expiry, synthetic_underlying_cds};
use crate::cds_option::spread_quadrature::{Exercise, ForwardCdsContext};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::math::ZERO_TOLERANCE;
use finstack_quant_core::validation::validate_f64_finite;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::require_hazard_replay;
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, central_diff_by_width,
};
use finstack_quant_valuations_core::recalibration::{
    HazardRecalibrationAction, HazardRecalibrationRequest, QuoteBump, RecalibrationProvider,
    provider_missing,
};
use std::sync::Arc;

pub(crate) struct DeltaCalculator;

impl MetricCalculator for DeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        delta_with_provider(
            context.instrument_as()?,
            &context.curves,
            context.as_of,
            context.get_recalibration_provider().as_deref(),
            bump_config::resolve(context)?.credit_spread_bump_bp,
        )
    }
}

pub(crate) fn delta_with_provider(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: Date,
    provider: Option<&dyn RecalibrationProvider>,
    bump_bp: f64,
) -> Result<f64> {
    if option.is_cdx_market() {
        let Some(ctx) = crate::cds_option::pricer::live_context(option, curves, as_of)? else {
            return Ok(0.0);
        };
        return cash_delta(&ctx, 0.0);
    }
    let Some(hedge) = ForwardHedge::prepare(option, curves, as_of, provider, bump_bp)? else {
        return Ok(0.0);
    };
    hedge.delta_at(0.0)
}

/// Differentiate the option PV with respect to the discounted loss-adjusted
/// forward cash. Both are per original notional. A step of one part per
/// million of the live notional keeps the spread resolution factor invariant.
pub(super) fn cash_delta(ctx: &ForwardCdsContext, shift_pv: f64) -> Result<f64> {
    let step = 1e-6 * ctx.scale;
    let delta = central_diff_by_width(
        ctx.price_with_forward_shift(shift_pv + step)?,
        ctx.price_with_forward_shift(shift_pv - step)?,
        2.0 * step,
    )?;
    validate_f64_finite(delta, "CDX option cash delta")?;
    Ok(delta)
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
        ensure_valuation_not_after_expiry(option, as_of)?;
        if as_of == option.expiry {
            return Ok(None);
        }
        let provider = provider.ok_or_else(|| provider_missing("cds_option_quote_risk"))?;
        let hazard = curves.get_hazard(&option.credit_curve_id)?;
        require_hazard_replay(&hazard, "CDS option forward hedge")?;
        if !bump_bp.is_finite() || bump_bp <= ZERO_TOLERANCE {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS option credit spread bump must exceed {ZERO_TOLERANCE} bp, got {bump_bp}"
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
    pub(super) fn upward_cs01(&self) -> Result<f64> {
        let base = self.replay(HazardRecalibrationAction::SpreadRiskCenterReplay)?;
        let up = self.replay(HazardRecalibrationAction::SpreadBump(
            QuoteBump::ParallelBp(self.bump_bp),
        ))?;
        let cs01 = self.option.notional.amount()
            * central_diff_by_width(up.price_per_n()?, base.price_per_n()?, self.bump_bp)?;
        validate_f64_finite(cs01, "CDX option upward CS01")?;
        Ok(cs01)
    }

    /// Price the option and the protection buyer's clean delivered residual
    /// under one quote shock. Both values are per original notional so the
    /// common notional cancels from the hedge ratio. Only the option includes
    /// strike, confirmed losses and front-end protection.
    fn endpoint(&self, shift_bp: f64) -> Result<(f64, f64)> {
        let context = self.replay(HazardRecalibrationAction::SpreadBump(
            QuoteBump::ParallelBp(shift_bp),
        ))?;
        Ok((context.price_per_n()?, context.clean_forward_pv_per_n()))
    }

    /// Matched central CS01 ratio at a parallel quote offset in basis points.
    pub(super) fn delta_at(&self, offset_bp: f64) -> Result<f64> {
        let (option_up, forward_up) = self.endpoint(offset_bp + self.bump_bp)?;
        let (option_down, forward_down) = self.endpoint(offset_bp - self.bump_bp)?;
        let delta = central_diff_by_width(option_up, option_down, forward_up - forward_down)?;
        validate_f64_finite(delta, "CDS option clean forward hedge ratio")?;
        Ok(delta)
    }
}
