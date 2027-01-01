//! Bond carry decomposition via direct horizon settlement-yield repricing
//! `VY = Y_H = F_H * Q_H(y) + Δ_H` (VALUATIONS-BONDS-19 §4–§5).

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::{
    YieldCompounding, bond_flow_times, moosmuller_flow_times, price_from_ytm_timed_with_anchor,
    street_flow_times,
};
use crate::bond::pricing::settlement::{QuoteDateContext, quote_dirty_at_as_of};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_valuations_core::metrics::sensitivities::theta::{
    calculate_theta_date, rolled_value, theta_period,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, collect_period_cash,
};
use std::borrow::Cow;

/// Bond carry decomposition calculator wired directly to
/// [`horizon_constant_yield_value`] (`VY = Y_H`, `pull_to_par = VY - base_pv +
/// principal_cash`, `roll_down = curved_pv - VY`), replacing the approximate
/// `1.0 / df` yield-clock shortcut (VALUATIONS-BONDS-19 §4–§5).
pub(crate) struct BondCarryDecompositionCalculator;

impl MetricCalculator for BondCarryDecompositionCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let expiry_date = context
            .instrument
            .last_payment_date(&context.curves, context.as_of)?;
        let period = theta_period(context);

        let rolled_date = calculate_theta_date(context.as_of, period, expiry_date)?;
        let period_days = (rolled_date - context.as_of).whole_days().max(0) as f64;
        context.insert_computed(MetricId::CarryPeriodDays, period_days)?;

        if rolled_date <= context.as_of {
            context.insert_computed(MetricId::CouponIncome, 0.0)?;
            context.insert_computed(MetricId::FundingCost, 0.0)?;
            return Ok(0.0);
        }

        let base_pv = context.base_value.amount();
        let base_currency = context.base_value.currency();
        let start_date = context.as_of;
        let cash = collect_period_cash(
            context.instrument.as_ref(),
            &context.curves,
            start_date,
            rolled_date,
            base_currency,
        )?;
        let coupon_income = cash.income.amount();
        let principal_cash = cash.total.checked_sub(cash.income)?.amount();

        let held_market = context
            .fixings_held_market(rolled_date)?
            .condition_from(start_date, rolled_date)?;
        let model = context
            .pricing_model()
            .unwrap_or_else(|| context.instrument.default_model());
        let curved_pv = rolled_value(
            context.instrument.as_ref(),
            context.curves.as_ref(),
            &held_market,
            start_date,
            rolled_date,
            model,
            &|inst, mkt, d| context.reprice_instrument_money(inst, mkt, d),
        )?
        .amount();
        let total_pv_change = curved_pv - base_pv;
        let gross_carry = cash.total.amount() + total_pv_change;
        let funding_cost = compute_bond_funding_cost(context, rolled_date)?;
        let carry_total = gross_carry - funding_cost;

        context.insert_computed(MetricId::CouponIncome, coupon_income)?;
        context.insert_computed(MetricId::FundingCost, funding_cost)?;

        if let Some(&ytm) = context.computed.get(&MetricId::Ytm)
            && ytm.is_finite()
        {
            let bond: &Bond = context.instrument_as()?;
            let compounding = bond
                .yield_risk_compounding
                .unwrap_or(YieldCompounding::Street);
            let vy =
                horizon_constant_yield_value(bond, &held_market, rolled_date, ytm, compounding)?;
            let pull_to_par = vy - base_pv + principal_cash;
            let roll_down = curved_pv - vy;
            context.insert_computed(MetricId::PullToPar, pull_to_par)?;
            context.insert_computed(MetricId::RollDown, roll_down)?;
        }

        Ok(carry_total)
    }

    fn dependencies(&self) -> &[MetricId] {
        static DEPS: &[MetricId] = &[MetricId::Ytm];
        DEPS
    }

    fn optional_dependencies<'a>(&'a self, _context: &MetricContext) -> Cow<'a, [MetricId]> {
        Cow::Borrowed(self.dependencies())
    }
}

