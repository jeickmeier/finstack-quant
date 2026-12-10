//! Generic option greeks metric adapters.
//!
//! These calculators eliminate the per-instrument explosion of:
//! `metrics/{delta,gamma,vega,rho,theta,vanna,volga}.rs`
//! by delegating to the consolidated [`OptionGreeksProvider`] trait.
//! Equity's native provider is used only for its Black-Scholes pricing model;
//! explicitly selected alternate models use the context's repricing dispatch.

use std::marker::PhantomData;
use std::sync::Arc;

use crate::instruments::{
    GreekBumps, Instrument, OptionGreekKind, OptionGreeks, OptionGreeksProvider,
    OptionGreeksRequest,
};
use crate::metrics::sensitivities::theta::{GenericThetaAny, theta_period};
use crate::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Tenor;

pub struct OptionGreekCalculator<I> {
    kind: OptionGreekKind,
    _phantom: PhantomData<I>,
}

impl<I> OptionGreekCalculator<I> {
    fn new(kind: OptionGreekKind) -> Self {
        Self {
            kind,
            _phantom: PhantomData,
        }
    }

    pub fn delta() -> Self {
        Self::new(OptionGreekKind::Delta)
    }

    pub fn gamma() -> Self {
        Self::new(OptionGreekKind::Gamma)
    }

    pub fn vega() -> Self {
        Self::new(OptionGreekKind::Vega)
    }

    pub fn theta() -> Self {
        Self::new(OptionGreekKind::Theta)
    }

    pub fn rho() -> Self {
        Self::new(OptionGreekKind::Rho)
    }

    pub fn foreign_rho() -> Self {
        Self::new(OptionGreekKind::ForeignRho)
    }

    pub fn vanna() -> Self {
        Self::new(OptionGreekKind::Vanna)
    }

    pub fn volga() -> Self {
        Self::new(OptionGreekKind::Volga)
    }
}

impl<I> MetricCalculator for OptionGreekCalculator<I>
where
    I: Instrument + OptionGreeksProvider + 'static,
{
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let metric_id = self.kind.metric_id();
        if let Some(value) = context.computed.get(&metric_id) {
            return Ok(*value);
        }
        // Analytic theta is a one-day number; other horizons need the
        // roll-forward theta that honors `theta_period`.
        if matches!(self.kind, OptionGreekKind::Theta) && theta_period(context) != Tenor::daily() {
            return GenericThetaAny.calculate(context);
        }

        let native_model = context.instrument.default_model();
        if context
            .pricing_model()
            .is_some_and(|model| model != native_model)
        {
            context.instrument_as::<I>()?;
            let instrument = Arc::clone(&context.instrument);
            if let Some(inst) = instrument.as_any().downcast_ref::<I>()
                && let Some(value) = inst.selected_model_greek(self.kind, context)?
            {
                return Ok(value);
            }
        }

        let bumps = GreekBumps::from(&super::bump_config::resolve(context)?);
        let value = if let Some(cache) = context.ext::<NativeGreeks>()
            && cache.bumps == bumps
            && let Some(value) = cache.get(self.kind)
        {
            value
        } else {
            let inst = context.instrument_as::<I>()?;
            let values = inst.option_greeks_with_context(
                context,
                &OptionGreeksRequest {
                    greek: self.kind,
                    base_pv: matches!(self.kind, OptionGreekKind::Volga)
                        .then(|| context.base_value.amount()),
                    bumps,
                },
            )?;
            let cache = NativeGreeks { bumps, values };
            let value = cache
                .get(self.kind)
                .ok_or_else(|| crate::metrics::metric_not_found(metric_id))?;
            // A single-field finite difference offers nothing to reuse. Keep
            // any previous analytical bundle across such requests.
            if cache.has_siblings(self.kind) {
                context.set_ext(cache);
            }
            value
        };
        if self.kind == OptionGreekKind::Theta {
            record_daily_theta(context, value);
        }
        Ok(value)
    }
}

/// Calculated together, but published only by each selected calculator.
/// A registered replacement must always get its own turn in dependency order.
struct NativeGreeks {
    bumps: GreekBumps,
    values: OptionGreeks,
}

impl NativeGreeks {
    fn get(&self, kind: OptionGreekKind) -> Option<f64> {
        match kind {
            OptionGreekKind::Delta => self.values.delta,
            OptionGreekKind::Gamma => self.values.gamma,
            OptionGreekKind::Vega => self.values.vega,
            OptionGreekKind::Theta => self.values.theta,
            OptionGreekKind::Rho => self.values.rho_bp,
            OptionGreekKind::ForeignRho => self.values.foreign_rho_bp,
            OptionGreekKind::Vanna => self.values.vanna,
            OptionGreekKind::Volga => self.values.volga,
        }
    }

    fn has_siblings(&self, kind: OptionGreekKind) -> bool {
        [
            OptionGreekKind::Delta,
            OptionGreekKind::Gamma,
            OptionGreekKind::Vega,
            OptionGreekKind::Theta,
            OptionGreekKind::Rho,
            OptionGreekKind::ForeignRho,
            OptionGreekKind::Vanna,
            OptionGreekKind::Volga,
        ]
        .into_iter()
        .any(|other| other != kind && self.get(other).is_some())
    }
}

/// Daily analytical theta has no cashflow component and is entirely roll-down.
fn record_daily_theta(context: &mut MetricContext, theta: f64) {
    context.computed.entry(MetricId::ThetaCarry).or_insert(0.0);
    context
        .computed
        .entry(MetricId::ThetaRollDown)
        .or_insert(theta);
    // One theta day on the configured basis, in calendar days: a
    // trading-day theta (252/yr) covers 365/252 calendar days, so a
    // consumer pairing it with a calendar window sees the mismatch.
    let calendar_days = context
        .get_metric_pricing_overrides()
        .map_or(1.0, |overrides| 365.0 / overrides.theta_days_per_year());
    context
        .computed
        .entry(MetricId::ThetaPeriodDays)
        .or_insert(calendar_days);
}
