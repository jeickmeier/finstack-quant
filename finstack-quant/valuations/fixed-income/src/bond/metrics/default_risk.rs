//! Recovery01 and jump-to-default on a hazard-priced bond.
//!
//! The hazard kernels (`hazard_rate`, and `rates_credit` for a bond with
//! exercise rights) take recovery from the hazard curve named by
//! `credit_curve_id` and apply it as fractional recovery of par: a default pays
//! `R` times the outstanding principal, with no accrued interest. Both metrics
//! use that source and that claim. Neither applies under any other model, where
//! default is not priced, and asking for one there is an error rather than a zero.
//!
//! A bond's notional must be positive, so a bond is always the holder's long
//! position; a short is a position with negative quantity, which scales both
//! metrics and so flips their signs.

use super::risk_view::{active_model_consumes_credit, with_bond_risk_view};
use crate::bond::Bond;
use crate::bond::pricing::tree::lsmc;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::{
    hazard_recovery01, recovery_stencil,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::ModelKey;

/// The hazard curve of a hazard-priced bond, or the error saying it is not one.
fn hazard_curve_id(
    context: &MetricContext,
    bond: &Bond,
    metric: &str,
) -> finstack_quant_core::Result<CurveId> {
    match &bond.credit_curve_id {
        Some(id) if active_model_consumes_credit(context, bond) => Ok(id.clone()),
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "{metric} for bond '{}' requires hazard pricing: a credit_curve_id and the \
             'hazard_rate' or 'rates_credit' model (active model '{}')",
            bond.id.as_str(),
            super::active_model(context, bond).as_str()
        ))),
    }
}

/// Reprice `bond` on `market` through the selected model.
fn reprice_on(
    context: &MetricContext,
    bond: &Bond,
    model: ModelKey,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    if context.pricing_model().is_some() {
        context.reprice_instrument_raw(bond, market, as_of)
    } else {
        bond.price_for_model_raw(model, market, as_of)
    }
}

/// Decompose raw holder value `H_0 = H_terminated + H_surviving` for immediate
/// jump-to-default (VALUATIONS-BONDS-17 §6).
///
/// Promised default-contingent coupons, principal, and detached defaultable
/// claims belong in `H_terminated` (terminated by immediate default). Legally
/// default-independent rights (`CFKind::Fee` unconditional receipts present
/// in the holder schedule after `as_of`, discounted risk-free) remain in
/// `H_surviving` and survive into `H_default = R * N_rec + H_surviving`.
fn decompose_jtd_holder_claim(
    bond: &Bond,
    schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
    curves: &MarketContext,
    as_of: Date,
    h_total: f64,
) -> finstack_quant_core::Result<(f64, f64)> {
    use finstack_quant_core::cashflow::CFKind;

    let mut h_surviving = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut has_unconditional_fee = false;
    for cf in schedule.get_flows() {
        if cf.get_date() > as_of && cf.get_kind() == CFKind::Fee {
            has_unconditional_fee = true;
            break;
        }
    }
    if has_unconditional_fee {
        let disc = curves.get_discount(&bond.discount_curve_id)?;
        for cf in schedule.get_flows() {
            if cf.get_date() > as_of && cf.get_kind() == CFKind::Fee {
                let df = disc.df_between_dates(as_of, cf.get_date())?;
                h_surviving.add(cf.get_amount().amount() * df)?;
            }
        }
    }
    let surviving = h_surviving.get_total()?;
    let terminated = h_total - surviving;
    Ok((terminated, surviving))
}

/// `recovery01`: PV change in currency per +1% (0.01 absolute) move in the
/// hazard curve's recovery rate, from the holder's perspective.
///
/// A central finite difference of the full PV at `R ± 0.01`, one-sided at a
/// bound. As for a CDS, the curve is re-bootstrapped to the same par spreads at
/// the bumped recovery, which raises its hazard rates as recovery rises and
/// offsets most of the gain: at 250bp flat spreads and 40% recovery, a 5%
/// five-year bond on $1mm has 8.03, and a premium bond's figure is negative. A
/// hand-built curve has no quotes to hold and is an error. A quoted bond is
/// held at the spread that makes the default model match its quote, as for CS01.
/// Under `RatesCredit`, captures paired LSMC estimators, enforces
/// `mc_target_ci_half_width` when set, and publishes `recovery01_ci_half_width`
/// (VALUATIONS-BONDS-17 §4).
pub(super) struct BondRecovery01Calculator;