/// Compute explicit funding charge `F = B * (1 / D_f(as_of, rolled_date) - 1)`.
fn compute_bond_funding_cost(context: &MetricContext, rolled_date: Date) -> Result<f64> {
    let Some(funding_amount) = context
        .get_metric_pricing_overrides()
        .and_then(|o| o.carry_funding_amount)
    else {
        return Ok(0.0);
    };
    if funding_amount.currency() != context.base_value.currency() {
        return Err(finstack_quant_core::Error::CurrencyMismatch {
            expected: context.base_value.currency(),
            actual: funding_amount.currency(),
        });
    }
    let repo_curve_id = context.instrument.repo_curve_id().ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "Carry funding amount supplied for '{}' without a repo/funding curve",
            context.instrument.id()
        ))
    })?;
    let funding_curve = context.curves.get_discount(repo_curve_id.as_str())?;
    let horizon_df = funding_curve.df_between_dates(context.as_of, rolled_date)?;
    if !horizon_df.is_finite() || horizon_df <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Carry funding discount factor must be finite and positive, got {horizon_df}"
        )));
    }
    Ok(funding_amount.amount() * (1.0 / horizon_df - 1.0))
}

/// Direct horizon settlement-yield repricing `VY = Y_H = F_H * Q_H(y) + Δ_H`
/// under the elected BONDS-10 dirty-price law (VALUATIONS-BONDS-19 §4–§5).
///
/// Reprices the bond at `rolled_date` holding the opening yield `ytm` constant
/// using the actual horizon settlement date, buyer-entitled cashflows, and
/// quote branch (including Street's final-period simple rule and Moosmüller's
/// contractual anchor `w`), returning `0.0` at a proved extinguished terminal
/// cut where no remaining holder rights exist.
///
/// # Arguments
///
/// * `bond` - Bond whose contractual schedule and settlement conventions govern
///   the horizon repricing.
/// * `market` - Market context supplying curves and any required fixings.
/// * `rolled_date` - Closing horizon valuation date `H`.
/// * `ytm` - Held annual opening yield as a decimal rate.
/// * `compounding` - Elected BONDS-10 yield compounding convention.
///
/// # Errors
///
/// Returns a validation or market-lookup error when schedule generation,
/// settlement carry, or yield discounting fails.
pub fn horizon_constant_yield_value(
    bond: &Bond,
    market: &MarketContext,
    rolled_date: Date,
    ytm: f64,
    compounding: YieldCompounding,
) -> Result<f64> {
    let quote_ctx = QuoteDateContext::new(bond, market, rolled_date)?;
    let entitled = quote_ctx.entitled_flows(bond, market, rolled_date)?;
    let has_future_cash = entitled.iter().any(|(d, _)| *d > quote_ctx.quote_date);
    if !has_future_cash {
        return Ok(0.0);
    }
    let frequency = bond.cashflow_spec.frequency();
    let (timed, eff_compounding, moosmuller_w) = match compounding {
        YieldCompounding::Street => {
            let (t, c) = street_flow_times(bond, &entitled, quote_ctx.quote_date)?;
            (t, c, None)
        }
        YieldCompounding::Moosmuller => {
            let (t, w) = moosmuller_flow_times(bond, &entitled, quote_ctx.quote_date)?;
            (t, YieldCompounding::Moosmuller, Some(w))
        }
        other @ YieldCompounding::Rate(_) => (
            bond_flow_times(bond, &entitled, quote_ctx.quote_date)?,
            other,
            None,
        ),
    };
    let q_h =
        price_from_ytm_timed_with_anchor(&timed, frequency, ytm, eff_compounding, moosmuller_w)?;
    quote_dirty_at_as_of(bond, market, rolled_date, quote_ctx.quote_date, q_h)
}

#[cfg(test)]
#[path = "tests/carry.rs"]
mod tests;
