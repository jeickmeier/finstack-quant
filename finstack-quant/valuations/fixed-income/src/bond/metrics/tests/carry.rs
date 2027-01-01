use super::BondYieldClock;
use crate::bond::Bond;
use crate::bond::CashflowSpec;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::carry_decomposition::{
    CarryDecompositionCalculator, YieldClock,
};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use std::sync::Arc;
use time::macros::date;

fn flat_discount_curve(
    id: &str,
    rate: f64,
    base_date: finstack_quant_core::dates::Date,
) -> DiscountCurve {
    DiscountCurve::flat(id, base_date, rate, DayCount::Act365F).expect("flat discount curve")
}

fn zero_coupon_bond() -> Bond {
    {
        let __issue = date!(2025 - 01 - 15);
        let __maturity = date!(2026 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            finstack_quant_core::types::Rate::from_decimal(0.0).expect("valid rate fixture");
        finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
            let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
                finstack_quant_cashflows::builder::ScheduleParamsInput {
                    frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                    day_count: finstack_quant_core::dates::DayCount::Thirty360,
                    business_day_convention:
                        finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                    calendar_id: Some("usny".into()),
                    stub: finstack_quant_core::dates::StubKind::ShortFront,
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
            crate::bond::Bond::builder()
                .id("ZERO".into())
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
                    settlement_calendar_id: None,
                    ex_coupon_days: 0,
                    ex_coupon_after_record: false,
                    ex_coupon_calendar_id: Some("usny".into()),
                })
                .build()
        })
    }
    .expect("zero coupon bond")
}

/// Semiannual fixed bond accruing Act/365F so bond day-count time matches
/// the (Act/365F) test discount curve time exactly.
fn act365_semi_bond(
    id: &str,
    coupon_rate: f64,
    issue: finstack_quant_core::dates::Date,
    maturity: finstack_quant_core::dates::Date,
) -> Bond {
    Bond::builder()
        .id(id.into())
        .notional(Money::from((100_i64, Currency::USD)))
        .issue_date(issue)
        .maturity(maturity)
        .cashflow_spec(
            CashflowSpec::fixed(coupon_rate, Tenor::semi_annual(), DayCount::Act365F)
                .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
        .discount_curve_id("USD-OIS".into())
        .build()
        .expect("bond")
}

fn context_for(
    bond: Bond,
    market: MarketContext,
    as_of: finstack_quant_core::dates::Date,
    theta_period: Tenor,
) -> MetricContext {
    let instrument: Arc<dyn Instrument> = Arc::new(bond);
    let base_value = instrument.value(&market, as_of).expect("base pv");
    let mut context = MetricContext::new(
        Arc::clone(&instrument),
        Arc::new(market),
        as_of,
        base_value,
        Arc::new(FinstackConfig::default()),
    );
    let overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::default()
            .with_theta_period(theta_period);
    context.set_metric_pricing_overrides(Some(overrides));
    context
}

#[test]
fn test_zero_horizon_sets_all_components_to_zero() {
    // Valued on its maturity date, the 1D horizon rolls past maturity
    // without clamping, yielding zero carry over a 1-day period.
    let as_of = date!(2026 - 01 - 15);
    let bond = zero_coupon_bond();
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::daily());

    let total = CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate");

    assert_eq!(total, 0.0);
    assert_eq!(context.computed.get(&MetricId::CouponIncome), Some(&0.0));
    assert_eq!(context.computed.get(&MetricId::PullToPar), None);
    assert_eq!(context.computed.get(&MetricId::RollDown), None);
    assert_eq!(context.computed.get(&MetricId::FundingCost), Some(&0.0));
    assert_eq!(context.computed.get(&MetricId::CarryPeriodDays), Some(&1.0));
}

