//! Period bucketing of hedge-swap flows for the simulation engine.
//!
//! The swap schedules are projected once per simulation run from the market
//! context (they do not depend on path randomness) and bucketed per payment
//! period: a net receipt joins interest proceeds, a net payment becomes a
//! `SwapCounterparty` fee recipient in the period waterfall.

use super::state::SimulationState;
use crate::structured_credit::types::StructuredCredit;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

use crate::structured_credit::types::{SwapNotional, SwapPriority};
use finstack_quant_cashflows::CashflowScheduleSource;
use std::collections::BTreeMap;

/// One hedge swap's projected net flows, keyed by payment date.
#[derive(Debug, Clone)]
pub(super) struct HedgeSchedule {
    /// Recipient id used for the swap's payments (`swap_{n}`).
    pub(super) id: String,
    /// Fee tier the payments rank in.
    pub(super) priority: SwapPriority,
    /// Notional the flows track.
    pub(super) notional: SwapNotional,
    /// The swap's contractual notional, the denominator of the rescaling.
    pub(super) contractual_notional: f64,
    /// Net flow per payment date from the deal's side (receipts positive).
    pub(super) flows: Vec<(Date, f64)>,
}

/// Project every hedge swap's net flows from the market context.
pub(super) fn hedge_schedules(
    instrument: &StructuredCredit,
    context: &MarketContext,
    as_of: Date,
) -> Result<Vec<HedgeSchedule>> {
    let deal_currency = instrument.pool.get_currency();
    instrument
        .hedge_swaps
        .iter()
        .enumerate()
        .map(|(index, hedge)| {
            let schedule = hedge.swap.raw_cashflow_schedule(context, as_of)?;
            let mut by_date: BTreeMap<Date, f64> = BTreeMap::new();
            for flow in schedule.get_flows() {
                if matches!(flow.get_kind(), CFKind::Notional) {
                    continue;
                }
                let flow_currency = flow.get_amount().currency();
                if flow_currency != deal_currency {
                    return Err(finstack_quant_core::Error::CurrencyMismatch {
                        expected: deal_currency,
                        actual: flow_currency,
                    });
                }
                *by_date.entry(flow.get_date()).or_insert(0.0) += flow.get_amount().amount();
            }
            Ok(HedgeSchedule {
                id: format!("swap_{}", index + 1),
                priority: hedge.priority,
                notional: hedge.notional.clone(),
                contractual_notional: hedge.swap.notional.amount(),
                flows: by_date.into_iter().collect(),
            })
        })
        .collect()
}

/// A period's hedge cash: receipts that join interest proceeds and payments
/// owed to the counterparties, each with its fee-tier priority.
pub(super) struct PeriodHedgeFlows {
    pub(super) receipts: Money,
    pub(super) payments: Vec<(String, Money, SwapPriority)>,
}

/// Bucket the swap flows dated in `(period_start, pay_date]` preserving exact
/// per-settlement-date netting without netting unrelated settlement dates
/// against one another (Record 10 item 5).
pub(super) fn period_hedge_flows(
    state: &SimulationState,
    period_start: Date,
    pay_date: Date,
) -> Result<PeriodHedgeFlows> {
    let mut receipts = Money::from((0_i64, state.currency));
    let mut payments = Vec::new();
    for schedule in &state.hedge_schedules {
        let tracked = match &schedule.notional {
            SwapNotional::Contractual => schedule.contractual_notional,
            SwapNotional::TranchePar(id) => state
                .tranche_balances
                .get(id.as_str())
                .map_or(0.0, Money::amount),
            SwapNotional::PoolPar => state.pool_outstanding.amount(),
        };
        let scale = if schedule.contractual_notional > 0.0 {
            (tracked / schedule.contractual_notional).max(0.0)
        } else {
            0.0
        };
        // Net only flows sharing the same contractual settlement date; distinct
        // settlement dates inside a deal period keep their own receipt/payment
        // direction instead of silently offsetting across dates.
        for &(flow_date, amount) in schedule
            .flows
            .iter()
            .filter(|(date, _)| *date > period_start && *date <= pay_date)
        {
            let scaled = amount * scale;
            if scaled > 0.0 {
                receipts =
                    receipts.checked_add(Money::from_model_value(scaled, state.currency)?)?;
            } else if scaled < 0.0 {
                let id = if flow_date == pay_date {
                    schedule.id.clone()
                } else {
                    format!("{}_{}", schedule.id, flow_date)
                };
                payments.push((
                    id,
                    Money::from_model_value(-scaled, state.currency)?,
                    schedule.priority,
                ));
            }
        }
    }
    Ok(PeriodHedgeFlows { receipts, payments })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::types::HedgeSwap;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_valuations_rates::irs::InterestRateSwap;
    use time::Month;

    #[test]
    fn hedge_schedules_rejects_foreign_currency_swap_flows() {
        use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
        let as_of = Date::from_calendar_date(2023, Month::December, 28).expect("date");
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.70)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .day_count(DayCount::Act365F)
            .build()
            .expect("discount curve");
        let fwd = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(as_of)
            .index_tenor(finstack_quant_core::dates::Tenor::quarterly())
            .knots([(0.0, 1.0), (10.0, 0.70)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .day_count(DayCount::Act360)
            .build()
            .expect("forward curve");
        let market = MarketContext::new()
            .insert(disc)
            .expect("insert disc")
            .insert(fwd)
            .expect("insert fwd");

        let mut deal = StructuredCredit::example().expect("example deal");
        deal.pool.currency = Currency::EUR;
        deal.hedge_swaps.push(HedgeSwap {
            swap: InterestRateSwap::example().expect("example swap"),
            notional: SwapNotional::Contractual,
            priority: SwapPriority::SeniorFee,
        });

        let err = hedge_schedules(&deal, &market, as_of)
            .expect_err("foreign-currency swap flows must fail closed");
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::EUR,
                    actual: Currency::USD,
                }
            ),
            "expected CurrencyMismatch(EUR, USD), got {err:?}"
        );
    }
}
