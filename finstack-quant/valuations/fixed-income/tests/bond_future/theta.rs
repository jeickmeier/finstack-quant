//! Bond-future theta before the physical delivery window.

use finstack_quant_cashflows::CashflowProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::{
    BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument, ListedFutureTerms, Position,
    PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::PricingError;
use finstack_quant_valuations_core::results::ValuationResult;
use finstack_quant_valuations_fixed_income::bond::FloatingBondParams;
use finstack_quant_valuations_fixed_income::bond_future::{BondFuture, DeliverableBond};
use time::macros::date;

fn future(position: Position) -> BondFuture {
    let ctd = {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2034 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate = Rate::from_decimal(0.04).expect("coupon");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: StubKind::ShortFront,
                    grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                        && finstack_quant_core::dates::DateExt::end_of_month(__maturity)
                            == __maturity
                    {
                        finstack_quant_core::dates::GridMode::EndOfMonth
                    } else {
                        finstack_quant_core::dates::GridMode::Natural
                    },
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                },
            )?;
            finstack_quant_valuations_fixed_income::bond::Bond::builder()
                .id("CTD".into())
                .notional(Money::from((100_000_i64, Currency::USD)))
                .issue_date(__issue)
                .maturity(__maturity)
                .cashflow_spec(
                    finstack_quant_valuations_fixed_income::bond::CashflowSpec::Fixed(
                        finstack_quant_cashflows::builder::FixedCouponSpec {
                            coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                            rate: __dec_rate,
                            schedule: __schedule,
                        },
                    ),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                .discount_curve_id("USD-TREASURY".into())
                .settlement_convention(
                    finstack_quant_valuations_fixed_income::bond::BondSettlementConvention {
                        settlement_days: 1,
                        settlement_calendar_id: Some("usny".into()),
                        ex_coupon_days: 0,
                        ex_coupon_after_record: false,
                        ex_coupon_calendar_id: Some("usny".into()),
                    },
                )
                .build()
        })
    }
    .expect("CTD bond");
    BondFuture::builder()
        .id("TYH5".into())
        .terms(
            ListedFutureTerms::new(
                10.0,
                1_000.0,
                Currency::USD,
                125.5,
                date!(2025 - 03 - 20),
                date!(2025 - 03 - 31),
                position,
            )
            .expect("future terms"),
        )
        .delivery_start(date!(2025 - 03 - 21))
        .repo_day_count(DayCount::Act360)
        .deliverable_basket(vec![DeliverableBond {
            bond: ctd,
            conversion_factor: 0.8234,
        }])
        .discount_curve_id("USD-TREASURY".into())
        .repo_curve_id("USD-REPO".into())
        .build()
        .expect("bond future")
}

fn market(as_of: Date) -> MarketContext {
    let discount = DiscountCurve::builder("USD-TREASURY")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.96), (5.0, 0.80), (10.0, 0.65)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Treasury curve");
    let repo = DiscountCurve::builder("USD-REPO")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.98)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("repo curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(repo)
        .expect("insert market curve")
}

fn floating_ctd_future() -> BondFuture {
    let mut future = future(Position::Long);
    // A caller may supply a contractual conversion factor for a floating CTD;
    // only the optional standard conversion-factor calculation requires fixed coupons.
    future.deliverable_basket[0].bond =
        finstack_quant_valuations_fixed_income::bond::Bond::floating_with_convention(
            FloatingBondParams {
                id: "CTD".into(),
                notional: Money::from((100_000_i64, Currency::USD)),
                forward_curve_id: "USD-SOFR-3M".into(),
                spread_bp: 100.into(),
                issue_date: date!(2024 - 01 - 15),
                maturity: date!(2034 - 01 - 15),
                frequency: Tenor::quarterly(),
                quote_compounding: finstack_quant_core::math::Compounding::QUARTERLY,
                day_count: DayCount::Act360,
                discount_curve_id: "USD-TREASURY".into(),
            },
            finstack_quant_valuations_fixed_income::BondConvention::UsCorporate,
        )
        .expect("floating CTD");
    future
}

fn theta_result(
    future: &BondFuture,
    market: &MarketContext,
    as_of: Date,
) -> std::result::Result<ValuationResult, PricingError> {
    future.price_with_metrics(
        market,
        as_of,
        &[
            MetricId::ThetaCarry,
            MetricId::ThetaRollDown,
            MetricId::ThetaPeriodDays,
            MetricId::Theta,
        ],
        PricingOptions::default(),
    )
}

// Independent ACT/365F funding worksheet for ten contracts, carrying each bond
// from its T+1 USNY settlement date on the 98% repo DF.
// USD per two calendar days, with a 1e-8 USD roundoff budget.
const LONG_TWO_DAY_THETA: f64 = 133.799_115_689_6;