#[test]
fn act365l_carry_and_theta_cross_coupon_denominators() {
    let as_of = date!(2024 - 09 - 15);
    let rolled = date!(2024 - 12 - 15);
    let mut bond = act365_semi_bond(
        "ACT365L-CARRY",
        0.05,
        date!(2023 - 10 - 15),
        date!(2025 - 10 - 15),
    );
    bond.cashflow_spec =
        CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::Act365L).expect("finite coupon");
    bond.quote_compounding = finstack_quant_core::math::Compounding::SEMI_ANNUAL;
    if let CashflowSpec::Fixed(spec) = &mut bond.cashflow_spec {
        spec.schedule
            .update(|input| {
                input.business_day_convention =
                    finstack_quant_core::dates::BusinessDayConvention::Unadjusted
            })
            .expect("valid adjustment");
    }
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let ytm: f64 = 0.047;
    let mut context = context_for(bond, market, as_of, Tenor::quarterly());
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");

    // The Apr-Oct coupon ends in leap year 2024; the Oct-Apr coupon
    // ends in 2025. A single denominator for this horizon is incorrect.
    let accretion = 1.0116390235474257;
    assert!(
        (BondYieldClock
            .accretion_factor(&context, ytm, rolled)
            .expect("accretion")
            - accretion)
            .abs()
            < 1e-12
    );
    let total = CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("ACT/365L carry");
    // Independent semiannual yield on USD 102.019172867 dirty. October cash
    // earns that yield over the remaining 61 days of the quarter.
    assert!(
        (context.computed[&MetricId::Ytm] - 0.05064125099282914).abs() < 1e-10,
        "{:?}",
        context.computed
    );
    assert!((context.computed[&MetricId::CouponIncome] - 2.5).abs() < 1e-12);
    assert!((context.computed[&MetricId::PullToPar] - (-1.242160508628832)).abs() < 1e-10);
    assert!(
        !context
            .computed
            .contains_key(&MetricId::CarryDecompositionDegenerate)
    );
    let theta = finstack_quant_valuations_core::metrics::sensitivities::theta::GenericThetaAny
        .calculate(&mut context)
        .expect("ACT/365L theta");
    assert!((total - theta).abs() < 1e-10);
    assert_eq!(context.computed[&MetricId::ThetaPeriodDays], 91.0);
}

#[test]
fn zero_coupon_redemption_is_not_coupon_income_or_roll_down() {
    let as_of = date!(2026 - 01 - 14);
    let bond = act365_semi_bond(
        "ZERO-REDEEM",
        0.0,
        date!(2025 - 01 - 15),
        date!(2026 - 01 - 15),
    );
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::daily());
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");
    let total = CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry");
    assert_eq!(context.computed[&MetricId::CouponIncome], 0.0);
    assert!(context.computed[&MetricId::PullToPar] > 0.0);
    assert!(context.computed[&MetricId::RollDown].abs() < 1e-8);
    assert!(total > 0.0 && total < 0.1);
}

/// Test B: for a zero-coupon bond, pull-to-par is exactly the Street-yield
/// accretion `base_pv * ((1 + y/f)^(f*tau) - 1)` over the horizon, and on a
/// self-consistent flat curve there is no roll-down.
///
/// The injected YTM is the Street semi-annual equivalent of the flat
/// continuous curve rate (previously this test injected the continuous
/// rate 0.05 directly, which only looked self-consistent because the old
/// implementation built its flat curve as `exp(-ytm*t)` — the compounding
/// mismatch this fix removes).
#[test]
fn test_zero_coupon_bond_flat_curve_has_positive_pull_to_par_and_no_roll_down() {
    let as_of = date!(2025 - 01 - 15);
    let bond = act365_semi_bond("ZERO365", 0.0, as_of, date!(2026 - 01 - 15));
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::monthly());
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");
    assert!((context.computed[&MetricId::Ytm] - 0.05063024104885768).abs() < 1e-10);

    let total = CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate");

    let coupon_income = *context
        .computed
        .get(&MetricId::CouponIncome)
        .expect("coupon income");
    let pull_to_par = *context
        .computed
        .get(&MetricId::PullToPar)
        .expect("pull to par");
    let roll_down = *context
        .computed
        .get(&MetricId::RollDown)
        .expect("roll down");

    // 31 days of accretion on a one-year USD 100 zero at 5% continuous.
    let expected_pull = 0.4048056524272292;

    assert!(coupon_income.abs() < 1e-12);
    assert!(pull_to_par > 0.0);
    assert!(
        (pull_to_par - expected_pull).abs() < 1e-9,
        "pull_to_par {pull_to_par} should equal Street accretion {expected_pull}"
    );
    assert!(
        roll_down.abs() < 1e-8,
        "flat self-consistent curve should have no roll-down, got {roll_down}"
    );
    assert!((total - pull_to_par).abs() < 1e-8);
}

