//! XIRR metrics: to-maturity and to-worst-exit.
//!
//! XIRR is the annual return of a purchase of the bond that settles today. It
//! follows the Bloomberg yield convention: the buyer pays the invoice price
//! (clean price plus accrued interest) on the bond's settlement date and
//! receives the cash flows a holder from that date is entitled to. The rate is
//! core XIRR's effective annual rate on its fixed ACT/365F clock (record
//! CORE-CONVENTIONS-017 #3), so it differs from the street yield `ytm` only by
//! annual compounding and by timing payments on their actual dates.
//!
//! # Not the return-floor basis
//!
//! A return floor is a contractual term measured from the issue date at the
//! issue price. `lower_return_floor` and the `moic` metrics keep that basis;
//! these metrics do not verify a floor. The floor's guarantee is checked on
//! dated redemptions in `bond/pricing/tests/return_floor.rs`.
//!
//! # Cashflow sign convention
//!
//! - `(settlement_date, -invoice_price)` is the initial outflow.
//! - All later flows received by the holder are inflows.

use crate::bond::Bond;
use crate::bond::metrics::price_yield_spread::settlement_dirty;
use crate::bond::pricing::quote_conversions::workout_cashflow_paths;
use crate::bond::pricing::settlement::QuoteDateContext;
use finstack_quant_core::cashflow::xirr;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// XIRR of a purchase settling today and held to maturity.
///
/// The path is `[(settlement_date, -dirty_price), (d1, c1), …]`, where
/// `dirty_price` is the `dirty_price` metric: the quoted price with accrued
/// interest at settlement, or the model price at settlement without a quote.
/// A coupon the settlement date is ex-dividend for is not received.
///
/// # Returns
///
/// Effective annual rate as a decimal (e.g., `0.10` = 10 %).
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond`, the price or cashflows
/// cannot be computed, or the XIRR solver finds no rate.
pub(crate) struct XirrCalculator;

impl MetricCalculator for XirrCalculator {
    fn calculate(&self, ctx: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = ctx.instrument_as()?;
        let (quote, flows) =
            QuoteDateContext::new_with_entitled_flows(bond, &ctx.curves, ctx.as_of)?;
        let mut path = vec![(quote.quote_date, -settlement_dirty(ctx)?)];
        path.extend(
            flows
                .iter()
                .filter(|(date, _)| *date > quote.quote_date)
                .map(|(date, amount)| (*date, amount.amount())),
        );
        xirr(&path)
    }
}

/// Lowest XIRR of a purchase settling today over every exit the `ytw` metric
/// walks: each call and put from the settlement date, and maturity.
///
/// Return-floor protection is first lowered into the call schedule. Unlike
/// `ytw`, a bond with exercise rights and no quote is measured at its model
/// price.
///
/// An exit on the settlement date has no holding period. It is ignored when it
/// pays at least the purchase price. When it pays less, the annual rate has
/// the limit `-1.0`, which is also returned when a loss over a few days
/// annualizes to -100 % within `f64` precision.
///
/// # Errors
///
/// Returns an error if the instrument is not a `Bond`, the effective bond or
/// its exits cannot be derived, or any exit has no XIRR.
pub(crate) struct XirrToWorstCalculator;

impl MetricCalculator for XirrToWorstCalculator {
    fn calculate(&self, ctx: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = ctx.instrument_as()?;
        let (quote, flows) =
            QuoteDateContext::new_with_entitled_flows(bond, &ctx.curves, ctx.as_of)?;
        let dirty = settlement_dirty(ctx)?;
        let effective = bond.effective_for_pricing(&ctx.curves, ctx.as_of)?;
        let schedule = effective.full_cashflow_schedule(&ctx.curves, ctx.as_of)?;
        let paths =
            workout_cashflow_paths(&effective, &ctx.curves, &flows, quote.quote_date, &schedule)?;

        let mut worst: Option<f64> = None;
        for path in paths {
            let Some(rate) = exit_xirr(&path.flows, quote.quote_date, dirty)? else {
                continue;
            };
            worst = Some(worst.map_or(rate, |current| current.min(rate)));
        }
        worst.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "bond '{}' repays its purchase price on the settlement date on every exit, \
                 so it has no XIRR to worst",
                bond.id
            ))
        })
    }
}

/// XIRR of buying at `dirty` on `settlement` and leaving through one workout
/// exit; `None` when an exit on the settlement date repays the price.
///
/// The last flow of a workout path is its redemption. Other cash dated on the
/// settlement date belongs to the seller and is dropped.
fn exit_xirr(
    flows: &[(Date, Money)],
    settlement: Date,
    dirty: f64,
) -> finstack_quant_core::Result<Option<f64>> {
    let Some(((exit_date, exit_cash), earlier)) = flows.split_last() else {
        return Ok(None);
    };
    if *exit_date == settlement && exit_cash.amount() >= dirty {
        return Ok(None);
    }
    let mut path = vec![(settlement, -dirty)];
    path.extend(
        earlier
            .iter()
            .filter(|(date, _)| *date > settlement)
            .chain([&(*exit_date, *exit_cash)])
            .map(|(date, amount)| (*date, amount.amount())),
    );
    // Value of the path at the smallest growth factor XIRR can represent. A
    // loss at that rate annualizes to -100 % within f64 precision.
    let highest_value: f64 = path
        .iter()
        .map(|(date, amount)| {
            let years = (*date - settlement).whole_days() as f64 / 365.0;
            amount * (f64::EPSILON / 2.0).powf(-years)
        })
        .sum();
    if highest_value <= 0.0 {
        return Ok(Some(-1.0));
    }
    xirr(&path).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bond::{Bond, CallPut, CallPutSchedule, MakeWholeSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Rate;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    use time::macros::date;

    /// Same-day settlement at a par quote, so the purchase is par on `as_of`.
    fn bought_at_par(bond: &mut Bond) {
        bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
            settlement_days: 0,
            settlement_calendar_id: Some("weekends_only".into()),
            ..Default::default()
        });
        bond.instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(100.0);
    }

    #[test]
    fn amortizing_bond_xirr_to_worst_redeems_only_outstanding_principal() {
        use crate::bond::{CallPut, CallPutSchedule};

        let curves = Arc::new(MarketContext::new());
        let mut bond = Bond::example_amortizing().expect("amortizing bond");
        let call_date = date!(2024 - 07 - 15);
        bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call_date,
                end: call_date,
                price_pct_of_par: 90.0,
                make_whole: None,
            }],
            puts: Vec::new(),
        });
        bought_at_par(&mut bond);
        bond.validate().expect("valid callable bond");

        // USD 20k coupon, USD 80k amortization and USD 828k call proceeds
        // after 182 days on USD 1m invested. ACT/365F annualized return.
        let expected = -0.1391695028242369;
        let mut ctx = MetricContext::new(
            Arc::new(bond.clone()),
            curves,
            bond.issue_date,
            bond.notional,
            MetricContext::default_config(),
        );
        let maturity = XirrCalculator.calculate(&mut ctx).expect("maturity XIRR");
        assert!(expected < maturity, "fixture must make the call path worst");
        let actual = XirrToWorstCalculator
            .calculate(&mut ctx)
            .expect("XIRR to worst");

        assert!(
            (actual - expected).abs() < 1e-12,
            "actual={actual}, expected={expected}"
        );
    }

    #[test]
    fn xirr_to_worst_applies_make_whole_reference_value() {
        let issue = date!(2025 - 01 - 15);
        let call_date = date!(2025 - 12 - 15);
        let mut make_whole_bond = {
    let __issue = issue;
    let __maturity = date!(2027 - 01 - 15);
    let __rate: finstack_quant_core::types::Rate = Rate::from_percent(10.0).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::bond::Bond::builder()
            .id("XIRR-MAKE-WHOLE".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bond");
        make_whole_bond.call_put = Some(CallPutSchedule {
            calls: vec![CallPut {
                start: call_date,
                end: call_date,
                price_pct_of_par: 50.0,
                make_whole: Some(MakeWholeSpec {
                    reference_curve_id: "USD-REF".into(),
                    spread_bp: 0.0,
                }),
            }],
            puts: Vec::new(),
        });
        bought_at_par(&mut make_whole_bond);
        let mut fixed_strike_bond = make_whole_bond.clone();
        fixed_strike_bond
            .call_put
            .as_mut()
            .expect("call schedule")
            .calls[0]
            .make_whole = None;
        let curves = Arc::new(
            MarketContext::new()
                .insert(
                    DiscountCurve::builder("USD-OIS")
                        .base_date(issue)
                        .knots([(0.0, 1.0), (2.0, 0.90)])
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()
                        .expect("discount curve"),
                )
                .expect("insert market curve")
                .insert(
                    DiscountCurve::builder("USD-REF")
                        .base_date(issue)
                        .knots([(0.0, 1.0), (2.0, 1.0)])
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()
                        .expect("reference curve"),
                )
                .expect("insert market curve"),
        );
        let calculate = |bond: Bond, calculator: &dyn MetricCalculator| {
            let mut ctx = MetricContext::new(
                Arc::new(bond),
                Arc::clone(&curves),
                issue,
                Money::from((100_i64, Currency::USD)),
                MetricContext::default_config(),
            );
            calculator.calculate(&mut ctx).expect("XIRR")
        };

        let maturity = calculate(make_whole_bond.clone(), &XirrCalculator);
        let make_whole = calculate(make_whole_bond, &XirrToWorstCalculator);
        let fixed_strike = calculate(fixed_strike_bond, &XirrToWorstCalculator);

        assert!((make_whole - maturity).abs() < 1e-12);
        assert!(make_whole - fixed_strike > 0.25);
    }
}