#[test]
fn theta_matches_held_market_repricing_across_ctd_coupon() {
    let as_of = date!(2025 - 01 - 14);
    let rolled_date = date!(2025 - 01 - 16);
    let market = market(as_of);
    let rolled_market = market.condition(rolled_date).expect("conditioned market");
    let mut long = future(Position::Long);
    long.metric_pricing_overrides.theta_period = Some(Tenor::parse("2D").expect("tenor"));
    let ctd_schedule = long.deliverable_basket[0]
        .bond
        .cashflow_schedule(&market, as_of)
        .expect("CTD schedule");
    assert!(ctd_schedule.get_flows().iter().any(|flow| {
        flow.get_date() == date!(2025 - 01 - 15) && flow.get_amount().amount() > 0.0
    }));

    let rolled = long
        .value(&rolled_market, rolled_date)
        .expect("rolled future PV");
    assert!(
        (rolled.amount() + 79_591.794_977_106_1).abs() < 1e-8,
        "rolled={rolled:?}"
    );
    let result = theta_result(&long, &market, as_of).expect("pre-delivery theta");
    assert_eq!(result.value.currency(), Currency::USD);
    assert!(
        (result.value.amount() + 79_725.594_092_795_7).abs() < 1e-8,
        "base={:?}",
        result.value
    );
    assert!(
        (result.get_measures()["theta"] - LONG_TWO_DAY_THETA).abs() < 1e-8,
        "theta={}",
        result.get_measures()["theta"]
    );
    assert_eq!(result.get_measures()["theta_carry"], 0.0);
    assert_eq!(
        result.get_measures()["theta_roll_down"],
        result.get_measures()["theta"]
    );
    assert_eq!(result.get_measures()["theta_period_days"], 2.0);

    let mut short = long.clone();
    short.terms.position = Position::Short;
    let short_result = theta_result(&short, &market, as_of).expect("short theta");
    assert!((short_result.get_measures()["theta"] + LONG_TWO_DAY_THETA).abs() < 1e-8);

    let error = long
        .cashflow_schedule(&market, as_of)
        .expect_err("future delivery must not become a standalone cash schedule");
    assert!(error.to_string().contains("bond_future::delivery_invoice"));
}

#[test]
fn theta_holds_a_live_exchange_quote_fixed() {
    let as_of = date!(2025 - 01 - 14);
    let mut future = future(Position::Long);
    future.terms.quoted_price = Some(126.0);
    let result = theta_result(&future, &market(as_of), as_of).expect("quoted theta");
    assert_eq!(result.get_measures()["theta"], 0.0);
    assert_eq!(result.get_measures()["theta_carry"], 0.0);
    assert_eq!(result.get_measures()["theta_period_days"], 1.0);
}

#[test]
fn observed_quote_values_and_rolls_without_pricing_the_deliverables() {
    let as_of = date!(2025 - 01 - 14);
    let market = MarketContext::new();
    let mut future = future(Position::Long);
    future.terms.quoted_price = Some(126.0);
    let result = theta_result(&future, &market, as_of).expect("quoted future without curves");
    assert_eq!(result.value.amount(), 5_000.0);
    assert_eq!(result.get_measures()["theta"], 0.0);

    future.terms.quoted_price = None;
    assert!(future.value(&market, as_of).is_err());
}

#[test]
fn quoted_theta_does_not_require_irrelevant_ctd_projection_inputs() {
    let as_of = date!(2025 - 01 - 14);
    let market = MarketContext::new();
    let mut future = floating_ctd_future();
    future.terms.quoted_price = Some(126.0);
    assert!(
        future.deliverable_basket[0]
            .bond
            .cashflow_schedule(&market, as_of)
            .is_err(),
        "the fixture deliberately lacks CTD projection inputs"
    );
    let value = future.value(&market, as_of).expect("quoted future PV");
    assert_eq!(value.amount(), 5_000.0);
    let result = theta_result(&future, &market, as_of).expect("quoted future theta");
    assert_eq!(result.get_measures()["theta"], 0.0);
    assert_eq!(result.get_measures()["theta_carry"], 0.0);
    assert_eq!(result.get_measures()["theta_period_days"], 1.0);
}

#[test]
fn official_mark_theta_does_not_require_ctd_inputs_before_delivery() {
    let market = MarketContext::new();
    let mut future = floating_ctd_future();
    future.delivery_start = date!(2025 - 03 - 25);
    future.terms.quoted_price = Some(124.5);
    future.terms.settlement_price = Some(126.0);

    for (as_of, expected) in [
        (date!(2025 - 03 - 20), 15_000.0),
        (date!(2025 - 03 - 21), 0.0),
    ] {
        let result = theta_result(&future, &market, as_of).expect("official-mark theta");
        assert_eq!(result.get_measures()["theta"], expected);
        assert_eq!(result.get_measures()["theta_carry"], 0.0);
        assert_eq!(result.get_measures()["theta_roll_down"], expected);
        assert_eq!(result.get_measures()["theta_period_days"], 1.0);
    }

    future.terms.settlement_price = None;
    let error = theta_result(&future, &market, date!(2025 - 03 - 20))
        .expect_err("the rolled mark must still require official settlement");
    assert!(error.to_string().contains("requires settlement_price"));
}

