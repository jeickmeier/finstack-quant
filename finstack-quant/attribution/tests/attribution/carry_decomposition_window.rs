//! Carry decomposition over an inter-coupon window (no coupon payment inside).
//!
//! Regression: `coupon_income` must report the coupon EARNED (≈ Δaccrued), not 0,
//! and `roll_down` must be small (not the old millions); the components must
//! partition `carry_total`.

use finstack_quant_attribution::{
    AttributionMethod, AttributionRequest, ExecutionPolicy, attribute_pnl,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

#[test]
fn zero_coupon_maturity_and_amortization_preserve_principal_without_income() {
    use finstack_quant_cashflows::builder::AmortizationSpec;
    use finstack_quant_core::dates::{DayCount, Tenor};
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    use finstack_quant_valuations::metrics::collect_period_cash;

    let t0 = date!(2025 - 07 - 14);
    let t1 = date!(2025 - 07 - 16);
    let payment = date!(2025 - 07 - 15);
    let market = MarketContext::new()
        .insert(flat_disc("USD-OIS", t0, 0.04))
        .expect("insert market curve");
    // USD 1m due tomorrow, or USD 500k tomorrow and USD 500k in
    // 366 days. Continuous 4% on ACT/365F, also the yield clock.
    for (amortizing, principal, mtm, total) in [
        (false, 1_000_000.0, -999_890.416963564, 109.583036436),
        (true, 500_000.0, -499_839.916488239, 160.083511761),
    ] {
        let mut spec =
            CashflowSpec::fixed(0.0, Tenor::semi_annual(), DayCount::Act365F).expect("zero coupon");
        if amortizing {
            spec = CashflowSpec::amortizing(
                spec,
                AmortizationSpec::StepRemaining {
                    schedule: vec![(payment, Money::from((500_000_i64, Currency::USD)))],
                },
            );
        }
        let bond = Bond::builder()
            .id("PRINCIPAL-CARRY".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .issue_date(date!(2024 - 07 - 15))
            .maturity(if amortizing {
                date!(2026 - 07 - 15)
            } else {
                payment
            })
            .cashflow_spec(spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(
                finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                    settlement_days: 0,
                    settlement_calendar_id: Some("weekends_only".into()),
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: None,
                },
            )
            .build()
            .expect("bond");
        let instrument: Arc<dyn Instrument> = Arc::new(bond);
        let cash = collect_period_cash(instrument.as_ref(), &market, t0, t1, Currency::USD)
            .expect("period cash");
        assert_eq!(cash.income.amount(), 0.0);
        assert_eq!(cash.total.amount(), principal);
        for method in [
            AttributionMethod::Parallel,
            AttributionMethod::Waterfall(finstack_quant_attribution::default_waterfall_order()),
            AttributionMethod::Taylor(Default::default()),
        ] {
            let attribution = attribute_pnl(
                &method,
                &AttributionRequest::new(
                    &instrument,
                    &market,
                    &market,
                    t0,
                    t1,
                    &FinstackConfig::default(),
                ),
            )
            .expect("attribution");
            let detail = attribution.carry_detail.as_ref().expect("carry detail");
            let coupon = detail.coupon_income.as_ref().expect("income line").total;
            assert_eq!(
                coupon.amount(),
                0.0,
                "principal must not become coupon income"
            );
            assert!(
                (detail.pull_to_par.unwrap().amount() - total).abs() < 1e-6,
                "{detail:?}"
            );
            assert!(detail.roll_down.as_ref().unwrap().total.amount().abs() < 1e-6);
            assert!((detail.total.amount() - total).abs() < 1e-8);
            assert!((attribution.carry.amount() - total).abs() < 1e-8);
            assert!((attribution.mark_to_market_pnl.unwrap().amount() - mtm).abs() < 1e-8);
            assert!((attribution.total_pnl.amount() - total).abs() < 1e-8);
            assert!(attribution.residual.amount().abs() < 0.01);
        }
    }
}

fn flat_disc(id: &str, as_of: finstack_quant_core::dates::Date, rate: f64) -> DiscountCurve {
    let tenors = [0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0];
    let knots: Vec<(f64, f64)> = tenors
        .iter()
        .map(|&t| {
            (
                t,
                finstack_quant_core::cashflow::flat_discount_factor(rate, t)
                    .expect("valid continuous zero quote"),
            )
        })
        .collect();
    DiscountCurve::builder(id)
        .base_date(as_of)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

#[test]
fn inter_coupon_window_coupon_income_is_accrued_and_roll_down_small() {
    let t0 = date!(2025 - 01 - 15);
    let t1 = date!(2025 - 02 - 18); // no coupon pays between (bond pays Mar/Sep 15)

    let bond = {
    let __issue = date!(2024 - 03 - 15);
    let __maturity = date!(2034 - 03 - 15);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.0425).expect("valid rate fixture");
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
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("ICW-BOND".into())
            .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();
    let instrument: Arc<dyn Instrument> = Arc::new(bond);

    // Same market at both dates → total P&L is pure carry (no MtM).
    let market = MarketContext::new()
        .insert(flat_disc("USD-OIS", t0, 0.04))
        .expect("insert market curve");

    // Expected coupon earned = Δaccrued (accrued is curve-independent).
    let accrued = |as_of: finstack_quant_core::dates::Date| -> f64 {
        instrument
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Accrued],
                PricingOptions::default(),
            )
            .unwrap()
            .get_measures()
            .get(MetricId::Accrued.as_str())
            .copied()
            .unwrap()
    };
    // US 30/360 from Sep 15, T+1 settlement, 121 and 154 days at USD 425,000 per year.
    assert!(
        (accrued(t0) - 142_847.222222222).abs() < 1e-6,
        "{}",
        accrued(t0)
    );
    assert!(
        (accrued(t1) - 181_805.555555556).abs() < 1e-6,
        "{}",
        accrued(t1)
    );

    let attribution = attribute_pnl(
        &AttributionMethod::Parallel,
        &AttributionRequest {
            execution_policy: ExecutionPolicy::Serial,
            ..AttributionRequest::new(
                &instrument,
                &market,
                &market,
                t0,
                t1,
                &FinstackConfig::default(),
            )
        },
    )
    .expect("parallel attribution should succeed");

    let cd = attribution
        .carry_detail
        .as_ref()
        .expect("carry detail present");
    // Independent US settlement schedule, ACT/365F discount at 4%,
    // flat Street YTM solved at T+1 (4.0405428443% semiannual, 4.0002694%
    // continuous, on 30/360). Held from Jan 15 to Feb 18 it returns
    // 37,839.802396417 on the 10,300,342.777209749 opening value.
    // A cent allows for cashflow rounding and the numerical yield solve.
    assert!((cd.coupon_income.as_ref().unwrap().total.amount() - 38_958.333333333).abs() < 1e-6);
    assert!(
        (cd.total.amount() - 38_450.949549358).abs() < 0.01,
        "{cd:?}"
    );
    assert!(
        (cd.pull_to_par.unwrap().amount() + 1_118.53093692).abs() < 0.01,
        "{cd:?}"
    );
    assert!((cd.roll_down.as_ref().unwrap().total.amount() - 611.14715294).abs() < 0.01);
}
