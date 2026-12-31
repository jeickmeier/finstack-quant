//! Metric registration and calculators.

use crate::cds_option::pricer;
use crate::cds_option::types::MAX_IMPLIED_VOL;
use crate::cds_option::{CdsOption, estimate::Estimate};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::validation::validate_f64_positive;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::theta::{
    GenericThetaAny, theta_period,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, MetricRegistry, VOL_POINTS_PER_ABSOLUTE_VOL,
};

/// Per-deal CS01 conventions for `CdsOption`.
///
/// Supply conventions to the shared quote replay. The CDS
/// option does not carry its own doc clause / valuation convention; CS01 is a
/// quote-spread risk measured against the *synthetic underlying CDS*, so the
/// conventions are read off `synthetic_underlying_cds`.
///
/// `cs01_precheck` short-circuits CS01 to `0.0` once the option has expired
/// (no spread risk remains). Before expiry, standard CS01 requires a lossless
/// hazard calibration recipe and measures a par-spread bump with hazard
/// re-bootstrap. Directly specified hazard curves are rejected rather than
/// silently interpreted as quote-spread risk.
///
impl crate::cs01::CdsCs01Conventions for crate::cds_option::CdsOption {
    fn cs01_bootstrap_convention(
        &self,
        as_of: finstack_quant_core::dates::Date,
    ) -> finstack_quant_core::Result<(
        finstack_quant_valuations_core::market::conventions::ids::CdsDocClause,
        finstack_quant_valuations_core::market::conventions::CdsValuationConvention,
    )> {
        // CS01 is a quote-spread risk measured against the synthetic
        // underlying CDS; its doc clause and valuation convention drive the
        // hazard re-bootstrap.
        let synthetic = crate::cds_option::pricer::synthetic_underlying_cds(self, as_of)?;
        Ok((
            crate::cds::metrics::market_doc_clause(&synthetic),
            synthetic.valuation_convention,
        ))
    }

    fn cs01_precheck(
        &self,
        context: &finstack_quant_valuations_core::metrics::MetricContext,
        _hazard_id: &finstack_quant_core::types::CurveId,
    ) -> finstack_quant_core::Result<Option<f64>> {
        let as_of = context.as_of;
        pricer::ensure_valuation_not_after_expiry(self, as_of)?;
        if as_of >= self.expiry {
            tracing::debug!(
                instrument_id = %self.id,
                as_of = %as_of,
                expiry = %self.expiry,
                "CDS Option CS01: Cash-settled option at expiry, returning 0.0"
            );
            return Ok(Some(0.0));
        }

        // The shared standard-CS01 engine enforces the lossless replay-recipe
        // requirement for live options.
        Ok(None)
    }
}

/// Register all CDS Option metrics with the registry
pub(crate) fn register_cds_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CdsOption,
        metrics: [
            (Delta, super::delta::DeltaCalculator),
            (Gamma, super::gamma::GammaCalculator),
            (SpreadGamma, super::gamma::SpreadGammaCalculator),
            (Vega, VegaCalculator),
            (Cs01, Cs01Calculator),
            (BucketedCs01, BucketedCs01Calculator),
            (Dv01, super::dv01::CdsOptionDv01Calculator(false)),
            // Daily diffusion theta holds all cash-flow dates fixed.
            // A calendar-date roll has a different financial basis.
            (Theta, ThetaCalculator, PositionOnly),
            (ParSpread, ParSpreadCalculator),
            (BucketedDv01, super::dv01::CdsOptionDv01Calculator(true)),
            // Recovery01 (custom metric - recovery rate sensitivity)
            (Recovery01, super::recovery01::Recovery01Calculator),
            (JumpToDefault, super::jump_to_default::JumpToDefaultCalculator),
        ]
    }
    Ok(())
}

struct BucketedCs01Calculator;
impl MetricCalculator for BucketedCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        if let Some(outcome) = option.outcome.clone() {
            return outcome.delivered_metric(context, MetricId::BucketedCs01);
        }
        if option.depleted() {
            return Ok(0.0);
        }
        central_cs01(context, true)
    }
}