#[test]
fn pre_delivery_components_work_as_single_metric_requests() {
    let as_of = date!(2025 - 01 - 14);
    let future = future(Position::Long);
    let market = market(as_of);
    let theta = future
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect("theta")
        .get_measures()["theta"];
    for (metric, expected) in [
        (MetricId::ThetaCarry, 0.0),
        (MetricId::ThetaRollDown, theta),
        (MetricId::ThetaPeriodDays, 1.0),
        (MetricId::CarryTotal, theta),
        (MetricId::CouponIncome, 0.0),
        (MetricId::RollDown, theta),
        (MetricId::FundingCost, 0.0),
        (MetricId::PullToPar, 0.0),
    ] {
        let result = future
            .price_with_metrics(
                &market,
                as_of,
                std::slice::from_ref(&metric),
                PricingOptions::default(),
            )
            .expect("standalone pre-delivery component");
        assert_eq!(result.get_measures()[&metric], expected);
    }
}

#[test]
fn pre_delivery_carry_embeds_ctd_financing_without_receiving_its_coupon() {
    let as_of = date!(2025 - 01 - 14);
    let market = market(as_of);
    let mut contract = future(Position::Long);
    contract.metric_pricing_overrides.theta_period = Some(Tenor::parse("2D").expect("tenor"));
    contract.metric_pricing_overrides.breakeven_config = Some(BreakevenConfig {
        target: BreakevenTarget::Ytm,
        mode: BreakevenMode::Linear,
    });
    let result = contract
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::Breakeven,
                MetricId::RollDown,
                MetricId::CouponIncome,
                MetricId::FundingCost,
                MetricId::PullToPar,
                MetricId::CarryTotal,
                MetricId::Dv01,
                MetricId::Theta,
            ],
            PricingOptions::default(),
        )
        .expect("mark and carry");
    let metrics = result.get_measures();
    assert!(
        (metrics["carry_total"] - LONG_TWO_DAY_THETA).abs() < 1e-8,
        "carry={}",
        metrics["carry_total"]
    );
    assert_eq!(metrics["roll_down"], metrics["theta"]);
    assert_eq!(metrics["theta_period_days"], 2.0);
    for name in ["coupon_income", "funding_cost", "pull_to_par"] {
        assert_eq!(metrics[name], 0.0, "{name}");
    }
    // Independent symmetric 1 bp parallel Treasury and repo shift.
    // Linear breakeven in bp has a separate 1e-11 bp roundoff budget.
    assert!(
        (metrics["dv01"] + 882.658_344_281_284_4).abs() < 1e-8,
        "dv01={}",
        metrics["dv01"]
    );
    assert!(
        (metrics["breakeven"] - 0.151_586_530_118_341_1).abs() < 1e-11,
        "breakeven={}",
        metrics["breakeven"]
    );

    contract.terms.position = Position::Short;
    let short = contract
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::CarryTotal],
            PricingOptions::default(),
        )
        .expect("short carry");
    assert!((short.get_measures()["carry_total"] + LONG_TWO_DAY_THETA).abs() < 1e-8);
}

#[test]
fn theta_rejects_horizons_passing_delivery_window() {
    let as_of = date!(2025 - 03 - 20);
    let mut future = future(Position::Long);
    future.terms.settlement_price = Some(126.0);
    let error = future
        .theta_observed_state(
            &market(as_of),
            as_of,
            date!(2025 - 04 - 01),
            finstack_quant_valuations_core::pricer::ModelKey::BondFutureCleanPriceProxy,
        )
        .err()
        .expect("horizon passing delivery window end must error");
    assert!(
        error
            .to_string()
            .contains("passes delivery window end on 2025-03-31"),
        "{error}"
    );
}

#[test]
fn theta_allows_roll_inside_delivery_window() {
    let as_of = date!(2025 - 03 - 25);
    let mut future = future(Position::Long);
    future.terms.settlement_price = Some(126.0);
    // Per Rec 01 §7, blanket rejection based only on delivery_start is removed.
    let res = theta_result(&future, &market(as_of), as_of)
        .expect("in-progress delivery window with official mark rolls cleanly");
    assert_eq!(res.get_measures()["theta"], 0.0);
}

#[test]
fn theta_is_zero_after_final_settlement() {
    let as_of = date!(2025 - 04 - 01);
    let mut future = future(Position::Long);
    // Per Rec 01 §5, a date past settlement without an official settlement_price
    // must not return a date-only zero.
    let err = theta_result(&future, &market(as_of), as_of)
        .expect_err("post-settlement without official settlement_price must error");
    assert!(
        err.to_string().contains("requires settlement_price"),
        "{err}"
    );

    future.terms.settlement_price = Some(126.0);
    let result = theta_result(&future, &market(as_of), as_of).expect("settled theta");
    for metric in ["theta", "theta_carry", "theta_roll_down"] {
        assert_eq!(result.get_measures()[metric], 0.0);
    }
    assert_eq!(result.get_measures()["theta_period_days"], 1.0);
}
