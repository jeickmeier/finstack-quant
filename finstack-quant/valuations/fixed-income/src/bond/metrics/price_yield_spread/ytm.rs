//! Yield-to-maturity calculators (Street and Moosmüller compounding).
//!
use super::embedded_option_value::{held_at_oas, straight_bond};
use super::quote_date_dirty_target;
use crate::bond::Bond;
use crate::bond::metrics::{active_model, reprice_selected};
use crate::bond::pricing::quote_conversions::YieldCompounding;
use crate::bond::pricing::settlement::QuoteDateContext;
use crate::bond::pricing::ytm_solver::{YtmPricingSpec, solve_bond_ytm, solve_ytm_timed};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Calculates yield to maturity (YTM) for bonds under one compounding
/// convention.
///
/// YTM is defined here as the internal rate of return that equates the present
/// value of **all projected future cashflows** to the current dirty market
/// price (quoted clean price plus accrued interest at the **quote date**).
/// `Ytm` and `OptionFreeYtm` use the same street convention and maturity
/// flows. Only the price target differs when the bond has exercise rights.
/// `MoosmullerYtm` uses [`YieldCompounding::Moosmuller`], which solves the
/// schedule-aware equation
///
/// ```text
/// PV = 1/(1 + y*w) * [CF_1 + Σ_{k≥2} CF_k / (1 + y/f)^{k-1}]
/// ```
///
/// # Quote-Date Convention
///
/// YTM is computed relative to the **quote date** (settlement date when
/// `settlement_days` is set, otherwise `as_of`):
/// - Accrued interest is computed at the quote date
/// - Cashflows before the quote date are excluded
/// - Time to each cashflow is measured from the quote date
///
/// This matches market convention where bond quotes are settlement-date quotes.
///
/// # Applicability
///
/// - **Primary use**: plain-vanilla **fixed-rate bullet bonds**, where YTM has
///   the usual market interpretation (coupon-like yield for comparison).
/// - **Other cashflow specs**: for floating-rate, amortizing, or custom
///   cashflow structures, this calculator still solves a well-defined IRR off
///   the full discounted cashflow schedule. The resulting YTM is a
///   **cashflow-implied yield**, but it is **not** the market-standard quote
///   for FRNs (where **discount margin** is preferred) and may have less direct
///   interpretation for exotic structures.
///
/// Implementation detail: the `coupon_rate` field in `YtmPricingSpec` is used
/// only as a **solver hint / initial guess**. For non-fixed `CashflowSpec`
/// variants this is set to `0.0`, but the solved YTM is fully determined by
/// the explicit projected cashflows and the target price, not by this hint.
///
/// # Dependencies
///
/// The option-free price uses the same OAS as the embedded option value.
pub(crate) enum YtmCalculator {
    /// Use the original bond's settlement price.
    Bond(YieldCompounding),
    /// Use the straight bond's settlement price at the original bond's OAS.
    OptionFree,
}

impl MetricCalculator for YtmCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let mut spec = YtmPricingSpec {
            day_count: bond.cashflow_spec.day_count(),
            notional: bond.notional,
            coupon_rate: bond.cashflow_spec.plain_fixed_rate()?.unwrap_or(0.0),
            compounding: match self {
                Self::Bond(compounding) => *compounding,
                Self::OptionFree => YieldCompounding::Street,
            },
            frequency: bond.cashflow_spec.frequency(),
        };
        let discount_curve_id = bond.discount_curve_id.to_owned();

        let schedule_bond: &Bond = context
            .ext::<crate::bond::metrics::dv01::BondRateView>()
            .map_or(bond, |view| view.base_or_clone(bond));

        // Compute quote-date context and entitled flows in a single pass
        // (or zero schedule rebuilds when `BondRateView` was already seeded).
        let (quote_ctx, flows_opt) = if context.cashflows.is_none() {
            let (ctx, flows) = QuoteDateContext::new_with_entitled_flows(
                schedule_bond,
                &context.curves,
                context.as_of,
            )?;
            (ctx, Some(flows))
        } else {
            (
                QuoteDateContext::new(schedule_bond, &context.curves, context.as_of)?,
                None,
            )
        };

        let target = if matches!(self, Self::OptionFree) && bond.has_exercise_rights() {
            // Resolve the model and spread before removing the exercise rights.
            // Value at `as_of` when the curve covers `as_of`, retaining
            // settlement-origin only when a vendor curve starts after `as_of`
            // (Owner Decision #29 Part 3).
            let model = active_model(context, bond);
            let straight = straight_bond(held_at_oas(bond.clone(), context)?);
            if quote_ctx.quote_date > context.as_of
                && QuoteDateContext::curve_starts_after_as_of(
                    &straight,
                    model,
                    &context.curves,
                    context.as_of,
                )
            {
                let market = quote_ctx.vendor_settlement_origin_market(
                    &straight,
                    &context.curves,
                    context.as_of,
                )?;
                reprice_selected(context, &straight, model, &market, quote_ctx.quote_date)?
            } else {
                let pv_as_of =
                    reprice_selected(context, &straight, model, &context.curves, context.as_of)?;
                crate::bond::pricing::settlement::model_dirty_at_quote_date_for_model(
                    &straight,
                    model,
                    &context.curves,
                    context.as_of,
                    quote_ctx.quote_date,
                    pv_as_of,
                )?
            }
        } else {
            quote_date_dirty_target(schedule_bond, context, &quote_ctx)?
        };
        let dirty = Money::from_model_value(target, spec.notional.currency())?;

        if let Some(flows) = flows_opt {
            context.cashflows = Some(flows);
            context.discount_curve_id = Some(discount_curve_id);
            context.day_count = Some(spec.day_count);
        }
        if matches!(spec.compounding, YieldCompounding::Street) {
            let timing = super::super::register::maturity_timing(context, quote_ctx.quote_date)?;
            spec.compounding = timing.compounding;
            return solve_ytm_timed(&timing.timed, dirty, spec);
        }
        solve_bond_ytm(
            context.instrument_as()?,
            context.require_cashflows()?,
            quote_ctx.quote_date,
            dirty,
            spec,
        )
    }
}
