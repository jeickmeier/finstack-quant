use super::*;
use crate::bond::Bond;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use time::macros::date;

fn fixed_10pct_bullet() -> Bond {
    // 2-year, 10% annual (semi-annual by Bond::fixed convention), bullet, $100 notional.
    {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2026 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_percent(10.0).expect("valid rate fixture");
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
                .id("L".into())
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
    .unwrap()
}

/// Attach a separately authorized contractual par call spanning `(issue, maturity)`.
/// Return floors only lift contractual issuer calls (VALUATIONS-BONDS-05).
fn with_full_par_call(mut bond: Bond) -> Bond {
    let start = bond.issue_date.next_day().expect("next day");
    let end = bond.maturity.previous_day().expect("prev day");
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start,
            end,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    bond
}

// ── lower_return_floor tests ──────────────────────────────────────────────

use crate::bond::{MakeWholeSpec, ReturnFloorSpec};
use finstack_quant_core::types::CurveId;

#[test]
fn moic_floor_steps_down_to_par() {
    // 2y, 10% (semi-annual), par-100 bullet with contractual par call; MOIC 1.25.
    // By 1y, total coupons = 10, so floor redemption = 125 - 10 = 115 => 115% of par.
    let bond = with_full_par_call(fixed_10pct_bullet());
    let curves = MarketContext::new();
    let spec = ReturnFloorSpec::moic(
        1.25,
        crate::bond::IssuePrice::Par,
        crate::bond::ProtectionWindow::Full,
    );
    let sched = lower_return_floor(&bond, &spec, &curves, date!(2024 - 01 - 15)).unwrap();
    let yr1 = sched
        .calls
        .iter()
        .find(|c| c.start == date!(2025 - 01 - 15))
        .unwrap();
    assert!(
        (yr1.price_pct_of_par - 115.0).abs() < 0.5,
        "got {}",
        yr1.price_pct_of_par
    );
}

#[test]
fn xirr_floor_meets_target_at_each_call() {
    let bond = with_full_par_call(fixed_10pct_bullet());
    let curves = MarketContext::new();
    let spec = ReturnFloorSpec::xirr(
        finstack_quant_core::types::Rate::from_percent(12.0).expect("valid rate fixture"),
        crate::bond::IssuePrice::Par,
        crate::bond::ProtectionWindow::Full,
    );
    let sched = lower_return_floor(&bond, &spec, &curves, date!(2024 - 01 - 15)).unwrap();
    let yr1 = sched
        .calls
        .iter()
        .find(|c| c.start == date!(2025 - 01 - 15))
        .unwrap();
    // 12% ACT/365F, USD 100 invested for 366 days, USD 5 paid
    // 184 days before exercise and again on the call date.
    assert!((yr1.price_pct_of_par - 101.74081259813698).abs() < 1e-10);
}

#[test]
fn floor_never_below_par_or_contractual() {
    let bond = with_full_par_call(fixed_10pct_bullet());
    let curves = MarketContext::new();
    let sched = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
        &curves,
        date!(2024 - 01 - 15),
    )
    .unwrap();
    assert!(
        sched
            .calls
            .iter()
            .all(|c| c.price_pct_of_par >= 100.0 - 1e-9)
    );
}

#[test]
fn floor_only_bond_generates_no_synthetic_calls_and_no_implicit_par_floor() {
    let bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    let sched = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
        &curves,
        date!(2024 - 01 - 15),
    )
    .unwrap();
    assert!(
        sched.calls.is_empty(),
        "VALUATIONS-BONDS-05: return floor without contractual calls must not synthesize dates"
    );

    // A contractual call below par with a low MOIC floor must NOT be lifted to 100%.
    let mut sub_par = fixed_10pct_bullet();
    let call_date = date!(2025 - 01 - 15);
    sub_par.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: call_date,
            end: call_date,
            price_pct_of_par: 95.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let lowered = lower_return_floor(
        &sub_par,
        &ReturnFloorSpec::moic(
            0.50,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
        &curves,
        date!(2024 - 01 - 15),
    )
    .unwrap();
    assert_eq!(lowered.calls.len(), 1);
    assert!(
        (lowered.calls[0].price_pct_of_par - 95.0).abs() < 1e-12,
        "sub-par contractual call must not receive an implicit 100% par covenant floor, got {}",
        lowered.calls[0].price_pct_of_par
    );
}

