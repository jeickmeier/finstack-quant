//! Recovery01 calculator for CDS Tranche.
//!
//! Recovery01 is the PV change for a +0.01 recovery move with the credit
//! spread quotes held constant: recovery is shocked and every hazard curve the
//! tranche prices on is re-bootstrapped from its stored `hazard_calibration`
//! recipe. This captures the indirect `h ≈ S/(1-R)` effect that dominates the
//! recovery sensitivity. A curve with no recipe (a hand-built knot curve) has
//! no quotes to hold, so the request is an error.
//!
//! ## Homogeneous pool
//!
//! The pool prices on the index curve and the index recovery: the index
//! recovery is bumped and the index curve re-bootstrapped.
//!
//! ## Constituent curves
//!
//! The pool prices on each issuer's own curve and recovery, so each live
//! issuer's recovery moves by 0.01 and each distinct issuer curve is
//! re-bootstrapped at its own recovery moved by the same amount. Issuers that
//! share one curve are shocked together, once. The total moves every issuer
//! at once; `recovery01::<curve>` is the part from one issuer curve. Exited
//! issuers are not shocked.

use crate::cds_tranche::CdsTranche;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{CreditIndexData, HazardCurve};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::require_hazard_replay;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::{
    RECOVERY_BUMP, RecoveryReplayTerms, rebootstrap_hazard_at_recovery, recovery01_fd,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Recovery01 calculator for CDS Tranche.
pub(crate) struct Recovery01Calculator;

/// Build a market with the index recovery bumped and the index hazard curve
/// re-bootstrapped to its quotes at that recovery.
fn market_with_recovery(
    context: &MetricContext,
    tranche: &CdsTranche,
    original_index: &CreditIndexData,
    new_recovery: f64,
) -> Result<MarketContext> {
    let mut market = context.curves.as_ref().clone();
    let terms = RecoveryReplayTerms::on_discount_curve(tranche.discount_curve_id.clone());
    let label = format!("CDS tranche '{}' Recovery01", tranche.id);
    require_hazard_replay(original_index.index_credit_curve(), &label)?;
    let recalibrated = rebootstrap_hazard_at_recovery(
        context,
        &context.curves,
        Arc::clone(original_index.index_credit_curve()),
        new_recovery,
        &terms,
        &label,
    )?;
    let bumped_index = original_index
        .to_builder()
        .recovery_rate(new_recovery)
        .index_credit_curve(Arc::clone(&recalibrated))
        .build()?;
    market.insert_mut(recalibrated)?;
    market.insert_credit_index(&tranche.credit_index_id, bumped_index)
}

/// One distinct issuer curve and the live issuers priced on it.
struct IssuerCurve {
    curve: Arc<HazardCurve>,
    issuers: Vec<String>,
}

/// Live issuers grouped by the hazard curve they price on, in curve-ID order.
fn issuer_curves(index: &CreditIndexData, tranche: &CdsTranche) -> BTreeMap<CurveId, IssuerCurve> {
    let exited = tranche.exited_issuers();
    let mut groups: BTreeMap<CurveId, IssuerCurve> = BTreeMap::new();
    for (issuer, curve) in index.issuer_credit_curves().into_iter().flatten() {
        if exited.contains(issuer.as_str()) {
            continue;
        }
        groups
            .entry(curve.id().clone())
            .or_insert_with(|| IssuerCurve {
                curve: Arc::clone(curve),
                issuers: Vec::new(),
            })
            .issuers
            .push(issuer.clone());
    }
    groups
}

/// Whether every recovery in `groups` can move by `shift` and stay in `[0, 1)`.
fn can_shift(index: &CreditIndexData, groups: &[&IssuerCurve], shift: f64) -> Result<bool> {
    let fits = |recovery: f64| (0.0..1.0).contains(&(recovery + shift));
    for group in groups {
        if !fits(group.curve.recovery_rate()) {
            return Ok(false);
        }
        for issuer in &group.issuers {
            if !fits(index.get_issuer_recovery(issuer)?) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Build a market with the recovery of every issuer in `groups` moved by
/// `shift` and each of their curves re-bootstrapped to its quotes.
fn market_with_issuer_shift(
    context: &MetricContext,
    tranche: &CdsTranche,
    index: &CreditIndexData,
    groups: &[&IssuerCurve],
    shift: f64,
) -> Result<MarketContext> {
    let terms = RecoveryReplayTerms::on_discount_curve(tranche.discount_curve_id.clone());
    let label = format!("CDS tranche '{}' Recovery01", tranche.id);
    let mut market = context.curves.as_ref().clone();
    let mut curves = index.issuer_credit_curves().cloned().unwrap_or_default();
    let mut recoveries = index.issuer_recovery_rates().cloned().unwrap_or_default();
    for group in groups {
        require_hazard_replay(group.curve.as_ref(), &label)?;
        let recalibrated = rebootstrap_hazard_at_recovery(
            context,
            &context.curves,
            Arc::clone(&group.curve),
            group.curve.recovery_rate() + shift,
            &terms,
            &label,
        )?;
        for issuer in &group.issuers {
            recoveries.insert(issuer.clone(), index.get_issuer_recovery(issuer)? + shift);
            curves.insert(issuer.clone(), Arc::clone(&recalibrated));
        }
        market.insert_mut(recalibrated)?;
    }
    let bumped_index = index
        .to_builder()
        .issuer_curves(curves)
        .issuer_recovery_rates(recoveries)
        .build()?;
    market.insert_credit_index(&tranche.credit_index_id, bumped_index)
}

/// PV change for a +0.01 recovery move of every issuer in `groups`: central
/// where both moves keep each recovery in range, one-sided at a bound.
fn issuer_recovery01(
    context: &MetricContext,
    tranche: &CdsTranche,
    index: &CreditIndexData,
    groups: &[&IssuerCurve],
) -> Result<f64> {
    let pv_at = |shift: f64| -> Result<f64> {
        let market = market_with_issuer_shift(context, tranche, index, groups, shift)?;
        Ok(tranche.value(&market, context.as_of)?.amount())
    };
    let base = context.base_value.amount();
    let up = can_shift(index, groups, RECOVERY_BUMP)?;
    let down = can_shift(index, groups, -RECOVERY_BUMP)?;
    match (up, down) {
        (true, true) => Ok((pv_at(RECOVERY_BUMP)? - pv_at(-RECOVERY_BUMP)?) / 2.0),
        (true, false) => Ok(pv_at(RECOVERY_BUMP)? - base),
        (false, true) => Ok(base - pv_at(-RECOVERY_BUMP)?),
        (false, false) => Err(Error::Validation(format!(
            "CDS tranche '{}' Recovery01: issuer recoveries span both bounds, so no common 0.01 move exists",
            tranche.id
        ))),
    }
}

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche = context.instrument_as::<CdsTranche>()?.clone();
        let original_index =
            crate::cds_tranche::CdsTranchePricer::for_tranche(&tranche, &context.curves)?
                .resolve_index(&tranche, &context.curves)?;
        if !original_index.has_issuer_curves() {
            let base_recovery = original_index.recovery_rate();
            return recovery01_fd(base_recovery, context.base_value.amount(), |recovery| {
                let bumped =
                    market_with_recovery(context, &tranche, original_index.as_ref(), recovery)?;
                Ok(tranche.value(&bumped, context.as_of)?.amount())
            });
        }

        let groups = issuer_curves(original_index.as_ref(), &tranche);
        let all: Vec<&IssuerCurve> = groups.values().collect();
        if all.is_empty() {
            return Ok(0.0);
        }
        let total = issuer_recovery01(context, &tranche, original_index.as_ref(), &all)?;
        let components = groups
            .iter()
            .map(|(curve_id, group)| {
                let value = if groups.len() == 1 {
                    total
                } else {
                    issuer_recovery01(context, &tranche, original_index.as_ref(), &[group])?
                };
                Ok((
                    MetricId::composite(&MetricId::Recovery01, &[curve_id.as_str()]),
                    value,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        context.computed.extend(components);
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::{BaseCorrelationCurve, HazardCurve};
    use std::sync::Arc;

    fn sample_index(
        with_per_issuer_recovery: bool,
        with_per_issuer_weight: bool,
    ) -> CreditIndexData {
        let base = time::macros::date!(2024 - 01 - 01);
        let hz = Arc::new(
            HazardCurve::builder("HZ-IDX")
                .base_date(base)
                .recovery_rate(0.40)
                .knots([(1.0, 0.02), (5.0, 0.025)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .build()
                .expect("hazard curve"),
        );
        let bc = Arc::new(
            BaseCorrelationCurve::builder("BC-IDX")
                .knots([(3.0, 0.30), (7.0, 0.35), (15.0, 0.45)])
                .build()
                .expect("base correlation"),
        );

        let mut issuer_curves = finstack_quant_core::FxHashMap::default();
        for i in 0..3 {
            let id = format!("ISS-{i}");
            issuer_curves.insert(id, Arc::clone(&hz));
        }

        let mut builder = CreditIndexData::builder()
            .num_constituents(3)
            .recovery_rate(0.40)
            .index_credit_curve(Arc::clone(&hz))
            .base_correlation_curve(Arc::clone(&bc))
            .issuer_curves(issuer_curves);

        if with_per_issuer_recovery {
            let mut rates = finstack_quant_core::FxHashMap::default();
            rates.insert("ISS-0".to_string(), 0.10);
            rates.insert("ISS-1".to_string(), 0.50);
            rates.insert("ISS-2".to_string(), 0.70);
            builder = builder.issuer_recovery_rates(rates);
        }

        if with_per_issuer_weight {
            let mut weights = finstack_quant_core::FxHashMap::default();
            weights.insert("ISS-0".to_string(), 0.50);
            weights.insert("ISS-1".to_string(), 0.30);
            weights.insert("ISS-2".to_string(), 0.20);
            builder = builder.issuer_weights(weights);
        }

        builder.build().expect("credit index")
    }

    #[test]
    fn recovery_rebuild_preserves_per_issuer_recovery_rates() {
        let original = sample_index(true, false);
        let bumped = original
            .to_builder()
            .recovery_rate(0.41)
            .build()
            .expect("rebuild");

        assert!((bumped.recovery_rate() - 0.41).abs() < 1e-12);

        // Per-issuer recovery overrides survive intact (this is the regression).
        assert!(
            bumped.issuer_recovery_rates().is_some(),
            "issuer_recovery_rates dropped"
        );
        let rates = bumped.issuer_recovery_rates().expect("rates present");
        assert!((rates.get("ISS-0").copied().expect("issuer input") - 0.10).abs() < 1e-12);
        assert!((rates.get("ISS-1").copied().expect("issuer input") - 0.50).abs() < 1e-12);
        assert!((rates.get("ISS-2").copied().expect("issuer input") - 0.70).abs() < 1e-12);
    }

    #[test]
    fn recovery_rebuild_preserves_per_issuer_weights() {
        let original = sample_index(false, true);
        let bumped = original
            .to_builder()
            .recovery_rate(0.39)
            .build()
            .expect("rebuild");

        assert!((bumped.recovery_rate() - 0.39).abs() < 1e-12);

        // Per-issuer weights survive intact (the second leg of the regression).
        assert!(bumped.issuer_weights().is_some(), "issuer_weights dropped");
        let weights = bumped.issuer_weights().expect("weights present");
        assert!((weights.get("ISS-0").copied().expect("issuer input") - 0.50).abs() < 1e-12);
        assert!((weights.get("ISS-1").copied().expect("issuer input") - 0.30).abs() < 1e-12);
        assert!((weights.get("ISS-2").copied().expect("issuer input") - 0.20).abs() < 1e-12);
    }

    #[test]
    fn recovery_rebuild_preserves_all_three_overrides_together() {
        let original = sample_index(true, true);
        let bumped = original
            .to_builder()
            .recovery_rate(0.42)
            .build()
            .expect("rebuild");

        assert!((bumped.recovery_rate() - 0.42).abs() < 1e-12);
        assert!(
            bumped.issuer_credit_curves().is_some(),
            "issuer_curves dropped"
        );
        assert!(
            bumped.issuer_recovery_rates().is_some(),
            "issuer_recovery_rates dropped"
        );
        assert!(bumped.issuer_weights().is_some(), "issuer_weights dropped");
        assert_eq!(bumped.num_constituents(), original.num_constituents());
    }

    #[test]
    fn recovery_rebuild_handles_homogeneous_index() {
        // Homogeneous (no per-issuer recovery/weight overrides) — must not
        // panic and must propagate the bumped recovery without inventing fields.
        let original = sample_index(false, false);
        let bumped = original
            .to_builder()
            .recovery_rate(0.45)
            .build()
            .expect("rebuild");

        assert!((bumped.recovery_rate() - 0.45).abs() < 1e-12);
        assert!(bumped.issuer_credit_curves().is_some());
        assert!(bumped.issuer_recovery_rates().is_none());
        assert!(bumped.issuer_weights().is_none());
    }
}
