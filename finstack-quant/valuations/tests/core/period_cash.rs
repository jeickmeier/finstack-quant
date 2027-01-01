//! Verify entitlement and signed amounts on real bond schedules.

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, SimpleFxProvider};
use finstack_quant_valuations::instruments::fixed_income::bond::{Bond, BondSettlementConvention};
use finstack_quant_valuations::metrics::collect_period_cash;
use std::sync::Arc;
use time::macros::date;

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

fn coupon(day: Date, amount: Money) -> CashFlow {
    CashFlowParams::new(day, None, amount, CFKind::Fixed, 0.5, None)
        .build()
        .expect("coupon")
}

fn principal(day: Date, kind: CFKind, cash: i64, balance_change: i64) -> CashFlow {
    CashFlowParams::new(day, None, usd(cash), kind, 0.5, None)
        .with_principal(usd(balance_change), day)
        .build()
        .expect("principal row")
}

fn note(notional: Money, issue: Date, maturity: Date, flows: Vec<CashFlow>) -> Bond {
    let schedule = finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: issue,
            through_date: maturity,
            balance: notional,
        }),
        finstack_quant_cashflows::builder::CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(maturity),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("classified schedule");
    {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
            0.0,
            finstack_quant_core::dates::Tenor::semi_annual(),
            DayCount::Act365F,
        )?;
        let __overrides = match None {
            Some(__p) => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default().with_quoted_clean_price_pct(__p),
            None => finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default(),
        };
        __overrides.validate()?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("NOTE".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(__spec)
            .quote_compounding(Compounding::SEMI_ANNUAL)
            .discount_curve_id("OIS".into())
            .instrument_pricing_overrides(__overrides)
            .custom_cashflows_opt(Some(__schedule))
            .build()
    })
}
    .expect("bond with contractual flows")
}

#[test]
fn period_cash_converts_each_payment_at_its_date() {
    let second = date!(2025 - 01 - 02);
    let third = date!(2025 - 01 - 03);
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    for (date, rate) in [(second, 1.1), (third, 1.2)] {
        fx.set_quote_on(
            Currency::EUR,
            Currency::USD,
            date,
            FxConversionPolicy::CashflowDate,
            rate,
        )
        .expect("dated FX");
    }
    let market = MarketContext::new().insert_fx(fx);
    let bond = note(
        Money::from((1_000_i64, Currency::EUR)),
        date!(2025 - 01 - 01),
        third,
        vec![
            coupon(second, Money::from((100_i64, Currency::EUR))),
            coupon(third, Money::from((-50_i64, Currency::EUR))),
        ],
    );
    let cash = |market: &MarketContext| {
        collect_period_cash(
            &bond,
            market,
            date!(2025 - 01 - 01),
            date!(2025 - 01 - 10),
            Currency::USD,
        )
    };
    // The EUR coupons settle for USD 110 and USD -60 at their respective fixes.
    let sum = cash(&market).expect("period cash");
    assert!((sum.total.amount() - 50.0).abs() < 1e-9);
    assert!((sum.income.amount() - 50.0).abs() < 1e-9);
    cash(&MarketContext::new()).expect_err("dated conversion requires FX");
}

#[test]
fn period_cash_skips_issue_draw_but_includes_later_signed_principal() {
    let bond = note(
        usd(1_000_000),
        date!(2025 - 01 - 01),
        date!(2025 - 01 - 10),
        vec![
            principal(date!(2025 - 01 - 01), CFKind::Notional, -1_000_000, 0),
            coupon(date!(2025 - 01 - 02), usd(25_000)),
            principal(
                date!(2025 - 01 - 03),
                CFKind::Notional,
                -1_000_000,
                1_000_000,
            ),
            principal(date!(2025 - 01 - 04), CFKind::Amortization, 50_000, -50_000),
            principal(date!(2025 - 01 - 05), CFKind::Pik, 0, 10_000),
            principal(
                date!(2025 - 01 - 06),
                CFKind::DefaultedNotional,
                0,
                -100_000,
            ),
            coupon(date!(2025 - 01 - 10), usd(7_000)),
        ],
    );
    let market = MarketContext::new();
    let sum = collect_period_cash(
        &bond,
        &market,
        date!(2024 - 12 - 31),
        date!(2025 - 01 - 09),
        Currency::USD,
    )
    .expect("period cash");
    assert_eq!(sum.income, usd(25_000));
    assert_eq!(sum.total, usd(-925_000));
    let remaining = collect_period_cash(
        &bond,
        &market,
        date!(2025 - 01 - 02),
        date!(2025 - 01 - 10),
        Currency::USD,
    )
    .expect("exclude opening payment and include closing one");
    assert_eq!(remaining.income, usd(7_000));
    assert_eq!(remaining.total, usd(-943_000));
}

#[test]
fn ex_coupon_counts_in_the_window_that_holds_its_entitlement_date() {
    let mut bond = {
    let __issue = date!(2024 - 07 - 10);
    let __maturity = date!(2025 - 01 - 10);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.04).expect("rate");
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
            .id("EX".into())
            .notional(usd(100))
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
                settlement_calendar_id: None,
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("semiannual bond");
    bond.settlement_convention = Some(BondSettlementConvention {
        ex_coupon_days: 3,
        ..Default::default()
    });
    let market = MarketContext::new();
    // The USD 2 semiannual coupon leaves the buyer on Jan 7. Principal is due Jan 10.
    for (from, to, income, total) in [
        (date!(2025 - 01 - 01), date!(2025 - 01 - 07), 2, 2),
        (date!(2025 - 01 - 07), date!(2025 - 01 - 09), 0, 0),
        (date!(2025 - 01 - 07), date!(2025 - 01 - 10), 0, 100),
        (date!(2025 - 01 - 01), date!(2025 - 01 - 10), 2, 102),
    ] {
        let cash =
            collect_period_cash(&bond, &market, from, to, Currency::USD).expect("period cash");
        assert_eq!(cash.income, usd(income));
        assert_eq!(cash.total, usd(total));
    }
}

#[test]
fn schedule_pv_respects_the_as_of_cash_inclusion_flag() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations_core::instruments::pricing::discounting::schedule_pv;

    let as_of = date!(2024 - 01 - 01);
    let bond = note(
        usd(100),
        as_of,
        date!(2024 - 01 - 31),
        vec![
            coupon(as_of, usd(10_000)),
            coupon(date!(2024 - 01 - 31), usd(100)),
        ],
    );
    let market = MarketContext::new().insert(
        DiscountCurve::builder("OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.95)])
            .interp(InterpStyle::Linear)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()?,
    )?;
    // At 30 days the linear ACT/365F factor is 0.9958904109589.
    for (include_today, expected) in [(false, 99.58904109589), (true, 10099.58904109589)] {
        let pv = schedule_pv(
            &bond,
            &market,
            as_of,
            &bond.discount_curve_id,
            include_today,
        )?;
        assert_eq!(pv.currency(), Currency::USD);
        assert!((pv.amount() - expected).abs() < 1e-9);
    }
    Ok(())
}