#[test]
fn floor_is_exercisable_between_coupon_dates() {
    let bond = with_full_par_call(fixed_10pct_bullet()).with_settled_history(
        crate::bond::SettledCashHistory {
            through_date: date!(2024 - 03 - 20),
            flows: Vec::new(),
        },
    );
    let curves = MarketContext::new();
    // Valued between coupons: the first exercise candidate is `as_of`.
    let between_coupon_date = date!(2024 - 03 - 20);
    let schedule = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
        &curves,
        between_coupon_date,
    )
    .unwrap();

    let call = schedule
        .calls
        .iter()
        .find(|call| call.start == between_coupon_date)
        .expect("the protection window starts at as_of");
    assert_eq!(call.end, between_coupon_date);
    let full_schedule = bond
        .full_cashflow_schedule(&curves, between_coupon_date)
        .unwrap();
    let accrued = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &full_schedule,
        bond.notional.currency(),
        &bond.first_ex_dates(&full_schedule).expect("entitlement"),
    )
    .unwrap()
    .get_accrued(between_coupon_date)
    .unwrap()
    .amount();
    // 65 days accrued on the 10% US 30/360 coupon.
    assert!((accrued - 1.8055555555555556).abs() < 1e-10);
    assert!((call.price_pct_of_par - 123.19444444444444).abs() < 1e-10);
}

#[test]
fn between_coupon_xirr_floor_adds_accrued_exactly_once() {
    let mut bond = fixed_10pct_bullet();
    let curves = MarketContext::new();
    // Explicit contractual between-coupon call date (VALUATIONS-BONDS-04 §3
    // removes synthetic month-end injection on default grids).
    let exercise_date = date!(2024 - 03 - 31);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise_date,
            end: exercise_date,
            price_pct_of_par: 100.0,
            make_whole: None,
        }],
        puts: Vec::new(),
    });
    let target = 0.12;
    let schedule = lower_return_floor(
        &bond,
        &ReturnFloorSpec::xirr(
            finstack_quant_core::types::Rate::from_decimal(target).expect("valid rate fixture"),
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
        &curves,
        date!(2024 - 01 - 15),
    )
    .unwrap();
    let call = schedule
        .calls
        .iter()
        .find(|call| call.start == exercise_date)
        .expect("between-coupon floor date");
    let full_schedule = bond
        .full_cashflow_schedule(&curves, bond.issue_date)
        .unwrap();
    let accrued = finstack_quant_cashflows::accrual::AccrualIndex::build(
        &full_schedule,
        bond.notional.currency(),
        &bond.first_ex_dates(&full_schedule).expect("entitlement"),
    )
    .unwrap()
    .get_accrued(exercise_date)
    .unwrap()
    .amount();
    // 76 days through March 31, US 30/360 accrued and ACT/365F XIRR.
    assert!((accrued - 2.111111111111111).abs() < 1e-10, "{accrued}");
    assert!((call.price_pct_of_par - 100.27667115668025).abs() < 1e-10);
}

#[test]
fn floor_composes_with_make_whole_on_the_same_date() {
    let mut bond = fixed_10pct_bullet();
    let exercise_date = date!(2025 - 01 - 15);
    bond.call_put = Some(CallPutSchedule {
        calls: vec![CallPut {
            start: exercise_date,
            end: exercise_date,
            price_pct_of_par: 101.0,
            make_whole: Some(MakeWholeSpec {
                reference_curve_id: CurveId::new("USD-TREASURY"),
                spread_bp: 25.0,
            }),
        }],
        puts: Vec::new(),
    });
    let schedule = lower_return_floor(
        &bond,
        &ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
        &MarketContext::new(),
        date!(2024 - 01 - 15),
    )
    .unwrap();
    let call = schedule
        .calls
        .iter()
        .find(|call| call.start == exercise_date && call.make_whole.is_some())
        .expect("contractual make-whole must survive return-floor lowering");
    assert!((call.price_pct_of_par - 115.0).abs() < 0.5);
}

