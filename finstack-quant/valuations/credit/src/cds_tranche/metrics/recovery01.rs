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

use super::risk::{Estimate, endpoint};
use crate::cds::metrics::recovery01::recovery_stencil;
use crate::cds_tranche::CdsTranche;
use crate::cds_tranche::pricing::BaseProjection;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{CreditIndexData, HazardCurve};
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::sensitivities::cs01::require_hazard_replay;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::{
    RecoveryReplayTerms, rebootstrap_hazard_at_recovery,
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
    let label = format!("CDS tranche '{}' Recovery01", tranche.id);
    require_hazard_replay(original_index.index_credit_curve(), &label)?;
    let terms = RecoveryReplayTerms::on_discount_curve(
        context
            .recalibration_provider("recovery01")?
            .get_hazard_discount_curve_id(original_index.index_credit_curve())?,
    );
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

/// Build a market with the recovery of every issuer in `groups` moved by
/// `shift` and each of their curves re-bootstrapped to its quotes.
fn market_with_issuer_shift(
    context: &MetricContext,
    tranche: &CdsTranche,
    index: &CreditIndexData,
    groups: &[&IssuerCurve],
    shift: f64,
) -> Result<MarketContext> {
    let label = format!("CDS tranche '{}' Recovery01", tranche.id);
    let mut market = context.curves.as_ref().clone();
    let mut members = index
        .members()
        .cloned()
        .ok_or_else(|| Error::Validation("expected named credit pool".into()))?;
    for group in groups {
        require_hazard_replay(group.curve.as_ref(), &label)?;
        let terms = RecoveryReplayTerms::on_discount_curve(
            context
                .recalibration_provider("recovery01")?
                .get_hazard_discount_curve_id(&group.curve)?,
        );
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

fn recovery_risk(
    context: &MetricContext,
    tranche: &CdsTranche,
    recoveries: impl IntoIterator<Item = f64>,
    bump: impl Fn(f64) -> Result<MarketContext>,
) -> Result<Estimate> {
    let Some((up, down, width)) = recovery_stencil(recoveries)? else {
        return Estimate::bounded(0.0, 0.0, 0.0);
    };
    let seed = context.ext::<BaseProjection>();
    let value = |shift| {
        if shift == 0.0
            && let Some(base) = seed
        {
            let report = &base.0;
            return Estimate::scenario(
                tranche,
                report.raw_pv,
                report.projection_allowance + report.arithmetic_allowance,
            );
        }
        let market;
        let source = if shift == 0.0 {
            context.curves.as_ref()
        } else {
            market = bump(shift)?;
            &market
        };
        endpoint(
            tranche,
            source,
            context.as_of,
            &context.clone_pricer_dispatch(),
            seed,
        )
    };
    value(up)?.difference(value(down)?, width)
}

fn issuer_recovery01(
    context: &MetricContext,
    tranche: &CdsTranche,
    index: &CreditIndexData,
    groups: &[&IssuerCurve],
) -> Result<Estimate> {
    recovery_risk(
        context,
        tranche,
        groups.iter().map(|g| g.curve.recovery_rate()),
        |shift| market_with_issuer_shift(context, tranche, index, groups, shift),
    )
}

impl MetricCalculator for Recovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche = context.instrument_as::<CdsTranche>()?.clone();
        if super::residual_ended(&tranche, context.as_of)? {
            return Ok(Estimate::bounded(0.0, 0.0, 0.0)?.publish(context, &MetricId::Recovery01));
        }
        let original_index =
            crate::cds_tranche::CdsTranchePricer::for_tranche(&tranche, &context.curves)?
                .resolve_index(&tranche, &context.curves, context.as_of)?;
        if let Some(base_recovery) = original_index.recovery_rate() {
            let hazard = original_index.index_credit_curve();
            crate::cds::pricing::validate_hazard_terms(
                tranche.notional.currency(),
                base_recovery,
                hazard,
            )?;
            let risk = recovery_risk(context, &tranche, [base_recovery], |shift| {
                market_with_recovery(
                    context,
                    &tranche,
                    original_index.as_ref(),
                    base_recovery + shift,
                )
            })?;
            let key = MetricId::composite(&MetricId::Recovery01, &[hazard.id().as_str()]);
            let value = risk.publish(context, &key);
            context.computed.insert(key, value);
            return Ok(risk.publish(context, &MetricId::Recovery01));
        }

        let groups = issuer_curves(original_index.as_ref(), &tranche);
        for group in groups.values() {
            for issuer in &group.issuers {
                crate::cds::pricing::validate_hazard_terms(
                    tranche.notional.currency(),
                    original_index.get_issuer_recovery(issuer)?,
                    &group.curve,
                )?;
            }
        }
        let all: Vec<&IssuerCurve> = groups.values().collect();
        if all.is_empty() {
            return Err(Error::Validation(
                "live recovery risk requires a surviving issuer".into(),
            ));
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
        for (key, risk) in components {
            let value = risk.publish(context, &key);
            context.computed.insert(key, value);
        }
        Ok(total.publish(context, &MetricId::Recovery01))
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