/// Test A: a semiannual coupon bond over a horizon that crosses a coupon
/// date, on a flat market curve self-consistent with the injected Street
/// YTM. Pull-to-par must be accretion-sized (yield income net of the
/// coupon; a few cents per 100 for a near-par bond over a full coupon
/// period), NOT approximately minus the whole coupon, and roll-down on a
/// flat self-consistent curve must vanish, including the in-horizon
/// accumulation of intermediate coupon receipts.
#[test]
fn test_coupon_bond_flat_curve_pull_to_par_is_accretion_and_roll_down_vanishes() {
    let as_of = date!(2025 - 01 - 20);
    // Coupons on Jan-15 / Jul-15; the 6M horizon [2025-01-20, 2025-07-20)
    // contains the 2025-07-15 coupon (~2.5 per 100).
    let bond = act365_semi_bond("CPN5", 0.05, date!(2025 - 01 - 15), date!(2030 - 01 - 15));
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::semi_annual());
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");
    assert!((context.computed[&MetricId::Ytm] - 0.05063024104885768).abs() < 1e-10);

    let total = CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate");

    let coupon_income = *context
        .computed
        .get(&MetricId::CouponIncome)
        .expect("coupon income");
    let pull_to_par = *context
        .computed
        .get(&MetricId::PullToPar)
        .expect("pull to par");
    let roll_down = *context
        .computed
        .get(&MetricId::RollDown)
        .expect("roll down");

    // The in-horizon coupon actually landed in coupon_income.
    assert!(
        coupon_income > 2.0,
        "expected the 2025-07-15 coupon in the horizon, got {coupon_income}"
    );
    // Pull-to-par is accretion minus coupon: small for a near-par bond
    // over a full coupon period. The old flat-curve construction reported
    // ~-0.24 here (coupon contamination + compounding mismatch).
    assert!(
        pull_to_par.abs() < 0.2,
        "pull_to_par should be accretion-sized, got {pull_to_par}"
    );
    // On a self-consistent flat curve rolling down the curve is a no-op.
    assert!(
        roll_down.abs() < 1e-9,
        "flat self-consistent curve should have ~no roll-down, got {roll_down}"
    );
    let theta = finstack_quant_valuations_core::metrics::sensitivities::theta::GenericThetaAny
        .calculate(&mut context)
        .expect("six-month theta");
    assert!((total - theta).abs() < 1e-9);
}

#[test]
fn test_missing_ytm_leaves_pull_to_par_and_roll_down_unavailable() {
    let as_of = date!(2025 - 01 - 15);
    let bond = zero_coupon_bond();
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::monthly());

    CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate without YTM");

    // Record 13 §7: missing required yield leaves pull-to-par and roll-down
    // unavailable rather than fabricating zero pull-to-par.
    assert_eq!(context.computed.get(&MetricId::PullToPar), None);
    assert_eq!(context.computed.get(&MetricId::RollDown), None);
}

/// When `Ytm` is absent the pull-to-par / roll-down split cannot be formed;
/// leave `PullToPar` and `RollDown` unavailable without emitting a degenerate flag (Rec 13 Cl. 7).
#[test]
fn test_missing_ytm_leaves_split_components_unavailable() {
    let as_of = date!(2025 - 01 - 15);
    let bond = zero_coupon_bond();
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::monthly());

    CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate without YTM");

    assert_eq!(
        context
            .computed
            .get(&MetricId::CarryDecompositionDegenerate),
        None
    );
    assert_eq!(context.computed.get(&MetricId::PullToPar), None);
    assert_eq!(context.computed.get(&MetricId::RollDown), None);
}

/// When `Ytm` IS available the split components are populated without emitting a degenerate flag.
#[test]
fn test_present_ytm_populates_split_without_degenerate_flag() {
    let as_of = date!(2025 - 01 - 15);
    let bond = zero_coupon_bond();
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::monthly());
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");

    CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate with YTM");

    assert_eq!(
        context
            .computed
            .get(&MetricId::CarryDecompositionDegenerate),
        None
    );
    assert!(context.computed.contains_key(&MetricId::PullToPar));
    assert!(context.computed.contains_key(&MetricId::RollDown));
}

#[test]
fn test_funding_cost_uses_funding_curve_day_count() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = zero_coupon_bond();
    bond.repo_curve_id = Some(CurveId::new("USD-REPO"));
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve")
        .insert(flat_discount_curve("USD-REPO", 0.02, as_of))
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::monthly());
    let mut overrides = context
        .get_metric_pricing_overrides()
        .cloned()
        .unwrap_or_default();
    overrides.carry_funding_amount = Some(context.base_value);
    context.set_metric_pricing_overrides(Some(overrides));
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");
    context.day_count = Some(DayCount::Thirty360);

    CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition should calculate");

    // One month of 2% repo on the USD 95.12294245 zero, 31 ACT/365F days.
    let expected = 0.1617160057211187;
    let funding_cost = *context
        .computed
        .get(&MetricId::FundingCost)
        .expect("funding cost");

    assert!(
        (funding_cost - expected).abs() < 1e-9,
        "funding_cost {funding_cost} != continuous accrual {expected}"
    );
}