/// Resolve the surface quote and strike once. A shock must not requery
/// volatility or refit the fixed exercise payment to the shocked curve.
fn central_cs01(context: &mut MetricContext, bucketed: bool) -> Result<f64> {
    use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
        compute_key_rate_cs01_series_with_context_raw, compute_parallel_cs01_with_context_raw,
        ensure_cs01_prefetch,
    };
    crate::cs01::with_prepared_cds_risk_context::<CdsOption>(
        context,
        None,
        "CDS option CS01",
        |context, prepared| {
            let bump = bump_config::resolve(context)?.credit_spread_bump_bp;
            validate_f64_positive(bump, "CDS option credit shock in bp")?;
            let request = prepared.cs01_request(bump);
            let hazard_id = &prepared.hazard_id;
            ensure_cs01_prefetch(context, hazard_id, &request, !bucketed, bucketed);
            let date = context.as_of;
            let option = context.instrument_as::<CdsOption>()?.clone();
            let cds = pricer::synthetic_underlying_cds(&option, date)?;
            let exercise = crate::cds_option::spread_quadrature::Exercise::for_risk(
                &option,
                &cds,
                &context.curves,
                date,
            )?;
            let mut endpoints = Vec::new();
            let revalue = |market: &MarketContext| {
                let estimate = exercise.reprice(&option, &cds, market, date)?;
                endpoints.push(estimate);
                Ok(estimate.value)
            };
            if bucketed {
                let id = MetricId::composite(&MetricId::BucketedCs01, &[hazard_id.as_str()]);
                let hazard = context.curves.get_hazard(hazard_id.as_str())?;
                let buckets = context.hazard_spread_risk_buckets(&hazard)?;
                let labels = buckets
                    .iter()
                    .map(|b| b.get_metric_label(&buckets))
                    .collect::<Vec<_>>();
                let total = compute_key_rate_cs01_series_with_context_raw(
                    context,
                    hazard_id,
                    id.clone(),
                    &request,
                    revalue,
                )?;
                return Ok(
                    Estimate::buckets(context, &id, &labels, &endpoints, bump, total)?
                        .publish(context, &MetricId::BucketedCs01),
                );
            }
            let total =
                compute_parallel_cs01_with_context_raw(context, hazard_id, &request, revalue)?;
            let [up, down] = endpoints.as_slice() else {
                return Err(finstack_quant_core::Error::Internal(
                    "Missing CDS option CS01 endpoints".into(),
                ));
            };
            let estimate = up.difference(*down, 2.0 * bump)?;
            let key = MetricId::composite(&MetricId::Cs01, &[hazard_id.as_str()]);
            estimate.publish(context, &key);
            estimate.publish(context, &MetricId::Cs01);
            context.computed.insert(key, total);
            Ok(total)
        },
    )
}

/// CDX quotes report the premium change on an upward parallel par move.
/// Dated options retain the common central quote-space CS01.
struct Cs01Calculator;

impl MetricCalculator for Cs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        if let Some(outcome) = option.outcome.clone() {
            return outcome.delivered_metric(
                context,
                finstack_quant_valuations_core::metrics::MetricId::Cs01,
            );
        }
        if option.depleted() {
            return Ok(0.0);
        }
        if !option.is_cdx_market() {
            return central_cs01(context, false);
        }
        let provider = context.get_recalibration_provider();
        let Some(hedge) = super::delta::ForwardHedge::prepare(
            option,
            &context.curves,
            context.as_of,
            provider.as_deref(),
            bump_config::resolve(context)?.credit_spread_bump_bp,
        )?
        else {
            return Ok(0.0);
        };
        let estimate = hedge.upward_cs01()?;
        let key = MetricId::composite(&MetricId::Cs01, &[option.credit_curve_id.as_str()]);
        let cs01 = estimate.publish(context, &MetricId::Cs01);
        estimate.publish(context, &key);
        context.computed.insert(key, cs01);
        Ok(cs01)
    }
}

/// Forward spread in bp on the selected model's loss basis.
pub(crate) struct ParSpreadCalculator;

impl MetricCalculator for ParSpreadCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &CdsOption = context.instrument_as()?;
        pricer::forward_spread_bp(option, &context.curves, context.as_of)
    }
}

/// Daily theta uses the model clock and holds contractual dates fixed.
/// Other requested horizons require the market-held calendar roll.
pub(crate) struct ThetaCalculator;

impl MetricCalculator for ThetaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        if theta_period(context) != Tenor::daily() {
            return GenericThetaAny.calculate(context);
        }
        let option: &CdsOption = context.instrument_as()?;
        let estimate = pricer::theta(option, &context.curves, context.as_of)?;
        // The reporting horizon is one day for either spread model.
        let days = if context.as_of < option.expiry {
            1.0
        } else {
            0.0
        };
        let theta = estimate.publish(context, &MetricId::Theta);
        context.computed.insert(MetricId::ThetaCarry, 0.0);
        context.computed.insert(MetricId::ThetaRollDown, theta);
        context.computed.insert(MetricId::ThetaPeriodDays, days);
        Ok(theta)
    }
}

/// Native currency per one absolute volatility point of annual spread volatility.
pub(crate) struct VegaCalculator;

impl MetricCalculator for VegaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let estimate = vega(
            context.instrument_as()?,
            &context.curves,
            context.as_of,
            bump_config::resolve_greek_bumps(context)?.vol_bump_decimal,
        )?;
        Ok(estimate.publish(context, &MetricId::Vega))
    }
}