#[test]
fn effective_for_pricing_lowers_floor_into_call_put() {
    let curves = MarketContext::new();
    let as_of = date!(2024 - 01 - 15);

    // Plain bond: effective == itself, no call schedule added, no floor.
    let plain = fixed_10pct_bullet();
    let eff_plain = plain.effective_for_pricing(&curves, as_of).unwrap();
    assert!(eff_plain.call_put.is_none());
    assert!(eff_plain.return_floor.is_none());

    // Floored bond with separately authorized contractual call: floor lowered
    // into call_put, return_floor cleared.
    let floored = with_full_par_call(fixed_10pct_bullet()).with_return_floor(
        crate::bond::ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
    );
    let eff_floored = floored.effective_for_pricing(&curves, as_of).unwrap();
    assert!(eff_floored.return_floor.is_none());
    assert!(
        eff_floored
            .call_put
            .as_ref()
            .is_some_and(|c| !c.calls.is_empty())
    );
    assert_eq!(
        eff_floored
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility,
        None,
        "return-floor lowering must not invent a short-rate volatility"
    );
}

#[test]
fn base_value_hook_prices_floored_bond_via_tree() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::Instrument;

    let as_of = date!(2024 - 01 - 15);

    // Build a flat 5% discount curve so the tree engine has something to work with.
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (3.0, 0.857)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve for smoke test");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    // A floored bond must route through the base_value hook and return Ok with a
    // positive price. The plain bond (no floor) must also still price correctly.
    let plain = fixed_10pct_bullet();
    let price_plain = plain.base_value(&market, as_of).unwrap();
    assert!(
        price_plain.amount() > 0.0,
        "plain bond price should be positive"
    );

    let mut floored = fixed_10pct_bullet().with_return_floor(crate::bond::ReturnFloorSpec::moic(
        1.25,
        crate::bond::IssuePrice::Par,
        crate::bond::ProtectionWindow::Full,
    ));
    floored.instrument_pricing_overrides =
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
            .with_hw1f_sigma(0.01)
            .with_hw1f_mean_reversion(0.03);
    floored.instrument_pricing_overrides.model_config.tree_model =
        Some(finstack_quant_valuations_core::instruments::pricing_overrides::ShortRateTreeModel::HullWhite);
    let price_floored = floored.base_value(&market, as_of).unwrap();
    assert!(
        price_floored.amount() > 0.0,
        "floored bond price should be positive"
    );
    assert_eq!(
        price_floored.currency(),
        price_plain.currency(),
        "currency should match notional"
    );
}

#[test]
fn floating_floor_uses_projected_coupons() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::InterpStyle;

    let bond = with_full_par_call(Bond::example_floating().unwrap()).with_return_floor(
        crate::bond::ReturnFloorSpec::moic(
            1.20,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
    );
    let as_of = date!(2024 - 01 - 15);

    // Build a flat 5% discount curve named "USD-OIS" (the bond's discount_curve_id).
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (6.0, 0.741)])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat discount curve for FRN smoke test");

    // Build a flat 4.5% forward curve named "USD-SOFR-3M" (the bond's forward_curve_id).
    // Tenor 0.25 = quarterly (3M SOFR), matching the FloatingRateSpec in example_floating.
    let fwd = ForwardCurve::flat(
        "USD-SOFR-3M",
        as_of - time::Duration::days(10),
        0.045,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("flat forward curve for FRN smoke test");

    // MarketContext must carry BOTH the discount curve and the forward curve so that
    // Bond::full_cashflow_schedule can project the floating coupons.
    let curves = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(crate::bond::tests::usd_fixings(
            "USD-SOFR-3M",
            &[(date!(2024 - 01 - 11), 0.045)],
        ));

    let spec = bond.return_floor.as_ref().unwrap();
    let sched = lower_return_floor(&bond, spec, &curves, as_of).unwrap();

    // The FRN has quarterly coupons over 5 years inside the protection window,
    // so the schedule must be non-empty.
    assert!(
        !sched.calls.is_empty(),
        "Expected non-empty call schedule for floored FRN; got 0 entries"
    );

    // Every floored redemption price must be at or above par.
    assert!(
        sched
            .calls
            .iter()
            .all(|c| c.price_pct_of_par >= 100.0 - 1e-9),
        "All floored call prices must be >= 100% of par; got: {:?}",
        sched
            .calls
            .iter()
            .map(|c| c.price_pct_of_par)
            .collect::<Vec<_>>()
    );
}