#[test]
fn test_funding_cost_uses_forward_df_from_curve_base_before_as_of() {
    let as_of = date!(2025 - 01 - 15);
    let mut bond = zero_coupon_bond();
    bond.repo_curve_id = Some(CurveId::new("USD-REPO"));
    let repo = DiscountCurve::builder("USD-REPO")
        .base_date(date!(2024 - 01 - 15))
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .knots([
            (0.0, 1.0),
            (1.0, 0.9900498337491681),
            (2.0, 0.9417645335842487),
            (3.0, 0.8607079764250578),
        ])
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("repo curve");
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve")
        .insert(repo)
        .expect("insert market curve");
    let mut context = context_for(bond, market, as_of, Tenor::monthly());
    let mut overrides = context
        .get_metric_pricing_overrides()
        .cloned()
        .unwrap_or_default();
    overrides.carry_funding_amount = Some(context.base_value);
    context.set_metric_pricing_overrides(Some(overrides));
    crate::FIXED_INCOME
        .metrics()
        .compute(&[MetricId::Ytm], &mut context)
        .expect("market yield");
    context.day_count = Some(DayCount::Thirty360);
    CarryDecompositionCalculator::with_clock(BondYieldClock)
        .calculate(&mut context)
        .expect("carry decomposition");
    // Both dates fall in the second log-linear segment, at 5% forward.
    let expected_funding = 0.4048056524272292;
    assert!((context.computed[&MetricId::FundingCost] - expected_funding).abs() < 1e-8);
}

#[test]
fn test_standard_registry_exposes_all_carry_metrics() {
    let as_of = date!(2025 - 01 - 15);
    let bond = zero_coupon_bond();
    let market = MarketContext::new()
        .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
        .expect("insert market curve");

    let result = bond
        .price_with_metrics(
            &market,
            as_of,
            &[
                MetricId::CarryTotal,
                MetricId::CouponIncome,
                MetricId::PullToPar,
                MetricId::RollDown,
                MetricId::FundingCost,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("carry metrics should be registered in the standard registry");

    let carry_total = *result
        .get_measures()
        .get(MetricId::CarryTotal.as_str())
        .expect("carry total");
    let coupon_income = *result
        .get_measures()
        .get(MetricId::CouponIncome.as_str())
        .expect("coupon income");
    let pull_to_par = *result
        .get_measures()
        .get(MetricId::PullToPar.as_str())
        .expect("pull to par");
    let roll_down = *result
        .get_measures()
        .get(MetricId::RollDown.as_str())
        .expect("roll down");
    let funding_cost = *result
        .get_measures()
        .get(MetricId::FundingCost.as_str())
        .expect("funding cost");

    assert_eq!(coupon_income, 0.0);
    assert_eq!(funding_cost, 0.0);
    assert!(pull_to_par > 0.0);
    assert!(roll_down.abs() < 0.001);
    // One day of price appreciation on the five-percent continuous curve.
    assert!((carry_total - 0.013031432605152512).abs() < 1e-8);
}

/// Carry counts March 2026 against the contractual coupon, December 30 to
/// June 30 (182 days) or December 31 to June 30 (181), even in the final coupon
/// where June 30 alone cannot tell the two apart.
#[test]
fn icma_carry_uses_the_contractual_roll_day() {
    let as_of = date!(2026 - 03 - 01);
    let rolled = date!(2026 - 04 - 01);
    for (issue, maturity, end_of_month, expected) in [
        (
            date!(2024 - 12 - 30),
            date!(2026 - 06 - 30),
            false,
            1.004_214_741_707_594_8,
        ),
        (
            date!(2024 - 12 - 30),
            date!(2026 - 12 - 30),
            false,
            1.004_214_741_707_594_8,
        ),
        (
            date!(2024 - 12 - 31),
            date!(2026 - 06 - 30),
            true,
            1.004_238_076_847_658,
        ),
    ] {
        let mut spec =
            CashflowSpec::fixed(0.05, Tenor::semi_annual(), DayCount::ActActIsma).expect("coupon");
        let CashflowSpec::Fixed(fixed) = &mut spec else {
            unreachable!("fixed constructor");
        };
        fixed
            .schedule
            .update(|input| {
                input.grid = if end_of_month {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                }
            })
            .expect("valid schedule update");
        let mut bond = act365_semi_bond("ICMA-CARRY", 0.05, issue, maturity);
        bond.cashflow_spec = spec;
        let market = MarketContext::new()
            .insert(flat_discount_curve("USD-OIS", 0.05, as_of))
            .expect("market");
        let context = context_for(bond, market, as_of, Tenor::monthly());
        let accretion = BondYieldClock
            .accretion_factor(&context, 0.05, rolled)
            .expect("accretion");
        assert!(
            (accretion - expected).abs() < 1e-14,
            "{maturity}: {accretion}"
        );
    }
}
