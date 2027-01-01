//! Second-order generic finite-difference Greek calculators (`Gamma`, `Volga`, `Vanna`).

use super::bump::{
    Axis, cached_spot_and_surfaces, central_prices, current_spot, effective_spot_bump,
    ensure_finite, eval_raw_with_scratch_bumps, is_expired, seeded_base,
};
use crate::metrics::finite_difference::VOL_POINTS_PER_ABSOLUTE_VOL;
use crate::metrics::sensitivities::bump_config;
use crate::metrics::{MetricCalculator, MetricContext};
use finstack_quant_core::Result;

fn validate_symmetric_vol_step(min_vol: Option<f64>, requested: f64) -> Result<f64> {
    if !requested.is_finite() || requested <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "volatility bump must be finite and positive, got {requested}"
        )));
    }
    match min_vol {
        Some(volatility) if volatility.is_finite() && volatility >= requested => Ok(requested),
        Some(volatility) => Err(finstack_quant_core::Error::Validation(format!(
            "full downward volatility bump ({requested}) exceeds active minimum volatility ({volatility}); refusing implicit step shrink"
        ))),
        None => Err(finstack_quant_core::Error::Validation(
            "Central volatility Greeks require active volatility".into(),
        )),
    }
}

/// Generic gamma calculator using finite differences.
///
/// Computes gamma as the second derivative with respect to spot price:
/// Gamma = [Delta(spot + bump) - Delta(spot - bump)] / (2 * bump_size)
#[derive(Default)]
pub struct GenericFdGamma;

impl MetricCalculator for GenericFdGamma {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let defaults = bump_config::resolve_greek_bumps(context)?;
        let bump_fraction = defaults.spot_bump_decimal;
        let active_model = context
            .pricing_model()
            .unwrap_or_else(|| context.instrument.default_model());
        if active_model.is_monte_carlo()
            && let Some(estimate) = context.instrument.paired_mc_spot_greek(
                &context.curves,
                context.as_of,
                active_model,
                bump_fraction,
                finstack_quant_models::monte_carlo::greeks::finite_diff::FiniteDiffUnit::CurrencyPerSpotSquared,
            )?
        {
            let mean = ensure_finite(estimate.mean, "fd_gamma")?;
            crate::instruments::pricing::monte_carlo::attach_paired_fd_diagnostics(
                context, "gamma", &estimate,
            )?;
            return Ok(mean);
        }

        let setup = cached_spot_and_surfaces(context, true, false, "gamma")?;
        let seeded_instrument = setup.seeded;
        let spot_id = setup.spot_id.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Instrument missing spot_id for gamma calculation".into(),
            )
        })?;
        let current_spot = current_spot(&context.curves, &spot_id, "gamma")?;

        // Use the actual represented upper and lower widths in the denominator.
        let bump = effective_spot_bump(current_spot, bump_fraction)?;

        // Three-node curvature over represented nodes S-c, S0, S+a:
        //   Γ = 2 * ((V+ - V0)/a - (V0 - V-)/c) / (a + c)
        let base_pv = seeded_base(context, seeded_instrument.as_ref())?;
        let (pv_up, pv_down) = central_prices(
            context,
            seeded_instrument.as_ref(),
            Axis::Spot(&spot_id),
            bump.relative,
        )?;

        let gamma = crate::metrics::finite_difference::unequal_three_node_curvature(
            pv_down,
            base_pv,
            pv_up,
            bump.down_width,
            bump.up_width,
        )?;

        ensure_finite(gamma, "fd_gamma")
    }
}

/// Generic volga (∂²V/∂σ²) via central differences on a volatility surface.
#[derive(Default)]
pub struct GenericFdVolga;

impl MetricCalculator for GenericFdVolga {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        let defaults = bump_config::resolve_greek_bumps(context)?;

        // Rec 11 Cl. 1: remove generic expiry-date zero returns; expired contracts
        // do not have a live finite-difference volga on this route.
        if is_expired(context.instrument.as_ref(), as_of)? {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id: crate::metrics::MetricId::Volga.to_string(),
                instrument_type: context.instrument.key().to_string(),
            });
        }

        let setup = cached_spot_and_surfaces(context, false, true, "volga")?;
        let seeded_instrument = setup.seeded;
        let vol_surface_ids = setup.vol_surface_ids.unwrap_or_default();
        let min_vol = setup.min_vol.flatten();

        // Absolute implied vol bump (no implicit shrinking).
        let bump_abs = validate_symmetric_vol_step(min_vol, defaults.vol_bump_decimal)?;

        let base_pv = seeded_base(context, seeded_instrument.as_ref())?;
        let (pv_up, pv_down) = central_prices(
            context,
            seeded_instrument.as_ref(),
            Axis::Vol(&vol_surface_ids),
            bump_abs,
        )?;

        // Report volga per **vol point squared** (consistent with vega, which
        // is per vol point — see the vega path above and `MetricId::Volga`).
        // The central second difference is taken in absolute-vol units, so the
        // normalizing width is the bump expressed in vol points
        // (`bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL`), squared. Dividing by the
        // raw `bump_abs²` instead would overstate volga by `100² = 10,000×`.
        let width = bump_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
        let volga = (pv_up - 2.0 * base_pv + pv_down) / (width * width);

        ensure_finite(volga, "fd_volga")
    }
}