fn flat_discount_market(rate: f64, as_of: finstack_quant_core::dates::Date) -> MarketContext {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let disc = DiscountCurve::flat(
        "USD-OIS",
        as_of,
        rate,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
}

/// Build a 5-year 10% annual coupon (semi-annual by Bond::fixed convention),
/// par-100, bullet bond.
fn fixed_5y_10pct() -> Bond {
    {
        let __issue = date!(2024 - 01 - 15);
        let __maturity = date!(2029 - 01 - 15);
        let __rate: finstack_quant_core::types::Rate =
            Rate::from_percent(10.0).expect("valid rate fixture");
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
                .id("T11".into())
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
    .unwrap()
}

// Dated clean redemption quotes calculated offline with QuantLib calendars.
// Fixed US 30/360 coupons use Federal Reserve rolls. XIRR compounds ACT/365F.
// Floating coupons are ACT/360, 3M SOFR plus 150 bp, initially fixed at 6%.
// The two floating columns use 4.5% and 8% continuous forwards, respectively.
#[derive(serde::Deserialize)]
struct FloorQuotes {
    fixed: Vec<(String, f64, f64)>,
    floating: Vec<(String, f64, f64)>,
}

fn quotes() -> FloorQuotes {
    serde_json::from_str(include_str!("return_floor.json")).unwrap()
}

fn check_quotes(
    calls: &[crate::bond::CallPut],
    expected: Vec<(String, f64, f64)>,
    column: fn((String, f64, f64)) -> f64,
) {
    // VALUATIONS-BONDS-04 §3 removed synthetic month-end injection from
    // contractual exercise grids; verify every contractual call date produced
    // by `lower_return_floor` matches its exact QuantLib offline reference row
    // in `return_floor.json`.
    let by_date: std::collections::BTreeMap<String, (String, f64, f64)> = expected
        .into_iter()
        .map(|row| (row.0.clone(), row))
        .collect();
    assert!(
        calls.len() >= 11,
        "expected all contractual call dates, got {}",
        calls.len()
    );
    for call in calls {
        let key = call.start.to_string();
        let row = by_date
            .get(&key)
            .unwrap_or_else(|| panic!("missing offline reference for call date {key}"))
            .clone();
        assert_eq!(call.end, call.start);
        let quote = column(row);
        assert!(
            (call.price_pct_of_par - quote).abs() < 1e-9,
            "{} got {}, expected {quote}",
            call.start,
            call.price_pct_of_par
        );
    }
}

#[test]
fn moic_floor_holds_on_every_early_call_path_across_rate_scenarios() {
    let bond =
        with_full_par_call(fixed_5y_10pct()).with_return_floor(crate::bond::ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ));
    let as_of = bond.issue_date;
    for rate in [0.0, 0.02, 0.05, 0.10, 0.20] {
        let market = flat_discount_market(rate, as_of);
        let schedule =
            lower_return_floor(&bond, bond.return_floor.as_ref().unwrap(), &market, as_of).unwrap();
        check_quotes(&schedule.calls, quotes().fixed, |row| row.1);
    }
}

#[test]
fn moic_first_call_includes_one_day_of_accrual() {
    let bond =
        with_full_par_call(fixed_5y_10pct()).with_return_floor(crate::bond::ReturnFloorSpec::moic(
            1.25,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ));
    let market = flat_discount_market(0.05, bond.issue_date);
    let schedule = lower_return_floor(
        &bond,
        bond.return_floor.as_ref().unwrap(),
        &market,
        bond.issue_date,
    )
    .unwrap();
    let first = schedule.calls.first().expect("first exercise");
    assert_eq!(first.start, date!(2024 - 01 - 16));
    assert!((first.price_pct_of_par - 124.97222222222223).abs() < 1e-10);
}

#[test]
fn xirr_floor_holds_on_every_early_call_path() {
    let bond =
        with_full_par_call(fixed_5y_10pct()).with_return_floor(crate::bond::ReturnFloorSpec::xirr(
            Rate::from_percent(12.0).unwrap(),
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ));
    let market = flat_discount_market(0.05, bond.issue_date);
    let schedule = lower_return_floor(
        &bond,
        bond.return_floor.as_ref().unwrap(),
        &market,
        bond.issue_date,
    )
    .unwrap();
    check_quotes(&schedule.calls, quotes().fixed, |row| row.2);
}

#[test]
fn floating_moic_floor_holds_on_every_early_call_path() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::math::interp::InterpStyle;
    let bond = with_full_par_call(Bond::example_floating().unwrap()).with_return_floor(
        crate::bond::ReturnFloorSpec::moic(
            1.20,
            crate::bond::IssuePrice::Par,
            crate::bond::ProtectionWindow::Full,
        ),
    );
    let as_of = date!(2024 - 01 - 15);
    let spec = bond.return_floor.as_ref().unwrap();
    type Column = fn((String, f64, f64)) -> f64;
    let scenarios: [(f64, Column); 2] = [(0.045, |row| row.1), (0.08, |row| row.2)];
    for (fwd_rate, column) in scenarios {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0_f64, 1.0_f64), (6.0_f64, 0.741_f64)])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("flat discount curve for FRN test");

        let fwd = ForwardCurve::flat(
            "USD-SOFR-3M",
            as_of - time::Duration::days(10),
            fwd_rate,
            finstack_quant_core::dates::DayCount::Act365F,
        )
        .expect("flat forward curve for FRN test");

        let market = MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_series(crate::bond::tests::usd_fixings(
                "USD-SOFR-3M",
                &[(date!(2024 - 01 - 11), 0.045)],
            ));

        let sched = lower_return_floor(&bond, spec, &market, as_of)
            .unwrap_or_else(|e| panic!("lower_return_floor failed at fwd={fwd_rate}: {e}"));

        check_quotes(&sched.calls, quotes().floating, column);
    }
}

