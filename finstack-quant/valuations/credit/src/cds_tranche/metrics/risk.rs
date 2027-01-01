//! Numerical allowances on unrounded native risk, kept out of additive bucket series.

use crate::cds_tranche::{
    CdsTranche, CdsTranchePricer, TrancheProjection, pricing::BaseProjection,
};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::lifecycle::apply_scenario_raw_value;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::PricingDispatch;

/// Validate known history and entitlements before declaring market-independent
/// zero exposure. Fixed cash can retain discount sensitivity.
pub(super) fn residual_ended(tranche: &CdsTranche, as_of: Date) -> Result<bool> {
    tranche.validate_at(as_of)?;
    Ok(as_of >= tranche.maturity || tranche.erosion()?.exhausted())
}

/// Endpoints supplied by an external registry have no native projection
/// certificate. Never manufacture a zero numerical allowance for them.
#[derive(Clone, Copy)]
pub(in crate::cds_tranche) struct Estimate {
    pub(in crate::cds_tranche) value: f64,
    allowance: Option<(f64, f64)>,
}

impl Estimate {
    pub(in crate::cds_tranche) fn bounded(value: f64, lower: f64, upper: f64) -> Result<Self> {
        if !value.is_finite()
            || !lower.is_finite()
            || !upper.is_finite()
            || lower < 0.0
            || upper < 0.0
        {
            return Err(Error::Validation(
                "unresolved tranche risk allowance".into(),
            ));
        }
        Ok(Self {
            value,
            allowance: Some((lower, upper)),
        })
    }

    pub(in crate::cds_tranche) fn projection(report: &TrancheProjection) -> Result<Self> {
        let bound = report.projection_allowance + report.arithmetic_allowance;
        Self::bounded(report.raw_pv, bound, bound)
    }

    pub(in crate::cds_tranche) fn difference(self, other: Self, width: f64) -> Result<Self> {
        if !width.is_finite() || width <= 0.0 {
            return Err(Error::Validation(
                "invalid tranche risk stencil width".into(),
            ));
        }
        let value = (self.value - other.value) / width;
        if !value.is_finite() {
            return Err(Error::Validation(
                "nonfinite tranche risk difference".into(),
            ));
        }
        match (self.allowance, other.allowance) {
            (Some((lo, hi)), Some((other_lo, other_hi))) => {
                let roundoff = 4.0 * f64::EPSILON * (self.value.abs() + other.value.abs());
                Self::bounded(
                    value,
                    (lo + other_hi + roundoff) / width,
                    (hi + other_lo + roundoff) / width,
                )
            }
            _ => Ok(Self {
                value,
                allowance: None,
            }),
        }
    }

    pub(in crate::cds_tranche) fn sum(values: impl IntoIterator<Item = Self>) -> Result<Self> {
        let mut value = NeumaierAccumulator::new();
        let mut lower = NeumaierAccumulator::new();
        let mut upper = NeumaierAccumulator::new();
        let mut complete = true;
        for item in values {
            value.add(item.value)?;
            if let Some((lo, hi)) = item.allowance {
                let arithmetic = 4.0 * f64::EPSILON * item.value.abs();
                lower.add(lo + arithmetic)?;
                upper.add(hi + arithmetic)?;
            } else {
                complete = false;
            }
        }
        let value = value.get_total()?;
        if complete {
            Self::bounded(value, lower.get_total()?, upper.get_total()?)
        } else {
            Ok(Self {
                value,
                allowance: None,
            })
        }
    }

    pub(in crate::cds_tranche) fn publish(
        self,
        context: &mut MetricContext,
        id: &MetricId,
    ) -> Result<f64> {
        if let Some((lower, upper)) = self.allowance {
            let unresolved =
                (lower > 0.0 || upper > 0.0) && self.value <= lower && self.value >= -upper;
            let base = MetricId::custom("tranche_allowance");
            for (label, value) in [
                ("lower", lower),
                ("upper", upper),
                ("unresolved", if unresolved { 1.0 } else { 0.0 }),
            ] {
                context
                    .insert_computed(MetricId::composite(&base, &[label, id.as_str()]), value)?;
            }
        }
        Ok(self.value)
    }

    pub(super) fn scenario(tranche: &CdsTranche, pv: f64, allowance: f64) -> Result<Self> {
        let scale = apply_scenario_raw_value(tranche, 1.0)?;
        let error = allowance * scale.abs();
        Self::bounded(apply_scenario_raw_value(tranche, pv)?, error, error)
    }
}

/// Presence of the registered native seed distinguishes the selected
/// tranche pricer from a user implementation of the very same model key.
pub(super) fn endpoint(
    tranche: &CdsTranche,
    market: &MarketContext,
    date: Date,
    dispatch: &PricingDispatch,
    seed: Option<&BaseProjection>,
) -> Result<Estimate> {
    if seed.is_none() && matches!(dispatch, PricingDispatch::Registered { .. }) {
        return Ok(Estimate {
            value: dispatch.price_raw(tranche, market, date)?,
            allowance: None,
        });
    }
    let report = CdsTranchePricer::for_tranche(tranche, market)?.project(tranche, market, date)?;
    Estimate::scenario(
        tranche,
        report.raw_pv,
        report.projection_allowance + report.arithmetic_allowance,
    )
}

/// Shared CS01 and DV01 calculators evaluate each exact quote up then
/// down, in the same order in which they emit the corresponding labels.
pub(super) fn publish_buckets(
    context: &mut MetricContext,
    base: &MetricId,
    labels: &[String],
    endpoints: &[Estimate],
    bump_bp: f64,
) -> Result<Estimate> {
    if labels.len() * 2 != endpoints.len() {
        return Err(Error::Internal("missing tranche bucket endpoint".into()));
    }
    let mut buckets = Vec::with_capacity(labels.len());
    for (label, pair) in labels.iter().zip(endpoints.as_chunks::<2>().0) {
        let key = MetricId::composite(base, &[label]);
        let risk = pair[0].difference(pair[1], 2.0 * bump_bp)?;
        if context.computed.get(&key) != Some(&risk.value) {
            return Err(Error::Internal(format!(
                "unmatched tranche risk endpoint for {key}"
            )));
        }
        risk.publish(context, &key)?;
        buckets.push(risk);
    }
    Estimate::sum(buckets)
}

/// Default stresses count distinct surviving issuers, including issuers
/// sharing one calibration source. The scalar is the equal-name mean.
pub(in crate::cds_tranche) struct DefaultRisk {
    pub(in crate::cds_tranche) average: Estimate,
    by_name: std::collections::BTreeMap<String, Estimate>,
}

impl DefaultRisk {
    pub(in crate::cds_tranche) fn anonymous(average: Estimate) -> Self {
        Self {
            average,
            by_name: Default::default(),
        }
    }

    pub(in crate::cds_tranche) fn identified(
        by_name: std::collections::BTreeMap<String, Estimate>,
    ) -> Result<Self> {
        let sum = Estimate::sum(by_name.values().copied())?;
        let average = sum.difference(Estimate::bounded(0.0, 0.0, 0.0)?, by_name.len() as f64)?;
        Ok(Self { average, by_name })
    }

    pub(super) fn publish(self, context: &mut MetricContext, id: &MetricId) -> Result<f64> {
        for (name, risk) in self.by_name {
            let key = MetricId::composite(id, &[&name]);
            let value = risk.publish(context, &key)?;
            context.insert_computed(key, value)?;
        }
        self.average.publish(context, id)
    }
}