/// Generic vanna (∂²V/∂S∂σ) via central mixed differences on spot and vol.
#[derive(Default)]
pub struct GenericFdVanna;

impl MetricCalculator for GenericFdVanna {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let as_of = context.as_of;
        let defaults = bump_config::resolve_greek_bumps(context)?;

        // Rec 11 Cl. 1: remove generic expiry-date zero returns; expired contracts
        // do not have a live finite-difference vanna on this route.
        if is_expired(context.instrument.as_ref(), as_of)? {
            return Err(finstack_quant_core::Error::MetricNotApplicable {
                metric_id: crate::metrics::MetricId::Vanna.to_string(),
                instrument_type: context.instrument.key().to_string(),
            });
        }

        let setup = cached_spot_and_surfaces(context, true, true, "vanna")?;
        let seeded_instrument = setup.seeded;
        let spot_id = setup.spot_id.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "Instrument missing spot_id for vanna calculation".into(),
            )
        })?;
        let vol_surface_ids = setup.vol_surface_ids.unwrap_or_default();
        let min_vol = setup.min_vol.flatten();

        // Spot level for bump sizing
        let current_spot = current_spot(&context.curves, &spot_id, "vanna")?;

        // Bump sizes with minimum floor for numerical stability
        let (spot_bump_decimal, vol_bump_abs) =
            (defaults.spot_bump_decimal, defaults.vol_bump_decimal);

        let spot_bump = effective_spot_bump(current_spot, spot_bump_decimal)?;
        let spot_span = spot_bump.up_width + spot_bump.down_width;
        let k_abs = validate_symmetric_vol_step(min_vol, vol_bump_abs)?;

        let (v_pp, v_pm, v_mp, v_mm) = context.with_market_scratch(|context, scratch| {
            let v_pp = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, spot_bump.relative)),
                Some((&vol_surface_ids, k_abs)),
            )?;
            let v_pm = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, spot_bump.relative)),
                Some((&vol_surface_ids, -k_abs)),
            )?;
            let v_mp = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, -spot_bump.relative)),
                Some((&vol_surface_ids, k_abs)),
            )?;
            let v_mm = eval_raw_with_scratch_bumps(
                context,
                scratch,
                seeded_instrument.as_ref(),
                as_of,
                Some((&spot_id, -spot_bump.relative)),
                Some((&vol_surface_ids, -k_abs)),
            )?;
            Ok((v_pp, v_pm, v_mp, v_mm))
        })?;

        // Report vanna per **vol point** on the σ axis using actual represented
        // rectangle spans and exponent-scaled division.
        let vol_span = 2.0 * k_abs * VOL_POINTS_PER_ABSOLUTE_VOL;
        let vanna = crate::metrics::finite_difference::central_mixed_spans(
            v_pp, v_pm, v_mp, v_mm, spot_span, vol_span,
        )?;

        ensure_finite(vanna, "fd_vanna")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{Instrument, MarketDependencies};
    use crate::pricer::InstrumentType;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::Date;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use std::sync::Arc;
    use time::macros::date;

    #[derive(Clone)]
    struct ExpiredOptionStub {
        attrs: Attributes,
        expiry: Date,
    }
    crate::impl_empty_cashflow_provider!(
        ExpiredOptionStub,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );
    impl Instrument for ExpiredOptionStub {
        fn includes_valuation_date_cashflows(&self) -> bool {
            false
        }
        fn id(&self) -> &str {
            "expired-opt"
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::EquityOption
        }
        fn default_model(&self) -> crate::pricer::ModelKey {
            crate::pricer::ModelKey::Discounting
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attrs
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attrs
        }
        fn market_dependencies(&self) -> Result<MarketDependencies> {
            Ok(MarketDependencies::new())
        }
        fn expiry(&self) -> Option<Date> {
            Some(self.expiry)
        }
        fn base_value(&self, _: &MarketContext, _: Date) -> Result<Money> {
            Ok(Money::zero(Currency::USD))
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
    }

    #[test]
    fn expired_option_returns_metric_not_applicable_for_volga_and_vanna() {
        let as_of = date!(2025 - 01 - 01);
        let inst = Arc::new(ExpiredOptionStub {
            attrs: Attributes::default(),
            expiry: as_of,
        });
        let mut ctx = MetricContext::new(
            inst,
            Arc::new(MarketContext::new()),
            as_of,
            Money::zero(Currency::USD),
            MetricContext::default_config(),
        );
        assert!(matches!(
            GenericFdVolga.calculate(&mut ctx),
            Err(finstack_quant_core::Error::MetricNotApplicable { .. })
        ));
        assert!(matches!(
            GenericFdVanna.calculate(&mut ctx),
            Err(finstack_quant_core::Error::MetricNotApplicable { .. })
        ));
    }
}