pub(in crate::cds_option) fn vega(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: Date,
    step: f64,
) -> Result<Estimate> {
    validate_f64_positive(step, "CDS option volatility bump")?;
    let Some(mut ctx) = pricer::live_context(option, curves, as_of)? else {
        return Ok(Estimate::default());
    };
    model_vega(ctx.sigma, step, option.is_cdx_market(), |bumped| {
        // Refit the spread mean at each variance to the same forward cash value.
        ctx.sigma = bumped;
        ctx.estimate()?.scale(option.notional.amount())
    })
}

/// CDX market vega is an upward move. Use the full opposite move at the
/// upper boundary. Dated spread vega is central wherever both moves fit.
fn model_vega(
    sigma: f64,
    step: f64,
    cdx_market: bool,
    mut price: impl FnMut(f64) -> Result<Estimate>,
) -> Result<Estimate> {
    validate_f64_positive(step, "CDS option volatility bump")?;
    let down = sigma - step;
    let up = sigma + step;
    if down >= sigma || up <= sigma {
        return Err(finstack_quant_core::Error::Validation(
            "CDS option volatility bump is lost to rounding".to_string(),
        ));
    }
    let (low, high) = match (down >= 0.0, up <= MAX_IMPLIED_VOL) {
        (true, true) if !cdx_market => (down, up),
        (_, true) => (sigma, up),
        (true, false) => (down, sigma),
        (false, false) => {
            return Err(finstack_quant_core::Error::Validation(format!(
                "neither CDS option volatility bump is in [0, {MAX_IMPLIED_VOL}]: sigma={sigma}, step={step}"
            )));
        }
    };
    let vega = price(high)?
        .difference(price(low)?, high - low)?
        .scale(1.0 / VOL_POINTS_PER_ABSOLUTE_VOL)?;
    if vega.value < -vega.allowance {
        return Err(finstack_quant_core::Error::Validation(
            "CDS option premium decreases with volatility beyond its pricing allowance".into(),
        ));
    }
    Ok(vega)
}

#[cfg(test)]
mod tests {
    use super::{Estimate, MAX_IMPLIED_VOL, model_vega, vega};
    use crate::cds_option::{CdsOption, CdsOptionSpreadModel};
    use finstack_quant_core::Result;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_valuations_core::instruments::Instrument;
    use rust_decimal::Decimal;
    use time::macros::date;

    #[test]
    fn vega_reprices_the_instrument_at_the_requested_volatilities() -> Result<()> {
        let as_of = date!(2025 - 03 - 27);
        let curves = MarketContext::new()
            .insert(DiscountCurve::flat(
                "USD-OIS",
                as_of,
                0.04,
                DayCount::Act365F,
            )?)?
            .insert(HazardCurve::flat(
                "CORP-HAZARD",
                as_of,
                0.016,
                0.4,
                DayCount::Act365F,
            )?)?;
        let mut option = CdsOption::example()?;
        option.underlying_is_index = true;
        option.strike_index_factor = Some(1.0);
        option.coupon_bp = Some(Decimal::from(100));
        let dated = Some(CdsOptionSpreadModel::Dated);
        for (model, sigma, step, endpoints) in [
            (dated, 0.0, 0.25, [0.0, 0.25]),
            (dated, 0.25, 0.25, [0.0, 0.5]),
            (dated, 1.0, 0.25, [0.75, 1.25]),
            (dated, MAX_IMPLIED_VOL, 0.25, [4.75, MAX_IMPLIED_VOL]),
            (None, 0.5, 0.01, [0.5, 0.51]),
            (None, MAX_IMPLIED_VOL, 0.01, [4.99, MAX_IMPLIED_VOL]),
        ] {
            option.spread_model = model;
            option
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(sigma);
            let registered = vega(&option, &curves, as_of, step)?;
            let mut requested = Vec::new();
            let direct = model_vega(sigma, step, option.is_cdx_market(), |vol| {
                requested.push(vol);
                option
                    .instrument_pricing_overrides
                    .market_quotes
                    .implied_volatility = Some(vol);
                // Exercise the complete public valuation path independently
                // of the cached context used by vega. This is a repricing
                // invariant, with zero extra uncertainty for the observed PV.
                Estimate::new(option.value_raw(&curves, as_of)?, 0.0)
            })?;
            requested.sort_by(f64::total_cmp);
            assert_eq!(requested, endpoints);
            assert!(
                (registered.value - direct.value).abs() < 1e-7,
                "{model:?} at {sigma}"
            );
        }
        Ok(())
    }

    #[test]
    fn vega_rejects_lost_or_impossible_moves_and_propagates_repricing_errors() {
        for step in [f64::EPSILON / 4.0, MAX_IMPLIED_VOL, f64::NAN] {
            assert!(model_vega(1.0, step, false, |_| panic!("invalid stencil")).is_err());
        }
        let result = model_vega(1.0, 0.25, false, |s| {
            if s < 1.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "failed lower repricing".into(),
                ));
            }
            Estimate::new(s, 0.0)
        });
        assert!(
            result
                .expect_err("required lower price")
                .to_string()
                .contains("failed lower repricing")
        );
    }
}