#[test]
fn xirr_to_worst_is_not_bounded_by_floor_target_maturity_path_dominates() {
    use crate::bond::metrics::return_metrics::xirr::XirrToWorstCalculator;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;

    // Bought at par on the issue date, so the purchase and issue bases agree.
    let mut bond = fixed_5y_10pct().with_return_floor(crate::bond::ReturnFloorSpec::xirr(
        Rate::from_percent(12.0).expect("valid rate fixture"),
        crate::bond::IssuePrice::Par,
        crate::bond::ProtectionWindow::Full,
    ));
    bond.settlement_convention = Some(crate::bond::BondSettlementConvention {
        settlement_days: 0,
        settlement_calendar_id: Some("weekends_only".into()),
        ex_coupon_days: 0,
        ex_coupon_after_record: false,
        ex_coupon_calendar_id: None,
    });
    let as_of = date!(2024 - 01 - 15);

    // Use a 5% flat discount environment — the XIRR to worst should be ~10%
    // (the bond's coupon rate) since the maturity path is the worst exit.
    let market = Arc::new(flat_discount_market(0.05, as_of));
    let base_value = Money::from((100_i64, Currency::USD));

    let mut ctx = MetricContext::new(
        Arc::new(bond),
        market,
        as_of,
        base_value,
        MetricContext::default_config(),
    );

    let xirr_worst = XirrToWorstCalculator.calculate(&mut ctx).unwrap();

    // ACT/365F IRR of the ten rolled semiannual payments and par.
    assert!(
        (xirr_worst - 0.10234096696077499).abs() < 1e-9,
        "{xirr_worst}"
    );
}
