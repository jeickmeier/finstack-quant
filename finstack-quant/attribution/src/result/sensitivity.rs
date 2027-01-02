//! Admission of native, single-instrument sensitivity working. The two
//! producers have different accumulation points for first and second order.

use crate::{
    AttributionFactor as Factor, AttributionMethod, MoveUnit, PnlAttribution, SensitivityStep,
};
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use std::collections::{HashMap, HashSet};

fn invalid(label: &str) -> Error {
    Error::Validation(format!(
        "inconsistent horizon sensitivity evidence for {label}"
    ))
}

impl PnlAttribution {
    /// Check native Taylor and metrics working against the producer's own
    /// first-order inputs, repriced marks and published factor amounts.
    /// This applies to a single simulated instrument before translation or sizing.
    ///
    /// # Arguments
    ///
    /// * `settlement_cash` - Signed native receipts in the opening holder's
    ///   ledger over the simulated window, included once in Taylor theta.
    ///
    /// # Errors
    ///
    /// Rejects missing or inconsistent working, mixed currencies, invalid
    /// arithmetic or a factor amount that cannot be recovered from the rows.
    pub fn validate_horizon_sensitivities(&self, settlement_cash: Money) -> Result<()> {
        let taylor = match &self.meta.method {
            AttributionMethod::Taylor(config) => Some(config),
            AttributionMethod::MetricsBased => None,
            _ if self.sensitivity_steps.is_empty() => return Ok(()),
            _ => return Err(invalid("non-sensitivity method")),
        };
        self.validate_currencies()?;
        let deps = &self
            .meta
            .opening_provenance
            .as_ref()
            .ok_or_else(|| invalid("opening source dependencies"))?
            .market_dependencies;
        let opening = self.pv_t0.ok_or_else(|| invalid("opening mark"))?;
        let closing = self.pv_t1.ok_or_else(|| invalid("closing mark"))?;
        let currency = opening.currency();
        let zero = Money::zero(currency);
        let mut totals = HashMap::<Factor, Money>::new();
        let mut key_rates = HashMap::<Factor, NeumaierAccumulator>::new();
        let mut labels = HashSet::new();
        let mut previous: Option<(Factor, &SensitivityStep, f64)> = None;
        let mut theta = false;
        for step in &self.sensitivity_steps {
            let label = step.factor.as_str();
            let factor = step.horizon_factor(taylor.is_some())?;
            step.validate_source(deps, taylor.is_some())?;
            // A missing source can give a documented zero-move diagnostic.
            // It cannot produce a nonzero movement or a convexity amount.
            if taylor.is_none()
                && !crate::metrics_based::can_measure(deps, &factor)
                && (step.market_move.is_some_and(|movement| movement != 0.0)
                    || step.buckets.iter().any(|bucket| bucket.market_move != 0.0)
                    || step.gamma_model_value.is_some_and(|amount| amount != 0.0))
            {
                return Err(invalid(label));
            }
            if !labels.insert(label) || theta {
                return Err(invalid(label));
            }
            if taylor.is_none()
                && totals.contains_key(&factor)
                && step.gamma_pnl.is_none()
                && (step.buckets.is_empty() || !key_rates.contains_key(&factor))
            {
                return Err(invalid(label));
            }
            if factor == Factor::Carry {
                let held = step.repriced_pv.ok_or_else(|| invalid(label))?;
                let gross = held.checked_sub(opening)?.checked_add(settlement_cash)?;
                if step.sensitivity.is_some()
                    || step.market_move.is_some()
                    || step.gamma_pnl.is_some()
                    || step.gamma_model_value.is_some()
                    || step.explained_pnl != gross
                {
                    return Err(invalid(label));
                }
                theta = true;
                totals.insert(Factor::Carry, gross);
                continue;
            }
            let first = step.native_first_order(closing)?;
            let gamma = match (step.gamma_model_value, step.gamma_pnl) {
                (Some(raw), Some(amount)) if Money::from_model_value(raw, currency)? == amount => {
                    raw
                }
                (None, None) => 0.0,
                _ => return Err(invalid(label)),
            };
            if Money::from_model_value(first, currency)? != step.explained_pnl {
                return Err(invalid(label));
            }
            let total = totals.entry(factor.clone()).or_insert(zero);
            if let Some(config) = taylor {
                if step.gamma_pnl.is_some() != (config.include_gamma && step.repriced_pv.is_none())
                {
                    return Err(invalid(label));
                }
                // Taylor adds first and second order per source before
                // converting the combined factor to Money.
                let contribution = Money::from_model_value(first + gamma, currency)?;
                *total = total.checked_add(contribution)?;
            } else if !step.buckets.is_empty() {
                // Metric DV01/CS01 accumulate all products across curves, not
                // rounded per-curve Money subtotals.
                let all = key_rates.entry(factor.clone()).or_default();
                for bucket in &step.buckets {
                    all.add(bucket.sensitivity.amount() * bucket.market_move)?;
                }
                *total = Money::from_model_value(all.get_total()?, currency)?;
            } else if step.gamma_pnl.is_some() {
                // Spot/FX Delta and gamma are combined before rounding.
                // Other metrics add gamma to an already admitted Money value.
                let Some((prior_factor, prior, prior_value)) = previous else {
                    return Err(invalid(label));
                };
                if prior_factor != factor
                    || prior.gamma_pnl.is_some()
                    || prior.move_unit != step.move_unit
                {
                    return Err(invalid(label));
                }
                let movement = if prior.buckets.is_empty() {
                    prior.market_move
                } else {
                    let rates = factor == Factor::RatesCurves;
                    let prefix = if rates { "Rates:" } else { "Credit:" };
                    let cells = self
                        .sensitivity_steps
                        .iter()
                        .filter(|row| row.factor.starts_with(prefix))
                        .flat_map(|row| &row.buckets)
                        .map(|bucket| (bucket.sensitivity.amount(), bucket.market_move));
                    crate::metrics_based::shifts::convexity_move_bp(cells, rates)?
                };
                if movement != step.market_move {
                    return Err(invalid(label));
                }
                let base = if step.move_unit == Some(MoveUnit::PriceUnit) {
                    prior_value
                } else {
                    total.amount()
                };
                *total = Money::from_model_value(base + gamma, currency)?;
            } else {
                *total = step.explained_pnl;
            }
            previous = Some((factor, step, first));
        }
        if taylor.is_some() && !theta {
            return Err(invalid("Theta"));
        }
        if taylor.is_some() || key_rates.contains_key(&Factor::RatesCurves) {
            let family_reprice = labels.contains("Rates");
            if family_reprice
                && labels.iter().any(|label| {
                    label.starts_with("Rates:")
                        || label.starts_with("Forward:")
                        || *label == "Rate fixings"
                })
            {
                return Err(invalid("mixed aggregate and per-source rates"));
            }
            for id in &deps.curves.discount_curves {
                if !family_reprice
                    && !deps.curves.credit_curves.contains(id)
                    && !labels.contains(format!("Rates:{id}").as_str())
                {
                    return Err(invalid(id.as_str()));
                }
            }
        }
        for factor in crate::default_waterfall_order() {
            if factor == Factor::Carry && taylor.is_none() {
                continue;
            }
            if self.get_factor_pnl(&factor) != totals.get(&factor).copied().unwrap_or(zero) {
                return Err(invalid(factor.as_str()));
            }
        }
        Ok(())
    }
}