impl MetricCalculator for BondRecovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let hazard_id = {
            let bond: &Bond = context.instrument_as()?;
            hazard_curve_id(context, bond, "recovery01")?
        };
        let (sensitivity, ci_half_width) = with_bond_risk_view(context, |context| {
            let bond: &Bond = context.instrument_as()?;
            let model = super::active_model(context, bond);
            let as_of = context.as_of;
            let target_ci = bond
                .instrument_pricing_overrides
                .model_config
                .mc_target_ci_half_width;
            let curve_recovery = context
                .curves
                .get_hazard(hazard_id.as_str())?
                .recovery_rate();
            let width_points = recovery_stencil([curve_recovery])?
                .map(|(_, _, width)| width)
                .unwrap_or(2.0);
            let captured = std::cell::RefCell::new(Vec::<(f64, Option<Vec<f64>>)>::new());
            let sensitivity = hazard_recovery01(
                context,
                hazard_id.as_str(),
                bond.discount_curve_id.clone(),
                None,
                "Bond Recovery01",
                |market, _| {
                    let (pv, est) = lsmc::capture_estimators(|| {
                        reprice_on(context, bond, model, market, as_of)
                    })?;
                    captured.borrow_mut().push((pv, est));
                    Ok(pv)
                },
            )?;
            let legs = captured.into_inner();
            let ci = if legs.len() == 2 {
                let scale = 1.0 / width_points;
                match (&legs[0].1, &legs[1].1) {
                    (Some(up), Some(down)) => Some(
                        lsmc::paired_difference(up, down, scale, target_ci, "bond_recovery01")?
                            .ci_half_width,
                    ),
                    (Some(up), None) => {
                        let down = vec![legs[1].0; up.len()];
                        Some(
                            lsmc::paired_difference(
                                up,
                                &down,
                                scale,
                                target_ci,
                                "bond_recovery01",
                            )?
                            .ci_half_width,
                        )
                    }
                    (None, Some(down)) => {
                        let up = vec![legs[0].0; down.len()];
                        Some(
                            lsmc::paired_difference(
                                &up,
                                down,
                                scale,
                                target_ci,
                                "bond_recovery01",
                            )?
                            .ci_half_width,
                        )
                    }
                    (None, None) => None,
                }
            } else {
                None
            };
            Ok((sensitivity, ci))
        })?;
        if let Some(ci) = ci_half_width {
            context.insert_computed(MetricId::custom("recovery01_ci_half_width"), ci)?;
        }
        Ok(sensitivity)
    }
}

/// `jump_to_default`: value on immediate default less current value, in currency,
/// for the whole notional, from the holder's perspective.
///
/// ```text
/// H_0 = H_terminated + H_surviving
/// H_default = R × outstanding principal(as_of) + H_surviving
/// jump_to_default = H_default − H_0 = R × outstanding principal(as_of) − H_terminated
/// ```
///
/// The value on default is what the hazard kernel pays: `R` of the curve times
/// the outstanding principal after events on `as_of`, without accrued interest,
/// plus any default-independent surviving rights `H_surviving`
/// (VALUATIONS-BONDS-17 §6).
pub(super) struct BondJumpToDefaultCalculator;

impl MetricCalculator for BondJumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let (hazard_id, quote_center) = {
            let bond: &Bond = context.instrument_as()?;
            let hazard_id = hazard_curve_id(context, bond, "jump_to_default")?;
            let model = super::active_model(context, bond);
            let quote_center = if bond
                .instrument_pricing_overrides
                .market_quotes
                .has_price_driver()
                && bond
                    .instrument_pricing_overrides
                    .market_quotes
                    .quoted_oas
                    .is_none()
            {
                let quote_ctx = crate::bond::pricing::settlement::QuoteDateContext::new(
                    bond,
                    &context.curves,
                    context.as_of,
                )?;
                let dirty_at_quote =
                    crate::bond::pricing::quote_conversions::settlement_dirty_from_quote_overrides(
                        bond,
                        &context.curves,
                        context.as_of,
                        model,
                        None,
                    )?
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation(
                            "jump_to_default quote driver produced no dirty price".into(),
                        )
                    })?;
                Some(crate::bond::pricing::settlement::quote_dirty_at_as_of(
                    bond,
                    &context.curves,
                    context.as_of,
                    quote_ctx.quote_date,
                    dirty_at_quote,
                )?)
            } else {
                None
            };
            (hazard_id, quote_center)
        };
        let recovery = context.curves.get_hazard(&hazard_id)?.recovery_rate();
        if !recovery.is_finite() || !(0.0..=1.0).contains(&recovery) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "jump_to_default requires recovery rate in [0, 1], got {recovery}"
            )));
        }
        let (principal, h_terminated) = with_bond_risk_view(context, |context| {
            let bond: &Bond = context.instrument_as()?;
            let model = super::active_model(context, bond);
            let schedule = bond.full_cashflow_schedule(&context.curves, context.as_of)?;
            let path = crate::bond::pricing::settlement::recovery_principal_path(&schedule)?;
            let principal = crate::balance_path::balance_on(
                &path,
                context.as_of,
                schedule
                    .get_opening()
                    .ok_or_else(|| {
                        finstack_quant_core::Error::Validation("tracked principal required".into())
                    })?
                    .balance,
            )
            .amount();
            // Raw unrounded holder center `H_0 = H_terminated + H_surviving`
            // (VALUATIONS-BONDS-17 §6).
            let h_total = match quote_center {
                Some(center) => center,
                None => reprice_on(context, bond, model, &context.curves, context.as_of)?,
            };
            let (h_terminated, _h_surviving) = decompose_jtd_holder_claim(
                bond,
                &schedule,
                &context.curves,
                context.as_of,
                h_total,
            )?;
            Ok((principal, h_terminated))
        })?;
        Ok(recovery * principal - h_terminated)
    }
}
