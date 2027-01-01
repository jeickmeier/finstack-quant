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
            if context.pricing_model().is_some_and(|m| m.is_monte_carlo()) {
                match self.kind {
                    OptionGreekKind::Delta => {
                        return super::fd_greeks::GenericFdDelta.calculate(context);
                    }
                    OptionGreekKind::Gamma => {
                        return super::fd_greeks::GenericFdGamma.calculate(context);
                    }
                    _ => {}
                }
            }
            let instrument = Arc::clone(&context.instrument);
            if let Some(inst) = instrument.as_any().downcast_ref::<I>()
                && let Some(value) = inst.selected_model_greek(self.kind, context)?
            {
                return Ok(value);
            }
        }

        let bumps = super::bump_config::resolve_greek_bumps(context)?;
        let (value, theta_period_days) = if let Some(cache) = context.ext::<NativeGreeks>()
            && cache.bumps == bumps
            && let Some(value) = cache.get(self.kind)
        {
            let days = matches!(self.kind, OptionGreekKind::Theta)
                .then(|| {
                    context
                        .instrument_as::<I>()
                        .ok()
                        .and_then(|inst| inst.theta_period_days())
                })
                .flatten();
            (value, days)
        } else {
            let inst = context.instrument_as::<I>()?;
            let theta_period_days = matches!(self.kind, OptionGreekKind::Theta)
                .then(|| inst.theta_period_days())
                .flatten();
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
            (value, theta_period_days)
        };
        if self.kind == OptionGreekKind::Theta
            && let Some(days) = theta_period_days
        {
            context.insert_computed(MetricId::ThetaPeriodDays, days)?;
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