impl SensitivityStep {
    fn validate_source(
        &self,
        deps: &finstack_quant_valuations::instruments::MarketDependencies,
        taylor: bool,
    ) -> Result<()> {
        let Some((family, id)) = self.factor.split_once(':') else {
            return Ok(());
        };
        let curves = &deps.curves;
        let source_known = match family {
            "Rates" => {
                // Taylor can reassign an overnight forward to its discount
                // owner. Only source-backed replay has that alias graph.
                let direct = curves
                    .discount_curves
                    .iter()
                    .any(|curve| curve.as_str() == id);
                let projection = if taylor {
                    !curves.forward_curves.is_empty()
                } else {
                    curves
                        .forward_curves
                        .iter()
                        .any(|curve| curve.as_str() == id)
                };
                direct || projection
            }
            "Forward" => curves
                .forward_curves
                .iter()
                .any(|curve| curve.as_str() == id),
            "Credit" => {
                !deps.credit_index_ids.is_empty()
                    || curves
                        .credit_curves
                        .iter()
                        .any(|curve| curve.as_str() == id)
            }
            "Vol" => {
                id == "scalars"
                    || deps
                        .volatility_dependencies
                        .iter()
                        .any(|dep| dep.vol_surface_id.as_str() == id)
            }
            _ => false,
        };
        if !source_known {
            return Err(invalid(&self.factor));
        }
        if matches!(family, "Rates" | "Forward") {
            let tenors = self.buckets.iter().map(|row| row.tenor_years.to_bits());
            if taylor
                && tenors.ne(finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS
                    .iter()
                    .map(|t| t.to_bits()))
                || self
                    .buckets
                    .windows(2)
                    .any(|cells| cells[0].tenor_years >= cells[1].tenor_years)
            {
                return Err(invalid(&self.factor));
            }
        }
        Ok(())
    }

