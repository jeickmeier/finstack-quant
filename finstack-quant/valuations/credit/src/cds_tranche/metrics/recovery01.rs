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
        .homogeneous(original_index.num_constituents(), new_recovery)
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
    for (issuer, member) in index.members().into_iter().flatten() {
        let curve = &member.curve;
        if member.weight == 0.0 || exited.contains(issuer.as_str()) {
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
    let mut members = index
        .members()
        .cloned()
        .ok_or_else(|| Error::Validation("expected named credit pool".into()))?;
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
            let member = members
                .get_mut(issuer)
                .ok_or_else(|| Error::Validation(format!("missing member {issuer}")))?;
            member.recovery_rate += shift;
            member.curve = Arc::clone(&recalibrated);
        }
        market.insert_mut(recalibrated)?;
    }
    let bumped_index = index.to_builder().named(members).build()?;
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
        if let Some(base_recovery) = original_index.recovery_rate() {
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

    #[test]
    fn member_recovery_change_preserves_weights_and_other_members() {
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

        use finstack_quant_core::market_data::term_structures::CreditMember;
        let index = CreditIndexData::builder()
            .index_credit_curve(Arc::clone(&hz))
            .base_correlation_curve(bc)
            .named([
                (
                    "A".into(),
                    CreditMember {
                        curve: Arc::clone(&hz),
                        weight: 0.3,
                        recovery_rate: 0.1,
                    },
                ),
                (
                    "B".into(),
                    CreditMember {
                        curve: Arc::clone(&hz),
                        weight: 0.7,
                        recovery_rate: 0.5,
                    },
                ),
            ])
            .build()
            .unwrap();
        let mut members = index.members().unwrap().clone();
        members.get_mut("A").unwrap().recovery_rate = 0.11;
        let bumped = index.to_builder().named(members).build().unwrap();
        assert_eq!(bumped.get_issuer_weight("A").unwrap(), 0.3);
        assert_eq!(bumped.get_issuer_weight("B").unwrap(), 0.7);
        assert_eq!(bumped.get_issuer_recovery("A").unwrap(), 0.11);
        assert_eq!(bumped.get_issuer_recovery("B").unwrap(), 0.5);
        assert_eq!(index.get_issuer_recovery("A").unwrap(), 0.1);
        assert!(Arc::ptr_eq(bumped.get_issuer_curve("A").unwrap(), &hz));
        assert_eq!(bumped.recovery_rate(), None);
    }
}