    fn horizon_factor(&self, taylor: bool) -> Result<Factor> {
        use MoveUnit::{BasisPoint, Percent, PriceUnit, VolPoint};
        let name = self.factor.as_str();
        let curve = |prefix: &str| name.strip_prefix(prefix).is_some_and(|id| !id.is_empty());
        let unit = self.move_unit;
        let factor = match (name, unit) {
            (_, Some(BasisPoint)) if curve("Rates:") || (taylor && curve("Forward:")) => {
                Factor::RatesCurves
            }
            (_, Some(BasisPoint)) if curve("Credit:") => Factor::CreditCurves,
            (_, Some(VolPoint) | None) if taylor && curve("Vol:") => Factor::Volatility,
            ("Theta", None) if taylor => Factor::Carry,
            ("Rates" | "Rate fixings", None) if taylor => Factor::RatesCurves,
            ("Fx", None) if taylor => Factor::Fx,
            ("Inflation", None) if taylor => Factor::InflationCurves,
            ("Correlations", None) if taylor => Factor::Correlations,
            ("MarketScalars", None) if taylor => Factor::MarketScalars,
            ("ModelParameters", None) if taylor => Factor::ModelParameters,
            ("Rates" | "RatesConvexity", Some(BasisPoint)) if !taylor => Factor::RatesCurves,
            ("Credit" | "CreditGamma", Some(BasisPoint)) if !taylor => Factor::CreditCurves,
            ("Inflation" | "InflationConvexity", Some(BasisPoint)) if !taylor => {
                Factor::InflationCurves
            }
            ("Vol" | "Volga", Some(VolPoint)) if !taylor => Factor::Volatility,
            ("Spot" | "SpotGamma", Some(PriceUnit)) if !taylor => Factor::MarketScalars,
            ("Fx", Some(PriceUnit | Percent)) | ("FxGamma", Some(PriceUnit)) if !taylor => {
                Factor::Fx
            }
            _ => return Err(invalid(name)),
        };
        let second_order = matches!(
            name,
            "RatesConvexity"
                | "CreditGamma"
                | "InflationConvexity"
                | "Volga"
                | "SpotGamma"
                | "FxGamma"
        );
        let bucket_shape = if curve("Rates:") || curve("Forward:") || (!taylor && curve("Credit:"))
        {
            !self.buckets.is_empty()
        } else {
            self.buckets.is_empty() || (taylor && curve("Credit:"))
        };
        if (!taylor && self.gamma_pnl.is_some() != second_order)
            || (self.repriced_pv.is_some() != unit.is_none())
            || second_order != (self.sensitivity.is_none() && self.market_move.is_some())
            || !bucket_shape
        {
            return Err(invalid(name));
        }
        Ok(factor)
    }

    fn native_first_order(&self, closing: Money) -> Result<f64> {
        match (
            self.repriced_pv,
            self.sensitivity,
            self.market_move,
            self.buckets.is_empty(),
        ) {
            (Some(mark), None, None, true) => Ok(match self.factor.as_str() {
                "Rate fixings" => closing.checked_sub(mark)?.amount(),
                _ => closing.amount() - mark.amount(),
            }),
            (None, Some(sensitivity), Some(movement), true) => Ok(sensitivity.amount() * movement),
            (None, None, Some(movement), true) if movement.is_finite() => Ok(0.0),
            (None, None, None, false) if self.move_unit == Some(MoveUnit::BasisPoint) => {
                neumaier_sum(
                    self.buckets
                        .iter()
                        .map(|bucket| bucket.sensitivity.amount() * bucket.market_move),
                )
            }
            _ => Err(invalid(&self.factor)),
        }
    }
}
